//! Target profile document shared by the CLI, compiler, and runtime.

use crate::cli::{CanonicalTarget, TargetSelector};
use serde::{Deserialize, Serialize};

pub const TARGET_PROFILE_SCHEMA: &str = "reml.target-profile/1";

/// ターゲットの選択入力、正準名、および採用した定義の出所。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTargetProfile {
    pub selector: TargetSelector,
    pub canonical_target: CanonicalTarget,
    pub profile: Option<TargetProfileDocument>,
    pub source: String,
    pub origin: TargetProfileOrigin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetProfileOrigin {
    Builtin,
    ExplicitJson,
    Project,
    Compatibility,
    Environment,
    Toolchain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetProfileDocument {
    pub schema: String,
    pub id: String,
    pub canonical_target: CanonicalTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdlib_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_revision: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

impl TargetProfileDocument {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != TARGET_PROFILE_SCHEMA {
            return Err("target.profile.schema_unsupported");
        }
        if !valid_profile_id(&self.id) {
            return Err("target.profile.id_invalid");
        }
        if self
            .stdlib_version
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
            || self
                .runtime_revision
                .as_ref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err("target.profile.version_empty");
        }
        if self
            .capabilities
            .iter()
            .any(|id| !reml_mir::is_canonical_capability_id(id))
        {
            return Err("target.profile.capability_id_invalid");
        }
        if self.capabilities.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("target.profile.capabilities_not_canonical");
        }
        Ok(())
    }
}

pub fn valid_profile_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_id_rejects_path_traversal() {
        assert!(valid_profile_id("wasm-edge_v1"));
        assert!(!valid_profile_id("../edge"));
        assert!(!valid_profile_id("nested/edge"));
    }
}
