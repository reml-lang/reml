//! Shared state for streaming parsing.
//!
//! Provides a packrat cache, span tracing, and metrics. The cache uses
//! `(ParserId, Range<u32>)` keys in an `IndexMap` protected by an `RwLock`
//! that permits concurrent reads. A `VecDeque` holds trace frames
//! up to the configured `trace_limit`.

pub mod flow;
mod stage;
pub use stage::StageTraceStep;
pub use flow::{
    RuntimeBridgeSignal, RuntimeBridgeSignalKind, StreamFlowConfig, StreamFlowMetrics,
    StreamFlowState,
};

use crate::span::Span;
use indexmap::IndexMap;
use serde::Serialize;
use smallvec::SmallVec;
use smol_str::SmolStr;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Default packrat cache budget when enabled, in bytes (4 MiB).
pub const DEFAULT_PACKRAT_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

/// Default limit on retained span trace frames.
pub const DEFAULT_TRACE_LIMIT: usize = 128;

/// Configuration for streaming parser state.
#[derive(Debug, Clone)]
pub struct StreamingStateConfig {
    /// Whether packrat caching is enabled.
    pub packrat_enabled: bool,
    /// The packrat cache budget in bytes.
    pub packrat_budget_bytes: u64,
    /// Whether span tracing is enabled.
    pub trace_enabled: bool,
    /// Maximum number of retained span trace frames.
    pub trace_limit: usize,
}

impl Default for StreamingStateConfig {
    fn default() -> Self {
        Self {
            packrat_enabled: true,
            packrat_budget_bytes: DEFAULT_PACKRAT_BUDGET_BYTES,
            trace_enabled: true,
            trace_limit: DEFAULT_TRACE_LIMIT,
        }
    }
}

/// Packrat statistics consumed directly by `collect-iterator-audit-metrics.py`.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct PackratStats {
    /// Total number of cache lookups.
    pub queries: u64,
    /// Number of cache hits.
    pub hits: u64,
    /// Current number of entries.
    pub entries: u64,
    /// Estimated total size in bytes.
    pub approx_bytes: u64,
    /// Number of entries removed by replacement.
    pub evictions: u64,
    /// Number of entries removed by pruning.
    pub pruned: u64,
    /// Number of entries evicted to enforce the byte budget.
    pub budget_drops: u64,
}

/// Span trace statistics reported by the CLI and diagnostics.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct SpanTraceStats {
    /// Number of retained frames.
    pub retained: u64,
    /// Number of discarded frames.
    pub dropped: u64,
}

/// Snapshot of packrat and span trace statistics.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct StreamMetrics {
    /// The packrat statistics.
    pub packrat: PackratStats,
    /// The span trace statistics.
    pub span_trace: SpanTraceStats,
}

/// Compact packrat snapshot for the CLI's `--emit parse-debug` output.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct PackratSnapshot {
    /// Current number of entries.
    pub entries: u64,
    /// Estimated total size in bytes.
    pub approx_bytes: u64,
}

/// A sample token retained in the packrat cache.
#[derive(Debug, Clone, Serialize)]
pub struct TokenSample {
    /// The token kind name.
    pub kind: SmolStr,
    /// The token's source spelling.
    pub lexeme: SmolStr,
}

/// One expected item stored in the packrat cache.
#[derive(Debug, Clone, Serialize)]
pub struct Expectation {
    /// A description of the expectation.
    pub description: SmolStr,
}

/// Packrat summary corresponding to `Diagnostic.expectation_summary`.
#[derive(Debug, Clone, Serialize)]
pub struct ExpectationSummary {
    /// The human-readable summary.
    pub humanized: Option<SmolStr>,
    /// The alternatives.
    pub alternatives: Vec<SmolStr>,
}

/// A value stored in the packrat cache.
#[derive(Debug, Clone, Serialize)]
pub struct PackratEntry {
    /// Representative tokens.
    pub sample_tokens: SmallVec<[TokenSample; 8]>,
    /// The expected items.
    pub expectations: Vec<Expectation>,
    /// The expected-item summary.
    pub summary: Option<ExpectationSummary>,
    /// Estimated size in bytes.
    approx_bytes: usize,
}

