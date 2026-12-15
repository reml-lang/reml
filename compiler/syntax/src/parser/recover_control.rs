//! Updates recovery aggregation state and emits diagnostics.
//!
//! Public type declarations are in the parser root. This module implements pending state and emission limits.

use super::{
    build_diagnostic_from_error, FormattedSimpleError, PendingRecover, StreamingRecoverController,
};
use crate::diagnostic::{DiagnosticBuilder, FrontendDiagnostic};
use crate::span::Span;

impl StreamingRecoverController {
    /// Processes errors from one driver checkpoint in their original order.
    pub(super) fn record_checkpoint(
        &mut self,
        errors: Vec<(Option<Span>, FormattedSimpleError)>,
        flow: Option<&crate::streaming::StreamFlowState>,
        diagnostics: &mut DiagnosticBuilder,
    ) {
        self.start_checkpoint();
        for (span, formatted) in errors.into_iter() {
            self.record(span, formatted, diagnostics);
        }
        self.finish_checkpoint(flow, diagnostics);
    }

    /// Selects whether checkpoint completion updates the flow counters.
    fn finish_checkpoint(
        &mut self,
        flow: Option<&crate::streaming::StreamFlowState>,
        diagnostics: &mut DiagnosticBuilder,
    ) {
        if let Some(flow_state) = flow {
            flow_state.checkpoint_end(self, diagnostics);
        } else {
            self.checkpoint_end(diagnostics);
        }
    }

    /// Creates a recovery controller.
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            pending: None,
            limiter: if enabled {
                Some(StreamingRecoverLimiter::new(1))
            } else {
                None
            },
            recovered: false,
        }
    }

    /// Initializes state at the start of a checkpoint.
    pub(super) fn start_checkpoint(&mut self) {
        if let Some(limiter) = &mut self.limiter {
            limiter.reset();
        }
    }

    /// Records an error eligible for recovery.
    pub(super) fn record(
        &mut self,
        span: Option<Span>,
        error: FormattedSimpleError,
        diagnostics: &mut DiagnosticBuilder,
    ) {
        if !self.enabled || error.inserted_delimiter.is_some() {
            self.checkpoint_end(diagnostics);
            diagnostics
                .push(build_diagnostic_from_error(span, error))
                .expect("parser diagnostics must include required fields");
            return;
        }

        self.recovered = true;

        if let Some(pending) = &mut self.pending {
            pending.merge(error);
        } else {
            self.pending = Some(PendingRecover::new(span, error));
        }
    }

    /// Finalizes diagnostics at the end of a checkpoint.
    pub(crate) fn checkpoint_end(&mut self, diagnostics: &mut DiagnosticBuilder) {
        if !self.enabled {
            return;
        }
        if let Some(pending) = self.pending.take() {
            if let Some(limiter) = &mut self.limiter {
                limiter.publish(pending, diagnostics);
            } else {
                publish_without_limit(pending, diagnostics);
            }
        }
    }
}

impl StreamingRecoverController {
    /// Returns whether the parser recovered from an error.
    pub fn recovered(&self) -> bool {
        self.recovered
    }
}

/// Limits the number of diagnostics emitted per checkpoint.
pub(super) struct StreamingRecoverLimiter {
    max_per_checkpoint: usize,
    emitted_in_checkpoint: usize,
    last_emitted_index: Option<usize>,
}

impl StreamingRecoverLimiter {
    /// Creates a limiter with the given diagnostic limit.
    fn new(max_per_checkpoint: usize) -> Self {
        Self {
            max_per_checkpoint,
            emitted_in_checkpoint: 0,
            last_emitted_index: None,
        }
    }

    /// Resets the emission count for the checkpoint.
    fn reset(&mut self) {
        self.emitted_in_checkpoint = 0;
        self.last_emitted_index = None;
    }

    /// Returns whether another diagnostic can be emitted.
    fn can_emit(&self) -> bool {
        self.emitted_in_checkpoint < self.max_per_checkpoint
    }

    /// Records the index of an emitted diagnostic.
    fn record_emission(&mut self, index: usize) {
        self.emitted_in_checkpoint = self.emitted_in_checkpoint.saturating_add(1);
        self.last_emitted_index = Some(index);
    }

    /// Emits a pending diagnostic. Once the limit is reached, merges its expected tokens into the previous diagnostic.
    fn publish(&mut self, pending: PendingRecover, diagnostics: &mut DiagnosticBuilder) {
        let summary = pending.error.summary.clone();
        if self.can_emit() {
            let index = diagnostics
                .push_with_index(pending.into_diagnostic())
                .expect("streaming diagnostics must include required fields");
            self.record_emission(index);
        } else if let Some(index) = self.last_emitted_index() {
            diagnostics.merge_expected_summary_at(index, &summary);
        }
    }

    /// Returns the index of the most recently emitted diagnostic.
    fn last_emitted_index(&self) -> Option<usize> {
        self.last_emitted_index
    }
}

impl PendingRecover {
    /// Builds a pending recovery entry.
    fn new(span: Option<Span>, error: FormattedSimpleError) -> Self {
        Self { span, error }
    }

