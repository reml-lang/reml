//! Provides security validation and audit contexts for the FFI boundary.
//!
//! [`SecurityPolicy`] validates capability requirements, and [`CallOptions`] combines
//! audit settings with stage requirements.

use crate::{
    audit::{AuditContext, AuditError, AuditSink},
    capability_handle::SecurityCapability,
    CapabilityDescriptor, StageId, StageRequirement,
};
use serde_json::json;
use std::fmt;

/// Security policy.
#[derive(Debug, Clone)]
pub struct SecurityPolicy {
    /// Allowed stage condition.
    pub required_stage: StageRequirement,
    /// Effect scope required by the call.
    pub required_effects: Vec<String>,
}

impl SecurityPolicy {
    /// Creates a policy with the given stage requirement and effect scope.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime_ffi::security::SecurityPolicy;
    /// # use reml_runtime_ffi::{StageId, StageRequirement};
    /// let policy = SecurityPolicy::new(
    ///     StageRequirement::Exact(StageId::Stable),
    ///     vec!["ffi".to_string()],
    /// );
    /// assert_eq!(policy.required_effects, vec!["ffi"]);
    /// ```
    pub fn new(required_stage: StageRequirement, required_effects: Vec<String>) -> Self {
        Self {
            required_stage,
            required_effects,
        }
    }

    /// Validates a capability descriptor against this policy.
    ///
    /// # Errors
    ///
    /// Returns [`SecurityError::StageViolation`] if the stage fails to meet `required_stage`,
    /// or [`SecurityError::EffectViolation`] if required effects are missing.
    ///
    /// # Notes
    ///
    /// - `descriptor` is borrowed for reading.
    /// - The result retains no reference to `descriptor`.
    /// - The function evaluates its inputs without updating shared state.
    pub fn verify(&self, descriptor: &CapabilityDescriptor) -> Result<(), SecurityError> {
        if !self.required_stage.matches(descriptor.stage) {
            return Err(SecurityError::StageViolation {
                required: self.required_stage,
                actual: descriptor.stage,
                capability: descriptor.id.clone(),
            });
        }

        let missing: Vec<String> = self
            .required_effects
            .iter()
            .filter(|effect| {
                !descriptor
                    .effect_scope
                    .iter()
                    .any(|actual| actual == effect.as_str())
            })
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err(SecurityError::EffectViolation {
                capability: descriptor.id.clone(),
                missing,
            });
        }

        Ok(())
    }
}

impl SecurityCapability {
    /// Validates the stored descriptor against the given policy.
    ///
    /// # Errors
    ///
    /// Returns [`SecurityError`] under the same conditions as [`SecurityPolicy::verify`].
    pub fn enforce(&self, policy: &SecurityPolicy) -> Result<(), SecurityError> {
        policy.verify(&self.descriptor)
    }
}

/// Options for an FFI call.
#[derive(Debug, Clone)]
pub struct CallOptions {
    /// Audit log destination.
    pub audit_sink: AuditSink,
    /// Security policy used for capability validation.
    pub security_policy: SecurityPolicy,
    /// Stage requirement recorded in the audit metadata.
    pub stage_requirement: StageRequirement,
}

impl CallOptions {
    /// Creates call options that combine audit and security settings.
    pub fn new(
        audit_sink: AuditSink,
        security_policy: SecurityPolicy,
        stage_requirement: StageRequirement,
    ) -> Self {
        Self {
            audit_sink,
            security_policy,
            stage_requirement,
        }
    }

    /// Builds an audit context for an FFI call.
    ///
    /// Stores `stage_requirement` in the metadata under the `stage_requirement` key.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] if [`AuditContext::new`] fails.
    ///
    /// # Notes
    ///
    /// - `symbol` is borrowed for the duration of the call, and the result retains no reference to it.
    /// - Ownership of the resulting [`AuditContext`] transfers to the caller.
    pub fn new_context(&self, symbol: &str) -> Result<AuditContext, AuditError> {
        let stage_meta = json!({ "stage_requirement": self.stage_requirement.to_string() });
        let ctx = AuditContext::new("ffi", symbol, self.audit_sink.clone())?;
        Ok(ctx.with_metadata(stage_meta.as_object().cloned().unwrap_or_default()))
    }
}

/// Security policy violation.
#[derive(Debug)]
pub enum SecurityError {
    /// The actual stage fails to meet the required stage condition.
    StageViolation {
        /// Stage condition required by the policy.
        required: StageRequirement,
        /// Actual stage of the capability being validated.
        actual: StageId,
        /// ID of the capability that violated the policy.
        capability: String,
    },
    /// Required effects are missing.
    EffectViolation {
        /// ID of the capability that violated the policy.
        capability: String,
        /// Names of the missing effects.
        missing: Vec<String>,
    },
}

impl fmt::Display for SecurityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecurityError::StageViolation {
                required,
                actual,
                capability,
            } => write!(
                f,
                "SecurityPolicy: '{}' は stage {} を要求していますが、実際は {} です",
                capability, required, actual
            ),
            SecurityError::EffectViolation {
                capability,
                missing,
            } => write!(
                f,
                "SecurityPolicy: '{}' に required effects {} がありません",
                capability,
                missing.join(", ")
            ),
        }
    }
}

impl std::error::Error for SecurityError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CapabilityDescriptor, CapabilityProvider, StageId};

    #[test]
    fn security_policy_effect_missing() {
        let desc = CapabilityDescriptor::new(
            "ffi.cap",
            StageId::Stable,
            vec![String::from("ffi")],
            CapabilityProvider::Core,
        );
        let policy = SecurityPolicy::new(
            StageRequirement::Exact(StageId::Stable),
            vec!["audit".into(), "ffi".into()],
        );
        let err = policy
            .verify(&desc)
            .expect_err("missing effect を検出できるはず");
        assert!(matches!(err, SecurityError::EffectViolation { .. }));
    }

    #[test]
    fn call_options_context_metadata() {
        let sink = AuditSink::new();
        let policy =
            SecurityPolicy::new(StageRequirement::AtLeast(StageId::Beta), vec!["ffi".into()]);
        let options = CallOptions::new(
            sink.clone(),
            policy,
            StageRequirement::AtLeast(StageId::Beta),
        );
        let ctx = options.new_context("symbol-name").unwrap();
        assert!(ctx.log("test", json!({"ok": true})).is_ok());
        let entries = sink.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].metadata["stage_requirement"], "at_least(beta)");
    }
}
