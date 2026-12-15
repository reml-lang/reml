//! Required audit fields for permissive plugin operation.
//!
//! Phase 1 uses this type to connect `policy_profile = permissive`
//! to the missing-field validation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::audit::{missing_plugin_permissive_audit_fields, PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS};

/// Eight audit fields required by `policy_profile = permissive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermissiveAuditFields {
    /// Reason code for the policy exception.
    pub reason_code: String,
    /// Detailed reason for the policy exception.
    pub reason_detail: String,
    /// Acting principal ID.
    pub actor_id: String,
    /// Credential kind of the acting principal.
    pub actor_authn: String,
    /// Target plugin ID.
    pub target_plugin: String,
    /// Target artifact digest.
    pub target_digest: String,
    /// Scope of the policy exception.
    pub effective_scope: String,
    /// Expiration time of the exception, expected as an RFC 3339 string.
    pub expires_at: String,
}

impl PermissiveAuditFields {
    /// Lists the required field names.
    pub fn required_keys() -> &'static [&'static str] {
        PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS
    }

    /// Finds missing fields in the audit metadata.
    pub fn missing_from_metadata(metadata: &Map<String, Value>) -> Vec<String> {
        missing_plugin_permissive_audit_fields(metadata)
    }

    /// Checks the audit metadata for missing or invalid fields.
    pub fn validate_metadata(metadata: &Map<String, Value>) -> PermissiveAuditValidation {
        let missing = Self::missing_from_metadata(metadata);
        let invalid = Self::required_keys()
            .iter()
            .filter_map(|key| {
                let value = metadata.get(*key)?;
                match value {
                    Value::String(raw) if !raw.trim().is_empty() => None,
                    _ => Some((*key).to_string()),
                }
            })
            .collect();
        PermissiveAuditValidation { missing, invalid }
    }
}

/// Result of validating permissive-mode audit fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissiveAuditValidation {
    /// Missing required keys.
    pub missing: Vec<String>,
    /// Required keys with invalid values, including empty strings and non-string values.
    pub invalid: Vec<String>,
}

impl PermissiveAuditValidation {
    /// Returns whether there are validation errors.
    pub fn is_ok(&self) -> bool {
        self.missing.is_empty() && self.invalid.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::PermissiveAuditFields;
    use serde_json::{Map, Value};

    #[test]
    fn permissive_audit_fields_define_eight_required_keys() {
        assert_eq!(PermissiveAuditFields::required_keys().len(), 8);
    }

    #[test]
    fn permissive_audit_fields_can_detect_missing_metadata_keys() {
        let mut metadata = Map::new();
        metadata.insert(
            "reason_code".into(),
            Value::String("manual_override".into()),
        );
        metadata.insert("reason_detail".into(), Value::String("temporary".into()));
        metadata.insert("actor_id".into(), Value::String("user:alice".into()));

        let missing = PermissiveAuditFields::missing_from_metadata(&metadata);
        assert!(missing.contains(&"actor_authn".to_string()));
        assert!(missing.contains(&"target_plugin".to_string()));
        assert!(missing.contains(&"target_digest".to_string()));
        assert!(missing.contains(&"effective_scope".to_string()));
        assert!(missing.contains(&"expires_at".to_string()));
    }

    #[test]
    fn permissive_audit_fields_detect_invalid_values() {
        let mut metadata = Map::new();
        for key in PermissiveAuditFields::required_keys() {
            metadata.insert((*key).to_string(), Value::String("ok".to_string()));
        }
        metadata.insert("reason_detail".into(), Value::String("".into()));
        metadata.insert("expires_at".into(), Value::Bool(true));

        let validation = PermissiveAuditFields::validate_metadata(&metadata);
        assert!(validation.missing.is_empty());
        assert!(validation.invalid.contains(&"reason_detail".to_string()));
        assert!(validation.invalid.contains(&"expires_at".to_string()));
        assert!(!validation.is_ok());
    }
}