impl PackratEntry {
    /// Creates a packrat cache entry.
    pub fn new(
        sample_tokens: SmallVec<[TokenSample; 8]>,
        expectations: Vec<Expectation>,
        summary: Option<ExpectationSummary>,
    ) -> Self {
        let approx_bytes = Self::estimate_bytes(&sample_tokens, &expectations, summary.as_ref());
        Self {
            sample_tokens,
            expectations,
            summary,
            approx_bytes,
        }
    }

    /// Returns the estimated size in bytes.
    pub fn approx_bytes(&self) -> usize {
        self.approx_bytes
    }

    /// Calculates the estimated size in bytes.
    fn estimate_bytes(
        tokens: &SmallVec<[TokenSample; 8]>,
        expectations: &[Expectation],
        summary: Option<&ExpectationSummary>,
    ) -> usize {
        let token_bytes: usize = tokens
            .iter()
            .map(|token| token.kind.len() + token.lexeme.len() + 16)
            .sum();
        let expectation_bytes: usize = expectations.iter().map(|e| e.description.len() + 24).sum();
        let summary_bytes = summary
            .map(|s| {
                let humanized = s.humanized.as_ref().map(|v| v.len()).unwrap_or(0);
                let alternatives = s.alternatives.iter().map(|alt| alt.len()).sum::<usize>();
                humanized + alternatives + 32
            })
            .unwrap_or(0);
        token_bytes + expectation_bytes + summary_bytes + 48
    }
}

/// Serializable record containing a packrat key and its entry.
#[derive(Debug, Clone, Serialize)]
pub struct PackratCacheEntry {
    /// The parser ID.
    pub parser_id: u16,
    /// The start of the cached range.
    pub range_start: u32,
    /// The end of the cached range.
    pub range_end: u32,
    /// The packrat entry.
    pub entry: PackratEntry,
}

/// One span trace frame.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize)]
pub struct TraceFrame {
    /// An optional label.
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub label: Option<SmolStr>,
    /// The span being traced.
    pub span: Span,
}

/// Internal packrat cache key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PackratKey {
    /// The parser ID.
    parser_id: u16,
    /// The cached range.
    range: Range<u32>,
}

impl PackratKey {
    /// Creates a packrat cache key.
    fn new(parser_id: u16, range: Range<u32>) -> Self {
        Self { parser_id, range }
    }

    /// Returns the start offset.
    fn start(&self) -> u32 {
        self.range.start
    }
}

/// Internal atomic counters for packrat statistics.
#[derive(Debug, Default)]
struct PackratMetricsAtomic {
    /// Total number of lookups.
    queries: AtomicU64,
    /// Number of cache hits.
    hits: AtomicU64,
    /// Current number of entries.
    entries: AtomicU64,
    /// Estimated total size in bytes.
    approx_bytes: AtomicU64,
    /// Number of entries removed by replacement.
    evictions: AtomicU64,
    /// Number of entries removed by pruning.
    pruned: AtomicU64,
    /// Number of entries evicted to enforce the byte budget.
    budget_drops: AtomicU64,
}

impl PackratMetricsAtomic {
    /// Returns a snapshot of the current statistics.
    fn snapshot(&self) -> PackratStats {
        PackratStats {
            queries: self.queries.load(Ordering::Relaxed),
            hits: self.hits.load(Ordering::Relaxed),
            entries: self.entries.load(Ordering::Relaxed),
            approx_bytes: self.approx_bytes.load(Ordering::Relaxed),
            evictions: self.evictions.load(Ordering::Relaxed),
            pruned: self.pruned.load(Ordering::Relaxed),
            budget_drops: self.budget_drops.load(Ordering::Relaxed),
        }
    }

    /// Updates the statistics for a cache hit.
    fn observe_hit(&self) {
        self.queries.fetch_add(1, Ordering::Relaxed);
        self.hits.fetch_add(1, Ordering::Relaxed);
    }

