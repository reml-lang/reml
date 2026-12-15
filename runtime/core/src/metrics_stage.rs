use crate::{
    capability::registry::{CapabilityError, CapabilityRegistry},
    stage::{StageId, StageRequirement},
};

/// Capability ID required by the metrics and audit APIs.
pub const METRIC_CAPABILITY_ID: &str = "metrics.emit";
/// Stage required by the metrics API.
pub const METRIC_STAGE_REQUIREMENT: StageRequirement = StageRequirement::Exact(StageId::Stable);
const METRIC_REQUIRED_EFFECTS: [&str; 1] = ["audit"];

/// Returns the effect tags required by the metrics API.
pub fn metric_required_effects() -> Vec<String> {
    METRIC_REQUIRED_EFFECTS
        .iter()
        .map(|value| value.to_string())
        .collect()
}

/// Stage validation result for the `metrics.emit` capability.
#[derive(Debug, Clone)]
pub struct MetricsStageGuard {
    requirement: StageRequirement,
    actual_stage: StageId,
    required_effects: Vec<String>,
}

impl MetricsStageGuard {
    /// Validates the capability against the supplied stage requirement.
    pub fn verify(
        requirement: StageRequirement,
        required_effects: &[String],
    ) -> Result<Self, CapabilityError> {
        let registry = CapabilityRegistry::registry();
        let actual_stage = registry.verify_capability_stage(
            METRIC_CAPABILITY_ID,
            requirement,
            required_effects,
        )?;
        Ok(Self {
            requirement,
            actual_stage,
            required_effects: required_effects.to_vec(),
        })
    }

    /// Stage requirement used for validation.
    pub fn requirement(&self) -> StageRequirement {
        self.requirement
    }

    /// Stage that was accepted.
    pub fn actual_stage(&self) -> StageId {
        self.actual_stage
    }

    /// Required effect tags.
    pub fn required_effects(&self) -> &[String] {
        &self.required_effects
    }
}
