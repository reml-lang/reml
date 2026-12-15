//! Adapts the `std.time` error contract to diagnostic types.
//!
//! Converts `TimeError` and `TimeResult` to `GuardDiagnostic` and `ParseError`
//! for use with the public `Diagnostic` contract.

use crate::parse::combinator::{ParseError, Span};
use crate::prelude::ensure::{DiagnosticNote, DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};
use serde_json::{json, Value};

use super::{TimeError, TimeResult};

/// Converts a `TimeError` to a `ParseError`.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::combinator::{InputPosition, Span};
/// use reml_runtime::time::{time_error_to_parse_error, TimeError};
///
/// let span = Span::new(
///     InputPosition { byte: 0, line: 1, column: 1 },
///     InputPosition { byte: 4, line: 1, column: 5 },
/// );
/// let err = TimeError::invalid_format("invalid time format");
/// let parse_error = time_error_to_parse_error(span, &err, "parse");
/// assert_eq!(parse_error.code, Some("time.invalid_format"));
/// ```
pub fn time_error_to_parse_error(span: Span, err: &TimeError, phase: &str) -> ParseError {
    let mut parse_error = ParseError::new(err.message(), span.start)
        .with_code(err.kind().default_code())
        .with_note(format!("phase: {phase}"))
        .with_note(format!("kind: {}", err.kind().as_str()))
        .with_extension("time.phase", Value::String(phase.to_string()))
        .with_extension("time.kind", Value::String(err.kind().as_str().to_string()))
        .with_extension(
            "time.span",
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

    let diagnostic = err.clone().into_diagnostic();
    if let Some(time_metadata) = diagnostic.extensions.get("time") {
        parse_error = parse_error.with_extension("time", time_metadata.clone());
    }

    parse_error
}

/// Converts a `TimeError` to a `GuardDiagnostic`.
///
/// # Examples
///
/// ```
/// use reml_runtime::time::{time_error_to_diagnostic, TimeError};
///
/// let err = TimeError::invalid_timezone("unsupported timezone");
/// let diag = time_error_to_diagnostic(err, "timezone");
/// assert_eq!(diag.code, "time.invalid_timezone");
/// assert_eq!(diag.domain, "time");
/// ```
pub fn time_error_to_diagnostic(error: TimeError, phase: &str) -> GuardDiagnostic {
    let kind = error.kind();
    let mut diagnostic = error.into_diagnostic();
    diagnostic.code = kind.default_code();
    diagnostic.domain = if phase == "parse" { "parser" } else { "time" };
    diagnostic.severity = DiagnosticSeverity::Error;
    diagnostic.notes.push(DiagnosticNote::plain(format!(
        "time phase={phase}, kind={}",
        kind.as_str()
    )));
    diagnostic
        .extensions
        .insert("time.phase".into(), Value::String(phase.to_string()));
    diagnostic
        .extensions
        .insert("time.kind".into(), Value::String(kind.as_str().to_string()));
    diagnostic
}

/// Converts a `TimeResult` to the `GuardDiagnostic` contract.
///
/// # Examples
///
/// ```
/// use reml_runtime::time::{time_result_to_diagnostic, TimeError, TimeResult};
///
/// let result: TimeResult<()> = Err(TimeError::invalid_format("invalid"));
/// let diag = time_result_to_diagnostic(result, "format").expect_err("must convert");
/// assert_eq!(diag.code, "time.invalid_format");
/// ```
pub fn time_result_to_diagnostic<T>(
    result: TimeResult<T>,
    phase: &str,
) -> Result<T, GuardDiagnostic> {
    result.map_err(|err| time_error_to_diagnostic(err, phase))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::combinator::InputPosition;

    #[test]
    fn time_error_to_parse_error_assigns_time_code() {
        let span = Span::new(
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
            InputPosition {
                byte: 3,
                line: 1,
                column: 4,
            },
        );
        let err = TimeError::invalid_format("bad pattern");
        let parse_error = time_error_to_parse_error(span, &err, "parse");
        assert_eq!(parse_error.code, Some("time.invalid_format"));
        assert_eq!(
            parse_error
                .extensions
                .get("time.phase")
                .and_then(Value::as_str),
            Some("parse")
        );
    }

    #[test]
    fn time_result_to_diagnostic_wraps_time_error() {
        let result: TimeResult<()> = Err(TimeError::invalid_timezone("bad timezone"));
        let diag =
            time_result_to_diagnostic(result, "timezone").expect_err("must convert to diagnostic");
        assert_eq!(diag.code, "time.invalid_timezone");
        assert_eq!(diag.domain, "time");
    }
}
