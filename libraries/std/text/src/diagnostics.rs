//! Builds metadata for text diagnostics.
//!
//! Converts grapheme statistics, UTF-8 ranges, and other audit information
//! to `serde_json::Value`.

use crate::parse::combinator::{ParseError, Span};
#[cfg(not(feature = "metrics"))]
use crate::prelude::ensure::GuardDiagnostic;
use crate::prelude::ensure::{DiagnosticNote, DiagnosticSeverity};
use crate::text::{UnicodeError, UnicodeErrorKind, UnicodeResult};
use serde_json::{json, Map as JsonMap, Value};

pub use reml_text_core::grapheme::{grapheme_stats_metadata, insert_grapheme_stats_metadata};

const CODE_INVALID_UTF8: &str = "U1001";
const CODE_UNSUPPORTED_SCALAR: &str = "U1002";
const CODE_UNSUPPORTED_LOCALE: &str = "U1003";
const CODE_UNICODE_GENERIC: &str = "U1099";

#[cfg(feature = "metrics")]
type UnicodeDiagnostic = crate::diagnostics::Diagnostic;
#[cfg(not(feature = "metrics"))]
type UnicodeDiagnostic = GuardDiagnostic;

/// Records the UTF-8 range as `text.utf8.range` metadata for an `AuditEnvelope`.
///
/// Computes `length` from `start` and `end` and adds it to `metadata`.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::insert_utf8_range_metadata;
/// use serde_json::{Map as JsonMap, Value};
///
/// let mut metadata = JsonMap::<String, Value>::new();
/// insert_utf8_range_metadata(&mut metadata, 2, 10);
/// let range = metadata
///     .get("text.utf8.range")
///     .and_then(|value| value.as_object())
///     .unwrap();
/// assert_eq!(range.get("length").and_then(|v| v.as_u64()), Some(8));
/// ```
///
/// # Notes
///
/// - Updates the borrowed `metadata` map and retains its other entries.
/// - Computes `length` as `end.saturating_sub(start)`.
pub fn insert_utf8_range_metadata(metadata: &mut JsonMap<String, Value>, start: usize, end: usize) {
    let length = end.saturating_sub(start);
    let mut range = JsonMap::new();
    range.insert("start".into(), json!(start));
    range.insert("end".into(), json!(end));
    range.insert("length".into(), json!(length));
    metadata.insert("text.utf8.range".into(), Value::Object(range));
}

/// Converts a `UnicodeError` to a `ParseError`.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::combinator::{InputPosition, Span};
/// use reml_runtime::text::{unicode_error_to_parse_error, UnicodeError};
///
/// let span = Span::new(
///     InputPosition { byte: 0, line: 1, column: 1 },
///     InputPosition { byte: 1, line: 1, column: 2 },
/// );
/// let err = UnicodeError::invalid_utf8(0);
/// let parse_error = unicode_error_to_parse_error(span, &err, "lex");
/// assert_eq!(parse_error.code, Some("U1001"));
/// ```
pub fn unicode_error_to_parse_error(span: Span, err: &UnicodeError, phase: &str) -> ParseError {
    let public = err.to_public_record();
    let mut parse_error = ParseError::new(&public.message, span.start)
        .with_code(unicode_error_code(public.kind))
        .with_note(format!("phase: {phase}"))
        .with_note(format!("error phase: {}", public.phase))
        .with_note(format!("kind: {}", unicode_error_kind_label(public.kind)))
        .with_extension("unicode.phase", Value::String(phase.to_string()))
        .with_extension("unicode.error_phase", Value::String(public.phase.clone()))
        .with_extension(
            "unicode.kind",
            Value::String(unicode_error_kind_label(public.kind).to_string()),
        )
        .with_extension(
            "unicode.span",
            json!({
                "start": {
                    "byte": span.start.byte,
                    "line": span.start.line,
                    "column": span.start.column,
                },
                "end": {
                    "byte": span.end.byte,
                    "line": span.end.line,
                    "column": span.end.column,
                }
            }),
        );

    if let Some(offset) = public.offset {
        parse_error = parse_error.with_extension("unicode.offset", json!(offset));
    }
    if let Some(source) = err.source() {
        parse_error = parse_error.with_extension(
            "unicode.internal_cause",
            json!({
                "kind": source.kind().as_str(),
                "message": source.message(),
                "path": source.path().map(|path| path.to_string_lossy().into_owned()),
                "operation": source.operation(),
                "capability": source.capability(),
            }),
        );
    }
    parse_error
}

/// Converts a `UnicodeError` to the `std.errors.diagnostic` contract.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::combinator::{InputPosition, Span};
/// use reml_runtime::text::{unicode_error_to_diagnostic, UnicodeError};
///
/// let span = Span::new(
///     InputPosition { byte: 0, line: 1, column: 1 },
///     InputPosition { byte: 1, line: 1, column: 2 },
/// );
/// let err = UnicodeError::invalid_utf8(0);
/// let diag = unicode_error_to_diagnostic(span, &err, "normalize");
/// assert!(format!("{:?}", diag.code).contains("U1001"));
/// ```
pub fn unicode_error_to_diagnostic(
    span: Span,
    err: &UnicodeError,
    phase: &str,
) -> UnicodeDiagnostic {
    let parse_error = unicode_error_to_parse_error(span, err, phase);
    let mut diagnostic = parse_error.to_guard_diagnostic();
    diagnostic.code = unicode_error_code(err.kind());
    diagnostic.domain = if matches!(phase, "lex" | "normalize") {
        "parser"
    } else {
        "text"
    };
    diagnostic.message = err.message().to_string();
    diagnostic.notes.push(DiagnosticNote::plain(format!(
        "unicode phase={phase}, kind={}",
        unicode_error_kind_label(err.kind())
    )));
    diagnostic.severity = DiagnosticSeverity::Error;
    diagnostic
        .extensions
        .insert("unicode.phase".into(), Value::String(phase.to_string()));
    diagnostic.extensions.insert(
        "unicode.kind".into(),
        Value::String(unicode_error_kind_label(err.kind()).to_string()),
    );
    #[cfg(feature = "metrics")]
    {
        diagnostic.into()
    }
    #[cfg(not(feature = "metrics"))]
    {
        diagnostic
    }
}

