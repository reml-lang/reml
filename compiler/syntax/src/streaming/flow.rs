//! Flow control and runtime bridge signals for streaming execution.
//!
//! Provides an internal API for configuration, metrics, and runtime notifications
//! during streaming parsing and type checking.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use crate::diagnostic::DiagnosticBuilder;
use crate::parser::StreamingRecoverController;
use super::StageTraceStep;
use serde::Serialize;

/// Streaming runtime configuration derived from CLI flags.
#[derive(Debug, Clone, Default)]
pub struct StreamFlowConfig {
    /// Whether streaming is enabled.
    pub enabled: bool,
    /// Whether packrat caching is enabled.
    pub packrat_enabled: bool,
    /// A resume hint.
    pub resume_hint: Option<String>,
    /// The checkpoint name.
    pub checkpoint: Option<String>,
    /// The flow control policy name.
    pub flow_policy: Option<String>,
    /// The upper limit on flow latency.
    pub flow_max_lag: Option<u64>,
    /// Minimum byte demand.
    pub demand_min_bytes: Option<u64>,
    /// Preferred byte demand.
    pub demand_preferred_bytes: Option<u64>,
}

/// Maximum number of bridge signals to retain.
const BRIDGE_SIGNAL_HISTORY_LIMIT: usize = 16;

/// Metrics for streaming execution.
#[derive(Debug, Clone, Copy, Default)]
pub struct StreamFlowMetrics {
    /// Number of closed checkpoints.
    pub checkpoints_closed: u32,
    /// Number of await signals.
    pub await_count: u32,
    /// Number of resume signals.
    pub resume_count: u32,
    /// Number of backpressure signals.
    pub backpressure_count: u32,
}

/// Kind of runtime bridge signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeBridgeSignalKind {
    Await,
    Resume,
    Backpressure,
}

impl RuntimeBridgeSignalKind {
    /// Returns the signal kind label.
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeBridgeSignalKind::Await => "await",
            RuntimeBridgeSignalKind::Resume => "resume",
            RuntimeBridgeSignalKind::Backpressure => "backpressure",
        }
    }
}

/// A notification from the streaming runtime bridge.
#[derive(Debug, Clone, Serialize)]
pub struct RuntimeBridgeSignal {
    /// The notification kind.
    pub kind: RuntimeBridgeSignalKind,
    /// The parser position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parser_offset: Option<usize>,
    /// The stream sequence number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_sequence: Option<u64>,
    /// The stage associated with the notification.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// The required capability label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// An additional message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The stage transition trace.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stage_trace: Vec<StageTraceStep>,
}

impl RuntimeBridgeSignal {
    /// Returns the note if present, or the signal kind label otherwise.
    pub fn normalized_reason(&self) -> String {
        self.note
            .as_deref()
            .map(|note| note.to_owned())
            .unwrap_or_else(|| self.kind.as_str().to_string())
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BridgeMetrics {
    /// Total number of await signals.
    await_count: u32,
    /// Total number of resume signals.
    resume_count: u32,
    /// Total number of backpressure signals.
    backpressure_count: u32,
}

impl BridgeMetrics {
    /// Updates the counter for the signal kind.
    fn record(&mut self, kind: RuntimeBridgeSignalKind) {
        match kind {
            RuntimeBridgeSignalKind::Await => self.await_count = self.await_count.saturating_add(1),
            RuntimeBridgeSignalKind::Resume => {
                self.resume_count = self.resume_count.saturating_add(1)
            }
            RuntimeBridgeSignalKind::Backpressure => {
                self.backpressure_count = self.backpressure_count.saturating_add(1)
            }
        }
    }
}

/// Handle to shared streaming state.
#[derive(Debug, Clone)]
pub struct StreamFlowState {
    /// A reference to the shared state.
    inner: Arc<Mutex<StreamFlowInner>>,
}

#[derive(Debug)]
struct StreamFlowInner {
    /// The runtime configuration.
    config: StreamFlowConfig,
    /// Number of closed checkpoints.
    checkpoints_closed: u32,
    /// Totals for runtime bridge notifications.
    bridge_metrics: BridgeMetrics,
    /// Recent bridge notification history.
    bridge_signals: VecDeque<RuntimeBridgeSignal>,
}

impl StreamFlowState {
    /// Creates flow state from the configuration.
    pub fn new(config: StreamFlowConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(StreamFlowInner {
                config,
                checkpoints_closed: 0,
                bridge_metrics: BridgeMetrics::default(),
                bridge_signals: VecDeque::new(),
            })),
        }
    }

    /// Returns whether streaming is enabled.
    pub fn enabled(&self) -> bool {
        self.with_inner(|inner| inner.config.enabled)
            .unwrap_or(false)
    }

    /// Returns the current configuration.
    pub fn config(&self) -> Option<StreamFlowConfig> {
        self.with_inner(|inner| inner.config.clone())
    }

    /// Closes a checkpoint.
    pub fn checkpoint_end(
        &self,
        controller: &mut StreamingRecoverController,
        diagnostics: &mut DiagnosticBuilder,
    ) {
        controller.checkpoint_end(diagnostics);
        if let Ok(mut inner) = self.inner.lock() {
            inner.checkpoints_closed += 1;
        }
    }

    /// Returns a snapshot of the metrics.
    pub fn metrics(&self) -> StreamFlowMetrics {
        self.with_inner(|inner| StreamFlowMetrics {
            checkpoints_closed: inner.checkpoints_closed,
            await_count: inner.bridge_metrics.await_count,
            resume_count: inner.bridge_metrics.resume_count,
            backpressure_count: inner.bridge_metrics.backpressure_count,
        })
        .unwrap_or_default()
    }

    /// Records a bridge signal.
    pub fn record_bridge_signal(&self, signal: RuntimeBridgeSignal) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.record_bridge_signal(signal);
        }
    }

    /// Returns the latest bridge signal.
    pub fn latest_bridge_signal(&self) -> Option<RuntimeBridgeSignal> {
        self.with_inner(|inner| inner.bridge_signals.back().cloned())
            .flatten()
    }

    /// Provides read-only access to the internal state.
    fn with_inner<T>(&self, f: impl FnOnce(&StreamFlowInner) -> T) -> Option<T> {
        self.inner.lock().ok().map(|inner| f(&inner))
    }
}

impl StreamFlowInner {
    /// Records the bridge signal in the history and updates the metrics.
    fn record_bridge_signal(&mut self, signal: RuntimeBridgeSignal) {
        self.bridge_metrics.record(signal.kind);
        self.bridge_signals.push_back(signal);
        if self.bridge_signals.len() > BRIDGE_SIGNAL_HISTORY_LIMIT {
            self.bridge_signals.pop_front();
        }
    }
}
