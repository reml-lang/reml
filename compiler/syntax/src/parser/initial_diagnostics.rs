//! Initializes driver diagnostics, preserving configuration, lexer, and token order and the structured checks.

use super::{
    detect_chained_static_selection_diagnostics, detect_handle_missing_with_tokens,
    detect_invalid_char_literal_diagnostics, detect_invalid_string_unicode_escapes,
    detect_invalid_test_scope_diagnostics, detect_quotes_in_interpolation,
    detect_reserved_identifier_diagnostics, detect_unsupported_test_generics_diagnostics,
    CODE_INTERNAL_STATE, CODE_MISSING_TOKEN, CODE_UNEXPECTED_STRUCTURE, CODE_UNKNOWN_TOKEN,
};
use crate::diagnostic::{
    DiagnosticBuilder, DiagnosticDomain, DiagnosticFixIt, DiagnosticNote, DiagnosticSeverity,
    FrontendDiagnostic,
};
use crate::error::{FrontendError, Recoverability};
use crate::token::Token;
use crate::unicode::unicode_diagnostic_code;
use reml_text_core::UnicodeErrorKind;
use unicode_normalization::{is_nfc, UnicodeNormalization};

/// Owns the diagnostic builder and operates independently of parser and streaming state.
pub(super) fn initialize(
    merge_parse_expected: bool,
    invalid_profile: Option<&str>,
    errors: Vec<FrontendError>,
    warnings: Vec<FrontendDiagnostic>,
    tokens: &[Token],
) -> DiagnosticBuilder {
    let mut diagnostics = if merge_parse_expected {
        DiagnosticBuilder::with_capacity(errors.len())
    } else {
        DiagnosticBuilder::with_merge_parse_expected(false)
    };
    append_profile_diagnostic(&mut diagnostics, invalid_profile);
    append_lexer_diagnostics(&mut diagnostics, errors, warnings);
    append_token_diagnostics(&mut diagnostics, tokens);
    diagnostics
}

fn append_profile_diagnostic(diagnostics: &mut DiagnosticBuilder, invalid_profile: Option<&str>) {
    if let Some(invalid_profile) = invalid_profile {
        diagnostics
            .extend(std::iter::once(
                FrontendDiagnostic::new(format!(
                    "未知の正準構文profile `{invalid_profile}` です。`default` を指定してください。"
                ))
                .with_code("language.canonical.profile_unknown")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Config)
                .with_recoverability(Recoverability::Fatal),
            ))
            .expect("canonical profile selection diagnostic must be structured");
    }
}

fn append_lexer_diagnostics(
    diagnostics: &mut DiagnosticBuilder,
    errors: Vec<FrontendError>,
    warnings: Vec<FrontendDiagnostic>,
) {
    diagnostics
        .extend(errors.into_iter().map(error_to_diagnostic))
        .expect("lexer diagnostics must include severity/domain/code");
    diagnostics
        .extend(warnings)
        .expect("lexer warnings must include severity/domain/code");
}

