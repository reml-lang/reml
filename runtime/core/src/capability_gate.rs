//! Minimal interface for shared algorithms to call a consumer-owned capability registry.

use crate::stage::{StageId, StageRequirement};
use std::{error::Error, fmt};

/// Capability validation input required by shared algorithms.
#[derive(Debug, Clone, Copy)]
pub struct CapabilityCheck<'a> {
    pub id: &'a str,
    pub stage: StageRequirement,
    pub required_effects: &'a [String],
}

/// Shared representation of a validation failure from a consumer registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityGateFailure {
    pub capability_id: String,
    pub message: String,
}

impl CapabilityGateFailure {
    pub fn new(capability_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            capability_id: capability_id.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CapabilityGateFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for CapabilityGateFailure {}

/// Validates capabilities while leaving ownership and global state with the consumer registry.
pub trait CapabilityGate {
    fn verify_capability(
        &self,
        check: CapabilityCheck<'_>,
    ) -> Result<StageId, CapabilityGateFailure>;
}