    /// Merges new information into the existing recovery entry.
    fn merge(&mut self, next: FormattedSimpleError) {
        self.error.absorb(next);
    }

    /// Converts the recovery entry into a diagnostic.
    fn into_diagnostic(self) -> FrontendDiagnostic {
        build_diagnostic_from_error(self.span, self.error)
    }
}

/// Finalizes a pending diagnostic for a controller with no emission limit.
fn publish_without_limit(pending: PendingRecover, diagnostics: &mut DiagnosticBuilder) {
    diagnostics
        .push(pending.into_diagnostic())
        .expect("streaming diagnostics must include required fields");
}

#[cfg(test)]
mod tests {
    use super::StreamingRecoverController;
    use crate::diagnostic::{DiagnosticBuilder, ExpectedTokenCollector};
    use crate::parser::FormattedSimpleError;
    use crate::span::Span;

    fn sample_error(token: &str) -> FormattedSimpleError {
        let mut collector = ExpectedTokenCollector::new();
        collector.push_keyword(token);
        FormattedSimpleError {
            inserted_delimiter: None,
            message: "構文エラー: 入力を解釈できません".to_string(),
            summary: collector.summarize(),
        }
    }

    #[test]
    fn checkpoint_limit_merges_expectations_then_resets_emission_index() {
        let mut diagnostics = DiagnosticBuilder::with_capacity(2);
        let mut controller = StreamingRecoverController::new(true);
        controller.checkpoint_end(&mut diagnostics);
        assert!(!controller.recovered());
        controller.start_checkpoint();
        controller.record(Some(Span::new(0, 1)), sample_error("fn"), &mut diagnostics);
        controller.checkpoint_end(&mut diagnostics);
        controller.record(Some(Span::new(2, 3)), sample_error("if"), &mut diagnostics);
        controller.checkpoint_end(&mut diagnostics);
        controller.start_checkpoint();
        controller.record(
            Some(Span::new(4, 5)),
            sample_error("while"),
            &mut diagnostics,
        );
        controller.checkpoint_end(&mut diagnostics);
        assert!(controller.recovered());
        let diagnostics = diagnostics.into_vec();
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].primary_span(), Some(Span::new(0, 1)));
        assert_eq!(
            diagnostics[0].expected_tokens,
            vec!["fn".to_string(), "if".to_string()]
        );
        assert_eq!(diagnostics[1].primary_span(), Some(Span::new(4, 5)));
        assert_eq!(diagnostics[1].expected_tokens, vec!["while".to_string()]);
    }
    #[test]
    fn driver_checkpoint_keeps_flow_count_and_recovery_boundaries() {
        use crate::streaming::{StreamFlowConfig, StreamFlowState};
        for enabled in [false, true] {
            for count in [0usize, 2] {
                for with_flow in [false, true] {
                    let flow = StreamFlowState::new(StreamFlowConfig {
                        enabled,
                        ..StreamFlowConfig::default()
                    });
                    let mut controller = StreamingRecoverController::new(enabled);
                    let mut diagnostics = DiagnosticBuilder::new();
                    let errors = (0..count)
                        .map(|index| {
                            (
                                Some(Span::new(index as u32, index as u32 + 1)),
                                sample_error(if index == 0 { "fn" } else { "if" }),
                            )
                        })
                        .collect();
                    controller.record_checkpoint(
                        errors,
                        with_flow.then_some(&flow),
                        &mut diagnostics,
                    );
                    assert_eq!(flow.metrics().checkpoints_closed, u32::from(with_flow));
                    assert_eq!(controller.recovered(), enabled && count != 0);
                    let diagnostics = diagnostics.into_vec();
                    assert_eq!(
                        diagnostics.len(),
                        if enabled && count > 0 { 1 } else { count }
                    );
                    if count > 0 {
                        assert_eq!(diagnostics[0].primary_span(), Some(Span::new(0, 1)));
                        assert!(diagnostics[0].expected_tokens.contains(&"fn".to_string()));
                        if enabled {
                            assert!(diagnostics[0].expected_tokens.contains(&"if".to_string()));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn driver_flow_enables_recovery_and_closes_one_checkpoint() {
        use crate::parser::{ParserDriver, ParserOptions};
        use crate::streaming::{StreamFlowConfig, StreamFlowState};
        for enabled in [false, true] {
            let flow = StreamFlowState::new(StreamFlowConfig {
                enabled,
                ..StreamFlowConfig::default()
            });
            let options = ParserOptions::default().with_stream_flow(Some(flow.clone()));
            let (parsed, legacy_error) = ParserDriver::parse_with_options("fn broken( ->", options);
            assert!(legacy_error.is_some());
            assert!(!parsed.diagnostics.is_empty());
            assert_eq!(parsed.recovered, enabled);
            assert_eq!(flow.metrics().checkpoints_closed, 1);
            assert_eq!(
                parsed
                    .stream_flow_state
                    .as_ref()
                    .unwrap()
                    .metrics()
                    .checkpoints_closed,
                1
            );
            assert!(parsed.diagnostics.iter().all(|d| d.id.is_some()
                && d.severity.is_some()
                && d.domain.is_some()
                && !d.codes.is_empty()));
        }
    }
}