fn append_token_diagnostics(diagnostics: &mut DiagnosticBuilder, tokens: &[Token]) {
    diagnostics
        .extend(detect_quotes_in_interpolation(tokens))
        .expect("token diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_handle_missing_with_tokens(tokens))
        .expect("token diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_reserved_identifier_diagnostics(tokens))
        .expect("token diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_invalid_test_scope_diagnostics(tokens))
        .expect("test scope diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_unsupported_test_generics_diagnostics(tokens))
        .expect("test generic diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_invalid_char_literal_diagnostics(tokens))
        .expect("token diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_invalid_string_unicode_escapes(tokens))
        .expect("token diagnostics must include severity/domain/code");
    diagnostics
        .extend(detect_chained_static_selection_diagnostics(tokens))
        .expect("static selection diagnostics must include severity/domain/code");
}

/// Converts a frontend error to a parser diagnostic.
fn error_to_diagnostic(error: FrontendError) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new(error.message())
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser);

    match error.recoverability {
        Recoverability::Recoverable => {
            diagnostic = diagnostic.with_recoverability(Recoverability::Recoverable);
        }
        Recoverability::Fatal => {}
    }

    match error.kind {
        crate::error::FrontendErrorKind::UnknownToken { span } => {
            diagnostic = diagnostic.with_span(span);
            diagnostic.add_note(
                DiagnosticNote::new("lexer", "未定義のトークンをスキップします").with_span(span),
            );
            diagnostic.push_code(CODE_UNKNOWN_TOKEN);
        }
        crate::error::FrontendErrorKind::MissingToken { span, .. } => {
            diagnostic = diagnostic.with_span(span);
            diagnostic.push_code(CODE_MISSING_TOKEN);
        }
        crate::error::FrontendErrorKind::UnexpectedStructure { span, unicode, .. } => {
            if let Some(span) = span {
                diagnostic = diagnostic.with_span(span);
            }
            if let Some(detail) = unicode {
                if detail.kind() == UnicodeErrorKind::InvalidIdentifier
                    && detail.phase() == "lex.identifier"
                    && detail.offset().is_none()
                {
                    if let (Some(span), Some(raw)) = (span, detail.raw()) {
                        if !is_nfc(raw) {
                            let normalized: String = raw.nfc().collect();
                            diagnostic.add_fixit(DiagnosticFixIt::replace(span, normalized));
                        }
                    }
                }
                diagnostic.push_code(unicode_diagnostic_code(detail.kind()));
                diagnostic = diagnostic.with_unicode_detail(detail);
            } else {
                diagnostic.push_code(CODE_UNEXPECTED_STRUCTURE);
            }
        }
        crate::error::FrontendErrorKind::InternalState { .. } => {
            diagnostic.push_code(CODE_INTERNAL_STATE);
        }
    }

    diagnostic
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::FrontendErrorKind;
    use crate::lexer::lex_source;
    use crate::span::Span;

    #[test]
    fn loop_controls_are_checked_after_parsing() {
        let source = "break 42\ncontinue\n// break\n\"continue\"";
        let lexed = lex_source(source);
        let diagnostics =
            initialize(false, None, lexed.errors, lexed.warnings, &lexed.tokens).into_vec();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn configuration_lexer_warning_and_token_diagnostics_keep_order() {
        let tokens = lex_source("let if = 1").tokens;
        let warning = FrontendDiagnostic::new("字句警告")
            .with_code("test.lex.warning")
            .with_severity(DiagnosticSeverity::Warning)
            .with_domain(DiagnosticDomain::Parser);
        for merge in [false, true] {
            let errors = vec![FrontendError::new(
                FrontendErrorKind::UnknownToken {
                    span: Span::new(9, 10),
                },
                Recoverability::Recoverable,
            )];
            let result = initialize(
                merge,
                Some("invalid"),
                errors,
                vec![warning.clone()],
                &tokens,
            )
            .into_vec();
            let codes: Vec<_> = result.iter().map(|d| d.code.as_deref()).collect();
            assert_eq!(
                codes,
                [
                    Some("language.canonical.profile_unknown"),
                    Some(CODE_UNKNOWN_TOKEN),
                    Some("test.lex.warning"),
                    Some(super::super::CODE_RESERVED_KEYWORD)
                ]
            );
            assert_eq!(result[0].domain, Some(DiagnosticDomain::Config));
            assert_eq!(result[0].recoverability, Recoverability::Fatal);
            assert_eq!(result[1].primary_span(), Some(Span::new(9, 10)));
            assert_eq!(result[1].recoverability, Recoverability::Recoverable);
            assert_eq!(result[1].notes.len(), 1);
            assert_eq!(result[2].severity, Some(DiagnosticSeverity::Warning));
            assert!(result.iter().all(|d| d.id.is_some()
                && d.severity.is_some()
                && d.domain.is_some()
                && !d.codes.is_empty()));
        }
    }

    #[test]
    fn error_variants_keep_message_span_code_and_recoverability() {
        let span = Span::new(4, 5);
        let cases = [
            (
                FrontendErrorKind::MissingToken {
                    expected: ";".into(),
                    span,
                },
                CODE_MISSING_TOKEN,
                Some(span),
            ),
            (
                FrontendErrorKind::UnexpectedStructure {
                    message: "構文不正".into(),
                    span: Some(span),
                    unicode: None,
                },
                CODE_UNEXPECTED_STRUCTURE,
                Some(span),
            ),
            (
                FrontendErrorKind::UnexpectedStructure {
                    message: "位置なし".into(),
                    span: None,
                    unicode: None,
                },
                CODE_UNEXPECTED_STRUCTURE,
                None,
            ),
            (
                FrontendErrorKind::InternalState {
                    message: "状態不整合".into(),
                },
                CODE_INTERNAL_STATE,
                None,
            ),
        ];
        for (kind, code, expected_span) in cases {
            for recoverability in [Recoverability::Fatal, Recoverability::Recoverable] {
                let error = FrontendError::new(kind.clone(), recoverability);
                let message = error.message();
                let diagnostic = error_to_diagnostic(error);
                assert_eq!(diagnostic.message, message);
                assert_eq!(diagnostic.code.as_deref(), Some(code));
                assert_eq!(diagnostic.primary_span(), expected_span);
                assert_eq!(diagnostic.recoverability, recoverability);
                assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::Error));
                assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Parser));
            }
        }
    }

    #[test]
    fn unicode_structure_error_retains_detail_and_specific_code() {
        let detail =
            crate::unicode::UnicodeDetail::new(reml_text_core::UnicodeErrorKind::InvalidUtf8)
                .with_offset(Some(4))
                .with_phase("lex.identifier");
        let diagnostic = error_to_diagnostic(FrontendError::new(
            FrontendErrorKind::UnexpectedStructure {
                message: "Unicode不正".into(),
                span: Some(Span::new(4, 5)),
                unicode: Some(detail.clone()),
            },
            Recoverability::Recoverable,
        ));
        assert_eq!(diagnostic.unicode, Some(detail.clone()));
        assert_eq!(
            diagnostic.code.as_deref(),
            Some(unicode_diagnostic_code(detail.kind()))
        );
        assert_eq!(diagnostic.primary_span(), Some(Span::new(4, 5)));
        assert_eq!(diagnostic.message, "Unicode不正");
        assert_eq!(diagnostic.recoverability, Recoverability::Recoverable);
    }

    #[test]
    #[should_panic(expected = "lexer warnings must include severity/domain/code")]
    fn unstructured_lexer_warning_is_still_rejected() {
        initialize(
            true,
            None,
            Vec::new(),
            vec![FrontendDiagnostic::new("不完全な警告")],
            &[],
        );
    }
}