/// Converts a `UnicodeResult` to the `std.errors.diagnostic` contract.
pub fn unicode_result_to_diagnostic<T>(
    result: UnicodeResult<T>,
    span: Span,
    phase: &str,
) -> Result<T, Box<UnicodeDiagnostic>> {
    result.map_err(|err| Box::new(unicode_error_to_diagnostic(span, &err, phase)))
}

fn unicode_error_code(kind: UnicodeErrorKind) -> &'static str {
    match kind {
        UnicodeErrorKind::InvalidUtf8 => CODE_INVALID_UTF8,
        UnicodeErrorKind::UnsupportedScalar => CODE_UNSUPPORTED_SCALAR,
        UnicodeErrorKind::UnsupportedLocale => CODE_UNSUPPORTED_LOCALE,
        _ => CODE_UNICODE_GENERIC,
    }
}

fn unicode_error_kind_label(kind: UnicodeErrorKind) -> &'static str {
    match kind {
        UnicodeErrorKind::InvalidUtf8 => "invalid_utf8",
        UnicodeErrorKind::UnsupportedScalar => "unsupported_scalar",
        UnicodeErrorKind::UnsupportedLocale => "unsupported_locale",
        UnicodeErrorKind::InvalidIdentifier => "invalid_identifier",
        UnicodeErrorKind::InvalidRange => "invalid_range",
        UnicodeErrorKind::DecodeFailure => "decode_failure",
        UnicodeErrorKind::EncodeFailure => "encode_failure",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::combinator::InputPosition;
    use crate::text::{grapheme_stats, Str};

    #[test]
    fn grapheme_metadata_uses_the_public_record_projection() {
        let stats = grapheme_stats(&Str::from("A🙂")).expect("stats");
        let public = stats.to_public_record();
        let metadata = grapheme_stats_metadata(&stats);
        assert_eq!(metadata.get("length"), Some(&json!(public.grapheme_count)));
        assert_eq!(metadata.get("bytes"), Some(&json!(public.total_bytes)));
        assert_eq!(
            metadata.get("primary_script"),
            Some(&json!(public.primary_script))
        );
        assert_eq!(
            metadata.get("unicode_version"),
            Some(&json!(public.unicode_version))
        );
    }

    #[test]
    fn unicode_error_to_parse_error_assigns_unicode_code() {
        let span = Span::new(
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
            InputPosition {
                byte: 1,
                line: 1,
                column: 2,
            },
        );
        let err = UnicodeError::invalid_utf8(0);
        let parse_error = unicode_error_to_parse_error(span, &err, "lex");
        assert_eq!(parse_error.code, Some("U1001"));
    }

    #[test]
    fn unicode_result_to_diagnostic_wraps_unicode_error() {
        let span = Span::new(
            InputPosition {
                byte: 2,
                line: 1,
                column: 3,
            },
            InputPosition {
                byte: 2,
                line: 1,
                column: 3,
            },
        );
        let result: UnicodeResult<()> = Err(UnicodeError::invalid_utf8(2));
        let diag = unicode_result_to_diagnostic(result, span, "normalize")
            .expect_err("should convert to diagnostic");
        #[cfg(feature = "metrics")]
        {
            assert_eq!(diag.code.as_deref(), Some("U1001"));
            assert_eq!(
                diag.domain,
                Some(crate::diagnostics::DiagnosticDomain::Parser)
            );
        }
        #[cfg(not(feature = "metrics"))]
        assert_eq!(diag.code, "U1001");
    }

    #[test]
    fn unicode_error_projection_keeps_public_fields_and_internal_cause_separate() {
        use crate::io::{IoError, IoErrorKind};

        let span = Span::new(
            InputPosition {
                byte: 4,
                line: 1,
                column: 5,
            },
            InputPosition {
                byte: 5,
                line: 1,
                column: 6,
            },
        );
        let error = UnicodeError::new(UnicodeErrorKind::DecodeFailure, "decode failed")
            .with_offset(4)
            .with_phase("decode-stream")
            .with_source(IoError::new(IoErrorKind::UnexpectedEof, "truncated input"));
        let public = error.to_public_record();
        assert_eq!(public.phase, "decode-stream");
        let projected = unicode_error_to_parse_error(span, &error, "decode");
        assert_eq!(projected.extensions.get("unicode.offset"), Some(&json!(4)));
        assert_eq!(
            projected.extensions.get("unicode.error_phase"),
            Some(&json!("decode-stream"))
        );
        let cause = projected
            .extensions
            .get("unicode.internal_cause")
            .and_then(Value::as_object)
            .expect("internal cause metadata");
        assert_eq!(cause.get("kind"), Some(&json!("unexpected_eof")));
        assert_eq!(cause.get("message"), Some(&json!("truncated input")));
        assert!(cause.get("source").is_none());
    }
}
