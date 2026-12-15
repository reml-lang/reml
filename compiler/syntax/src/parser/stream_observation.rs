//! Reads streaming results from shared state in the original cache, trace, and statistics order.
use crate::streaming::{
    PackratCacheEntry, PackratSnapshot, StreamMetrics, StreamingState, TraceFrame,
};
pub(super) fn capture(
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

#[cfg(test)]
#[path = "stream_observation_tests.rs"]
mod tests;
