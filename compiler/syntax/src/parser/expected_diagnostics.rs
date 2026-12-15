//! Formats expected-token diagnostics. The caller owns the collector, context, and diagnostic and passes helpers only the references they need.
use super::{
    delimiter_recovery::inserted_delimiter, expression_expected_tokens,
    is_expression_recover_context, token_kind_expectations, FormattedSimpleError, ParseError,
    CODE_EXPECTED_TOKENS,
};
use crate::diagnostic::{
    DiagnosticDomain, DiagnosticFixIt, DiagnosticNote, DiagnosticSeverity, ExpectedToken,
    ExpectedTokenCollector, ExpectedTokensSummary, FrontendDiagnostic,
};
use crate::error::Recoverability;
use crate::span::Span;
use crate::token::TokenKind;
use chumsky::error::{Simple, SimpleReason};
impl FormattedSimpleError {
    /// Merges the summary and message.
    pub(super) fn absorb(&mut self, other: FormattedSimpleError) {
        self.summary.merge_with(&other.summary);
        if self.message.is_empty() {
            self.message = other.message;
        }
    }
}

/// Converts a Chumsky error into a formatted parser error.
pub(super) fn format_simple_error(err: &Simple<TokenKind>) -> FormattedSimpleError {
    let summary = build_expected_summary(err);
    let message = match err.reason() {
        SimpleReason::Unexpected | SimpleReason::Unclosed { .. } => {
            "構文エラー: 入力を解釈できません".to_string()
        }
        SimpleReason::Custom(msg) => msg.clone(),
    };

    FormattedSimpleError {
        message,
        summary,
        inserted_delimiter: inserted_delimiter(err),
    }
}

/// Converts a formatted parser error into a diagnostic.
pub(super) fn build_diagnostic_from_error(
    span: Option<Span>,
    error: FormattedSimpleError,
) -> FrontendDiagnostic {
    let FormattedSimpleError {
        message,
        summary,
        inserted_delimiter,
    } = error;
    if message == super::expr_lambdas::RETIRED_LAMBDA_ARROW {
        let alias = super::canonical_profile()
            .compatibility_alias(
                reml_contracts::canonical_language_profile::SemanticRole::LambdaBodySeparator,
                "=>",
            )
            .expect("ラムダの旧表記が登録されている");
        let mut diagnostic = FrontendDiagnostic::new(message)
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code(alias.diagnostic_code.as_str())
            .with_recoverability(Recoverability::Recoverable);
        if let Some(span) = span {
            diagnostic = diagnostic.with_span(span);
            if let Some(canonical) = alias
                .redirect_id
                .as_deref()
                .and_then(|id| super::canonical_profile().canonical_entry(id))
            {
                diagnostic.add_fixit(DiagnosticFixIt::replace(
                    span,
                    canonical.canonical_spelling.as_str(),
                ));
            }
        }
        return diagnostic;
    }
    let mut diagnostic = FrontendDiagnostic::new(message)
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code(CODE_EXPECTED_TOKENS);
    if let Some(span) = span {
        diagnostic = diagnostic.with_span(span);
        if let Some(text) = inserted_delimiter {
            diagnostic.add_fixit(DiagnosticFixIt::insert(span, text));
            diagnostic.extensions.insert(
                "syntax_insertion".into(),
                serde_json::json!({ "span": span, "text": text }),
            );
        }
    }
    diagnostic = diagnostic.apply_expected_summary(&summary);
    attach_expected_note(&mut diagnostic, &summary);

    diagnostic.with_recoverability(Recoverability::Recoverable)
}

/// Builds a summary of the expected tokens.
pub(super) fn build_expected_summary(err: &Simple<TokenKind>) -> ExpectedTokensSummary {
    let mut collector = ExpectedTokenCollector::new();
    let label = err
        .label()
        .filter(|_| inserted_delimiter(err).is_none())
        .and_then(|text| {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
    let expectations: Vec<Option<TokenKind>> = err.expected().cloned().collect();
    let is_expr_context = is_expression_recover_context(&expectations);

    record_expected_alternatives(&mut collector, &label, &expectations, is_expr_context);

    let mut summary = collector.summarize();
    if summary.context_note.is_none() {
        if expectations
            .iter()
            .any(|expectation| matches!(expectation, Some(TokenKind::RParen)))
        {
            summary.context_note = Some("`(` に対応する `)` が必要です".to_string());
        } else if is_expr_context {
            summary.context_note = Some(
                label
                    .as_ref()
                    .map(|name| format!("演算子の後に {name} が必要です"))
                    .unwrap_or_else(|| "演算子の後に式が必要です".to_string()),
            );
        } else if let Some(label) = label {
            summary.context_note = Some(format!("{label} が必要です"));
        }
    }
    summary
}

/// Builds a parse error from an expected-token summary.
pub(super) fn build_parse_error(span: Span, summary: &ExpectedTokensSummary) -> ParseError {
    let mut context = Vec::new();
    record_parse_error_context(&mut context, summary);

    let mut error = ParseError::new(span, summary.alternatives.clone());
    error.context = context;
    error
}

fn record_expected_alternatives(
    collector: &mut ExpectedTokenCollector,
    label: &Option<String>,
    expectations: &[Option<TokenKind>],
    is_expr_context: bool,
) {
    if let Some(label) = label {
        collector.push(ExpectedToken::rule(label.clone()));
    }
    if is_expr_context {
        collector.extend(expression_expected_tokens());
    } else {
        for expectation in expectations {
            match expectation {
                Some(kind) => collector.extend(token_kind_expectations(kind)),
                None => collector.push(ExpectedToken::eof()),
            }
        }
    }
}

fn attach_expected_note(diagnostic: &mut FrontendDiagnostic, summary: &ExpectedTokensSummary) {
    if summary.has_alternatives() {
        if let Some(text) = summary.humanized.clone() {
            diagnostic.add_note(DiagnosticNote::new("recover.expected_tokens", text));
        }
    }
}

fn record_parse_error_context(context: &mut Vec<String>, summary: &ExpectedTokensSummary) {
    if let Some(text) = summary.context_note.as_ref() {
        if !text.trim().is_empty() {
            context.push(text.clone());
        }
    }
    if let Some(text) = summary.humanized.as_ref() {
        if !text.trim().is_empty() {
            context.push(text.clone());
        }
    }
}

#[cfg(test)]
#[path = "expected_diagnostics_tests.rs"]
mod tests;
