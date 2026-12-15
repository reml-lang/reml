//! Records streaming observations. Collects samples and expected tokens separately from cache operations, using borrowed shared state.
use super::convert_range;
use super::FormattedSimpleError;
use crate::span::Span;
use crate::streaming::{
    Expectation as StreamingExpectation, ExpectationSummary, PackratEntry, StreamingState,
    TokenSample,
};
use crate::token::{Token, TokenKind};
use chumsky::error::Simple;
use smallvec::SmallVec;
use smol_str::SmolStr;
use std::ops::Range;
/// Records a streaming parse error in the packrat cache.
pub(super) fn record_streaming_error(
    streaming_state: &StreamingState,
    err: &Simple<TokenKind>,
    tokens: &[Token],
    formatted: &FormattedSimpleError,
) {
    let span = convert_range(err.span());
    streaming_state.push_span_trace(Some(SmolStr::new_inline("parser.simple_error")), span);

    let mut sample_tokens: SmallVec<[TokenSample; 8]> = SmallVec::new();
    fill_error_token_samples(tokens, span, &mut sample_tokens);
    let expectation_labels = formatted.summary.tokens();
    let expectations: Vec<StreamingExpectation> = expectation_labels
        .iter()
        .map(|label| StreamingExpectation {
            description: SmolStr::from(label.as_str()),
        })
        .collect();
    let summary = error_expectation_summary(
        &formatted.summary.humanized,
        &formatted.message,
        expectation_labels,
    );

    let entry = PackratEntry::new(sample_tokens, expectations, summary);
    let range = nonempty_packrat_range(span);
    let parser_id = 1;
    const PACKRAT_WARM_CONSUMERS: usize = 6;
    store_and_warm_packrat(
        streaming_state,
        parser_id,
        range,
        entry,
        PACKRAT_WARM_CONSUMERS,
    );
}

/// Records a successful streaming parse in the packrat cache.
pub(super) fn record_streaming_success(streaming_state: &StreamingState, span: Span) {
    streaming_state.push_span_trace(Some(SmolStr::new_inline("parser.success")), span);

    let mut sample_tokens: SmallVec<[TokenSample; 8]> = SmallVec::new();
    sample_tokens.push(TokenSample {
        kind: SmolStr::new_inline("Success"),
        lexeme: SmolStr::new_inline("function"),
    });

    let summary = Some(ExpectationSummary {
        humanized: Some(SmolStr::new_inline("success")),
        alternatives: Vec::new(),
    });

    let entry = PackratEntry::new(sample_tokens, Vec::new(), summary);
    let parser_id = 2;
    let range = nonempty_packrat_range(span);
    const PACKRAT_WARM_CONSUMERS: usize = 2;
    store_and_warm_packrat(
        streaming_state,
        parser_id,
        range,
        entry,
        PACKRAT_WARM_CONSUMERS,
    );
}

fn fill_error_token_samples(
    tokens: &[Token],
    span: Span,
    sample_tokens: &mut SmallVec<[TokenSample; 8]>,
) {
    let context_start = span.start.saturating_sub(16);
    let context_end = span.end.saturating_add(16);
    for token in tokens
        .iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Comment))
    {
        if token.span.end < context_start || token.span.start > context_end {
            continue;
        }
        let kind_label = format!("{:?}", token.kind);
        let lexeme = token.lexeme.as_deref().unwrap_or_default();
        sample_tokens.push(TokenSample {
            kind: SmolStr::from(kind_label),
            lexeme: SmolStr::from(lexeme),
        });
        if sample_tokens.len() >= 8 {
            break;
        }
    }
    if sample_tokens.is_empty() {
        sample_tokens.push(TokenSample {
            kind: SmolStr::new_inline("None"),
            lexeme: SmolStr::new_inline(""),
        });
    }
}
fn error_expectation_summary(
    humanized: &Option<String>,
    message: &str,
    expectation_labels: Vec<String>,
) -> Option<ExpectationSummary> {
    let summary_humanized = if let Some(text) = humanized.as_ref() {
        Some(SmolStr::from(text.as_str()))
    } else if !message.is_empty() {
        Some(SmolStr::from(message))
    } else {
        None
    };
    if summary_humanized.is_some() || !expectation_labels.is_empty() {
        Some(ExpectationSummary {
            humanized: summary_humanized,
            alternatives: expectation_labels.into_iter().map(SmolStr::from).collect(),
        })
    } else {
        None
    }
}
fn nonempty_packrat_range(span: Span) -> Range<u32> {
    let range_start = span.start;
    let mut range_end = span.end;
    if range_end <= range_start {
        range_end = range_start.saturating_add(1);
    }
    range_start..range_end
}

fn store_and_warm_packrat(
    streaming_state: &StreamingState,
    parser_id: u16,
    range: Range<u32>,
    entry: PackratEntry,
    warm_consumers: usize,
) {
    let _ = streaming_state.lookup_packrat(parser_id, range.clone());
    streaming_state.store_packrat(parser_id, range.clone(), entry);
    for _ in 0..warm_consumers {
        let _ = streaming_state.lookup_packrat(parser_id, range.clone());
    }
}

#[cfg(test)]
#[path = "stream_records_tests.rs"]
mod tests;