    /// Updates the statistics for a cache miss.
    fn observe_miss(&self) {
        self.queries.fetch_add(1, Ordering::Relaxed);
    }

    /// Records the current number of entries.
    fn record_entries(&self, len: usize) {
        self.entries.store(len as u64, Ordering::Relaxed);
    }

    /// Adjusts the estimated total size.
    fn add_bytes(&self, added: i64) {
        if added == 0 {
            return;
        }
        let mut current = self.approx_bytes.load(Ordering::Relaxed) as i64;
        loop {
            let next = (current + added).max(0);
            match self.approx_bytes.compare_exchange(
                current as u64,
                next as u64,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual as i64,
            }
        }
    }

    /// Increments the replacement count.
    fn inc_evictions(&self, count: u64) {
        if count > 0 {
            self.evictions.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Increments the prune count.
    fn inc_pruned(&self, count: u64) {
        if count > 0 {
            self.pruned.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Increments the budget eviction count.
    fn inc_budget_drops(&self, count: u64) {
        if count > 0 {
            self.budget_drops.fetch_add(count, Ordering::Relaxed);
        }
    }
}

/// Internal atomic counters for span trace statistics.
#[derive(Debug, Default)]
struct SpanMetricsAtomic {
    /// Number of retained frames.
    retained: AtomicU64,
    /// Number of discarded frames.
    dropped: AtomicU64,
}

impl SpanMetricsAtomic {
    /// Returns a snapshot of the current statistics.
    fn snapshot(&self) -> SpanTraceStats {
        SpanTraceStats {
            retained: self.retained.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
        }
    }

    /// Increments the retained frame count.
    fn inc_retained(&self) {
        self.retained.fetch_add(1, Ordering::Relaxed);
    }

    /// Increments the discarded frame count.
    fn inc_dropped(&self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// Shared internal data for streaming state.
#[derive(Debug)]
struct StreamingStateShared {
    /// The packrat cache.
    packrat_cache: RwLock<IndexMap<PackratKey, PackratEntry>>,
    /// The span trace history.
    span_trace: RwLock<VecDeque<TraceFrame>>,
    /// The packrat statistics.
    packrat_metrics: PackratMetricsAtomic,
    /// The span trace statistics.
    span_metrics: SpanMetricsAtomic,
}

impl Default for StreamingStateShared {
    fn default() -> Self {
        Self {
            packrat_cache: RwLock::new(IndexMap::new()),
            span_trace: RwLock::new(VecDeque::new()),
            packrat_metrics: PackratMetricsAtomic::default(),
            span_metrics: SpanMetricsAtomic::default(),
        }
    }
}

/// Streaming parser state shared through an `Arc`.
#[derive(Debug, Clone)]
pub struct StreamingState {
    /// A reference to the shared state.
    shared: Arc<StreamingStateShared>,
    /// The runtime configuration.
    config: StreamingStateConfig,
}

impl Default for StreamingState {
    fn default() -> Self {
        Self::new(StreamingStateConfig::default())
    }
}

impl StreamingState {
    /// Creates streaming state from the configuration.
    pub fn new(config: StreamingStateConfig) -> Self {
        Self {
            shared: Arc::new(StreamingStateShared::default()),
            config,
        }
    }

    /// Returns the configuration.
    pub fn config(&self) -> &StreamingStateConfig {
        &self.config
    }

    /// Returns whether packrat caching is enabled.
    pub fn packrat_enabled(&self) -> bool {
        self.config.packrat_enabled
    }

    /// Returns whether span tracing is enabled.
    pub fn trace_enabled(&self) -> bool {
        self.config.trace_enabled
    }

    /// Looks up a packrat entry and records a hit or miss.
    pub fn lookup_packrat(&self, parser_id: u16, range: Range<u32>) -> Option<PackratEntry> {
        if !self.config.packrat_enabled {
            return None;
        }
        let key = PackratKey::new(parser_id, range);
        let cache = self.shared.packrat_cache.read().ok()?;
        let result = cache.get(&key).cloned();
        drop(cache);
        if result.is_some() {
            self.shared.packrat_metrics.observe_hit();
        } else {
            self.shared.packrat_metrics.observe_miss();
        }
        result
    }

    /// Inserts a packrat entry and evicts old entries if it exceeds the byte budget.
    pub fn store_packrat(&self, parser_id: u16, range: Range<u32>, entry: PackratEntry) {
        if !self.config.packrat_enabled {
            return;
        }
        let key = PackratKey::new(parser_id, range);
        let mut cache = match self.shared.packrat_cache.write() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        let added_bytes = entry.approx_bytes() as i64;
        let replaced_bytes = cache
            .insert(key, entry)
            .map(|previous| previous.approx_bytes() as i64)
            .unwrap_or(0);
        if replaced_bytes > 0 {
            self.shared.packrat_metrics.inc_evictions(1);
        }
        self.shared
            .packrat_metrics
            .add_bytes(added_bytes - replaced_bytes);
        self.shared.packrat_metrics.record_entries(cache.len());

        let mut evicted = 0u64;
        loop {
            if self.config.packrat_budget_bytes == 0 {
                break;
            }
            let current_bytes = self.shared.packrat_metrics.snapshot().approx_bytes;
            if current_bytes <= self.config.packrat_budget_bytes {
                break;
            }
            if let Some((_, removed)) = cache.shift_remove_index(0) {
                self.shared
                    .packrat_metrics
                    .add_bytes(-(removed.approx_bytes() as i64));
                evicted += 1;
            } else {
                break;
            }
        }
        if evicted > 0 {
            self.shared.packrat_metrics.record_entries(cache.len());
            self.shared.packrat_metrics.inc_evictions(evicted);
            self.shared.packrat_metrics.inc_budget_drops(evicted);
        }
    }

    /// Removes packrat entries before the specified offset.
    pub fn prune_packrat_before(&self, offset: u32) -> usize {
        if !self.config.packrat_enabled {
            return 0;
        }
        let mut cache = match self.shared.packrat_cache.write() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut removed = 0usize;
        let mut released_bytes: i64 = 0;
        cache.retain(|key, value| {
            let retain = key.start() >= offset;
            if !retain {
                removed += 1;
                released_bytes += value.approx_bytes() as i64;
            }
            retain
        });
        if removed > 0 {
            self.shared.packrat_metrics.record_entries(cache.len());
            self.shared.packrat_metrics.add_bytes(-released_bytes);
            self.shared.packrat_metrics.inc_pruned(removed as u64);
            self.shared.packrat_metrics.inc_evictions(removed as u64);
        }
        removed
    }

    /// Returns a snapshot of the packrat cache.
    pub fn packrat_snapshot(&self) -> PackratSnapshot {
        let stats = self.shared.packrat_metrics.snapshot();
        PackratSnapshot {
            entries: stats.entries,
            approx_bytes: stats.approx_bytes,
        }
    }

    /// Returns a copy of every packrat entry.
    pub fn packrat_cache_entries(&self) -> Option<Vec<PackratCacheEntry>> {
        if !self.config.packrat_enabled {
            return None;
        }
        let cache = match self.shared.packrat_cache.read() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        let entries = cache
            .iter()
            .map(|(key, entry)| PackratCacheEntry {
                parser_id: key.parser_id,
                range_start: key.range.start,
                range_end: key.range.end,
                entry: entry.clone(),
            })
            .collect::<Vec<_>>();
        Some(entries)
    }

    /// Returns the packrat statistics.
    pub fn packrat_stats(&self) -> PackratStats {
        self.shared.packrat_metrics.snapshot()
    }

    /// Appends a span trace frame.
    pub fn push_span_trace(&self, label: Option<SmolStr>, span: Span) {
        if !self.config.trace_enabled {
            return;
        }
        let mut trace = match self.shared.span_trace.write() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        trace.push_back(TraceFrame { label, span });
        self.shared.span_metrics.inc_retained();
        let limit = self.config.trace_limit.max(1);
        while trace.len() > limit {
            trace.pop_front();
            self.shared.span_metrics.inc_dropped();
        }
    }

    /// Returns the span trace and clears the history.
    pub fn drain_span_trace(&self) -> Vec<TraceFrame> {
        if !self.config.trace_enabled {
            return Vec::new();
        }
        let mut trace = match self.shared.span_trace.write() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        trace.drain(..).collect()
    }

    /// Returns the span trace statistics.
    pub fn span_trace_stats(&self) -> SpanTraceStats {
        self.shared.span_metrics.snapshot()
    }

    /// Returns a snapshot of packrat and span trace statistics.
    pub fn metrics_snapshot(&self) -> StreamMetrics {
        StreamMetrics {
            packrat: self.packrat_stats(),
            span_trace: self.span_trace_stats(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(bytes: usize) -> PackratEntry {
        let lexeme = SmolStr::new_inline("token");
        let mut tokens = SmallVec::<[TokenSample; 8]>::new();
        tokens.push(TokenSample {
            kind: SmolStr::new_inline("ident"),
            lexeme,
        });
        let expectations = vec![Expectation {
            description: SmolStr::new_inline("identifier"),
        }];
        let summary = Some(ExpectationSummary {
            humanized: Some(SmolStr::new_inline("identifier expected")),
            alternatives: vec![SmolStr::new_inline("IDENT")],
        });
        let entry = PackratEntry::new(tokens, expectations, summary);
        // An entry normally takes roughly 100 bytes or more. Use a custom estimate for this test.
        if bytes == 0 {
            entry
        } else {
            PackratEntry {
                approx_bytes: bytes,
                ..entry
            }
        }
    }

    #[test]
    fn lookup_updates_queries_and_hits() {
        let state = StreamingState::default();
        let key_range = 0..8;
        state.store_packrat(1, key_range.clone(), sample_entry(64));
        assert!(state.lookup_packrat(1, key_range.clone()).is_some());
        assert!(state.lookup_packrat(1, 8..16).is_none());
        let stats = state.packrat_stats();
        assert_eq!(stats.queries, 2);
        assert_eq!(stats.hits, 1);
    }

    #[test]
    fn enforce_budget() {
        let config = StreamingStateConfig {
            packrat_enabled: true,
            packrat_budget_bytes: 64,
            trace_enabled: false,
            trace_limit: DEFAULT_TRACE_LIMIT,
        };
        let state = StreamingState::new(config);
        for idx in 0..4 {
            state.store_packrat(1, (idx * 10)..(idx * 10 + 5), sample_entry(48));
        }
        let stats = state.packrat_stats();
        assert!(stats.approx_bytes <= 64);
        assert!(stats.budget_drops > 0);
    }

    #[test]
    fn prune_removes_older_entries() {
        let state = StreamingState::default();
        state.store_packrat(1, 0..5, sample_entry(32));
        state.store_packrat(1, 10..15, sample_entry(32));
        let removed = state.prune_packrat_before(5);
        assert_eq!(removed, 1);
        let stats = state.packrat_stats();
        assert_eq!(stats.entries, 1);
    }

    #[test]
    fn span_trace_respects_limit() {
        let config = StreamingStateConfig {
            packrat_enabled: false,
            packrat_budget_bytes: 0,
            trace_enabled: true,
            trace_limit: 2,
        };
        let state = StreamingState::new(config);
        state.push_span_trace(None, Span::new(0, 1));
        state.push_span_trace(None, Span::new(1, 2));
        state.push_span_trace(None, Span::new(2, 3));
        assert_eq!(state.drain_span_trace().len(), 2);
        let stats = state.span_trace_stats();
        assert_eq!(stats.retained, 3);
        assert_eq!(stats.dropped, 1);
    }

    #[test]
    fn packrat_stats_are_serializable() {
        let state = StreamingState::default();
        state.store_packrat(1, 0..5, sample_entry(32));
        let stats = state.packrat_stats();
        let value = serde_json::to_value(stats).expect("serialize stats");
        assert!(value.get("queries").is_some());
        assert!(value.get("hits").is_some());
    }
}
