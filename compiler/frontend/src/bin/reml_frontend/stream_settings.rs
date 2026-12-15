//! Owns stream settings and projects them into flow configuration.
use reml_frontend::streaming::StreamFlowConfig;
#[derive(Clone, Default)]
/// Streaming runner settings.
pub(super) struct StreamSettings {
    pub(super) enabled: bool,
    pub(super) resume_hint: Option<String>,
    pub(super) flow_policy: Option<String>,
    pub(super) flow_max_lag: Option<u64>,
    pub(super) demand_min_bytes: Option<u64>,
    pub(super) demand_preferred_bytes: Option<u64>,
    pub(super) checkpoint: Option<String>,
    pub(super) chunk_size: Option<u64>,
}

impl StreamSettings {
    /// Builds the flow configuration.
    pub(super) fn to_flow_config(&self, packrat_enabled: bool) -> StreamFlowConfig {
        StreamFlowConfig {
            enabled: self.enabled,
            packrat_enabled,
            resume_hint: self.resume_hint.clone(),
            checkpoint: self.checkpoint.clone(),
            flow_policy: self.flow_policy.clone(),
            flow_max_lag: self.flow_max_lag,
            demand_min_bytes: self.demand_min_bytes,
            demand_preferred_bytes: self.demand_preferred_bytes,
        }
    }
}
