use super::*;
use crate::span::Span;
use crate::streaming::{PackratEntry, StreamingStateConfig, TokenSample};
use smallvec::SmallVec;
use smol_str::SmolStr;
fn original(
    state: &StreamingState,
) -> (
    Option<Vec<PackratCacheEntry>>,
    Vec<TraceFrame>,
    StreamMetrics,
    PackratSnapshot,
) {
    let packrat_cache = state.packrat_cache_entries();
    let span_trace = state.drain_span_trace();
    let stream_metrics = state.metrics_snapshot();
    let packrat_snapshot = state.packrat_snapshot();
    (packrat_cache, span_trace, stream_metrics, packrat_snapshot)
}
fn prepared(config: StreamingStateConfig) -> StreamingState {
    let state = StreamingState::new(config);
    for i in 0..4 {
        state.push_span_trace(Some(SmolStr::new_inline("観測")), Span::new(i, i + 1));
        let mut samples = SmallVec::new();
        samples.push(TokenSample {
            kind: SmolStr::new_inline("Identifier"),
            lexeme: SmolStr::from(format!("標本{i}")),
        });
        state.store_packrat(1, i..i + 1, PackratEntry::new(samples, Vec::new(), None));
        let _ = state.lookup_packrat(1, i..i + 1);
    }
    state
}
#[test]
fn cache_trace_metrics_snapshot_and_second_drain_keep_every_field_and_counts() {
    for packrat_enabled in [false, true] {
        for trace_enabled in [false, true] {
            for packrat_budget_bytes in [0, 1, 128, 4 * 1024 * 1024] {
                for trace_limit in [0, 1, 2, 128] {
                    let config = StreamingStateConfig {
                        packrat_enabled,
                        trace_enabled,
                        packrat_budget_bytes,
                        trace_limit,
                    };
                    let before = prepared(config.clone());
                    let after = prepared(config);
                    for _ in 0..2 {
                        let expected = original(&before);
                        let actual = capture(&after);
                        assert_eq!(
                            serde_json::to_value(expected).unwrap(),
                            serde_json::to_value(actual).unwrap()
                        );
                        assert_eq!(
                            serde_json::to_value(before.metrics_snapshot()).unwrap(),
                            serde_json::to_value(after.metrics_snapshot()).unwrap()
                        );
                        assert_eq!(
                            serde_json::to_value(before.packrat_cache_entries()).unwrap(),
                            serde_json::to_value(after.packrat_cache_entries()).unwrap()
                        );
                    }
                    assert!(after.drain_span_trace().is_empty());
                }
            }
        }
    }
}
