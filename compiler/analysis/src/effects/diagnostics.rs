//! Helpers for recording effect diagnostic details in JSON metadata.
//!
//! These APIs record stage and capability mismatches in `extensions` and
//! `audit_metadata` using a shared format.

use crate::typeck::StageRequirement;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Helper for writing stage and capability differences from effect diagnostics to JSON fields.
///
/// # Examples
///
/// ```
/// # use reml_frontend::effects::diagnostics::{CapabilityMismatch, EffectDiagnostic};
/// # use reml_frontend::typeck::{StageId, StageRequirement};
/// # use serde_json::Map;
/// let mismatch = CapabilityMismatch::new(
///     "iterator.collect",
///     StageRequirement::Exact(StageId::beta()),
///     StageRequirement::Exact(StageId::stable()),
/// );
/// let mut extensions = Map::new();
/// let mut metadata = Map::new();
/// EffectDiagnostic::apply_stage_violation(&mismatch, &mut extensions, &mut metadata);
/// ```
pub struct EffectDiagnostic;

/// Difference between the required and actual stage for a capability.
///
/// # Examples
///
/// ```
/// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
/// # use reml_frontend::typeck::{StageId, StageRequirement};
/// let mismatch = CapabilityMismatch::new(
///     "iterator.collect",
///     StageRequirement::Exact(StageId::beta()),
///     StageRequirement::Exact(StageId::stable()),
/// );
/// assert_eq!(mismatch.capability(), "iterator.collect");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityMismatch {
    /// Capability ID.
    capability: String,
    /// Required stage constraint.
    required: StageRequirement,
    /// Actual stage constraint.
    actual: StageRequirement,
}

impl CapabilityMismatch {
    /// Creates a capability mismatch record.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert_eq!(mismatch.capability(), "iterator.collect");
    /// ```
    pub fn new(
        capability: impl Into<String>,
        required: StageRequirement,
        actual: StageRequirement,
    ) -> Self {
        Self {
            capability: capability.into(),
            required,
            actual,
        }
    }

    /// Returns the capability ID.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert_eq!(mismatch.capability(), "iterator.collect");
    /// ```
    pub fn capability(&self) -> &str {
        &self.capability
    }

    /// Returns the required stage constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert!(matches!(mismatch.required(), StageRequirement::Exact(_)));
    /// ```
    pub fn required(&self) -> &StageRequirement {
        &self.required
    }

    /// Returns the actual stage constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert!(matches!(mismatch.actual(), StageRequirement::Exact(_)));
    /// ```
    pub fn actual(&self) -> &StageRequirement {
        &self.actual
    }

    /// Returns the required stage label.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert_eq!(mismatch.required_label(), "beta");
    /// ```
    pub fn required_label(&self) -> String {
        self.required.label()
    }

    /// Returns the actual stage label.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::CapabilityMismatch;
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// assert_eq!(mismatch.actual_label(), "stable");
    /// ```
    pub fn actual_label(&self) -> String {
        self.actual.label()
    }
}

impl EffectDiagnostic {
    /// Embeds stage and capability mismatches in `extensions` and `audit_metadata`.
    ///
    /// Updates `effects.capability`, `effects.stage.*`, and the audit fields under
    /// `capability.*` using a shared format.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_frontend::effects::diagnostics::{CapabilityMismatch, EffectDiagnostic};
    /// # use reml_frontend::typeck::{StageId, StageRequirement};
    /// # use serde_json::Map;
    /// let mismatch = CapabilityMismatch::new(
    ///     "iterator.collect",
    ///     StageRequirement::Exact(StageId::beta()),
    ///     StageRequirement::Exact(StageId::stable()),
    /// );
    /// let mut extensions = Map::new();
    /// let mut metadata = Map::new();
    /// EffectDiagnostic::apply_stage_violation(&mismatch, &mut extensions, &mut metadata);
    /// assert!(extensions.contains_key("effect.stage.required"));
    /// assert!(metadata.contains_key("capability.mismatch"));
    /// ```
    pub fn apply_stage_violation(
        mismatch: &CapabilityMismatch,
        extensions: &mut Map<String, Value>,
        metadata: &mut Map<String, Value>,
    ) {
        let capability = mismatch.capability().to_string();
        let required_label = mismatch.required_label();
        let actual_label = mismatch.actual_label();

        let stage_difference = json!({
            "expected": required_label,
            "actual": actual_label,
        });

        let effects_entry = extensions
            .entry("effects".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let effects_object = ensure_object(effects_entry);
        effects_object.insert("capability".to_string(), json!(capability.clone()));
        let stage_entry = effects_object
            .entry("stage".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let stage_object = ensure_object(stage_entry);
        stage_object.insert("required".to_string(), json!(required_label.clone()));
        stage_object.insert("actual".to_string(), json!(actual_label.clone()));
        stage_object.insert("capability".to_string(), json!(capability.clone()));
        stage_object.insert("mismatch".to_string(), stage_difference.clone());

        extensions.insert("effect.capability".to_string(), json!(capability.clone()));
        extensions.insert(
            "effect.stage.required".to_string(),
            json!(required_label.clone()),
        );
        extensions.insert(
            "effect.stage.actual".to_string(),
            json!(actual_label.clone()),
        );

        metadata.insert("effect.capability".to_string(), json!(capability.clone()));
        metadata.insert(
            "effect.stage.required".to_string(),
            json!(required_label.clone()),
        );
        metadata.insert(
            "effect.stage.actual".to_string(),
            json!(actual_label.clone()),
        );
        metadata.insert("capability.id".to_string(), json!(capability.clone()));
        metadata.insert(
            "capability.expected_stage".to_string(),
            json!(required_label.clone()),
        );
        metadata.insert(
            "capability.actual_stage".to_string(),
            json!(actual_label.clone()),
        );
        metadata.insert("capability.mismatch".to_string(), stage_difference);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::StageId;

    /// Builds `StageRequirement::Exact` for tests.
    fn requirement_exact(stage: StageId) -> StageRequirement {
        StageRequirement::Exact(stage)
    }

    #[test]
    fn stage_violation_applies_metadata() {
        let mismatch = CapabilityMismatch::new(
            "iterator.collect",
            requirement_exact(StageId::beta()),
            requirement_exact(StageId::stable()),
        );
        let mut extensions = Map::new();
        let mut metadata = Map::new();

        EffectDiagnostic::apply_stage_violation(&mismatch, &mut extensions, &mut metadata);

        let effects = extensions
            .get("effects")
            .and_then(|value| value.get("capability").cloned());
        assert_eq!(effects, Some(Value::String("iterator.collect".to_string())));
        assert_eq!(
            extensions.get("effect.stage.required"),
            Some(&json!("beta"))
        );
        assert_eq!(
            metadata.get("capability.expected_stage"),
            Some(&json!("beta"))
        );
        assert!(metadata.contains_key("capability.mismatch"));
    }
}

/// Ensures the value is a JSON object and returns its map.
///
/// # Examples
///
/// ```
/// use reml_analysis::effects::diagnostics::ensure_object;
/// use serde_json::{Map, Value};
///
/// let mut value = Value::Null;
/// let object = ensure_object(&mut value);
/// object.insert("key".to_string(), Value::String("value".to_string()));
/// assert_eq!(value.as_object().and_then(|map| map.get("key")), Some(&Value::String("value".to_string())));
/// ```
pub fn ensure_object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    value
        .as_object_mut()
        .expect("value should be converted into an object")
}
