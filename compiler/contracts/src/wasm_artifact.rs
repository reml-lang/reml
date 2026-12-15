//! Reproducibility and verification manifest attached to Reml WebAssembly artifacts.

use crate::execution::ExecutionTargetContract;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const WASM_ARTIFACT_MANIFEST_SCHEMA: &str = "reml.wasm-artifact/1";
pub const CORE_MODULE_SIZE_BUDGET_BYTES: u64 = 1024 * 1024;
pub const COMPONENT_SIZE_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WasmLaunchRequirement {
    pub function: String,
    pub id: String,
    pub stage: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmArtifactManifest {
    pub schema: String,
    pub compiler_version: String,
    pub target_contract: ExecutionTargetContract,
    pub artifact_kind: String,
    pub entry_model: String,
    pub toolchain: BTreeMap<String, String>,
    pub digests: BTreeMap<String, String>,
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch_capability_requirements: Vec<WasmLaunchRequirement>,
    pub validation_passed: bool,
    pub size_bytes: u64,
    pub limits: BTreeMap<String, u64>,
}

impl WasmArtifactManifest {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != WASM_ARTIFACT_MANIFEST_SCHEMA {
            return Err("execution.wasm.artifact_manifest_schema_invalid");
        }
        self.target_contract.validate()?;
        if !matches!(self.artifact_kind.as_str(), "core_module" | "component") {
            return Err("execution.wasm.artifact_kind_invalid");
        }
        if !matches!(self.entry_model.as_str(), "reactor" | "command") {
            return Err("execution.wasm.entry_model_invalid");
        }
        if !self.validation_passed || self.size_bytes == 0 {
            return Err("execution.wasm.artifact_not_validated");
        }
        let size_budget = match self.artifact_kind.as_str() {
            "core_module" => CORE_MODULE_SIZE_BUDGET_BYTES,
            "component" => COMPONENT_SIZE_BUDGET_BYTES,
            _ => return Err("execution.wasm.artifact_kind_invalid"),
        };
        if self.size_bytes > size_budget {
            return Err("execution.wasm.artifact_size_budget_exceeded");
        }
        if self.digests.is_empty()
            || self.digests.values().any(|digest| {
                digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            return Err("execution.wasm.artifact_digest_invalid");
        }
        if !is_sorted_unique(&self.imports)
            || !is_sorted_unique(&self.exports)
            || !is_sorted_unique(&self.capabilities)
        {
            return Err("execution.wasm.artifact_surface_not_canonical");
        }
        if !valid_launch_requirements(&self.launch_capability_requirements) {
            return Err("execution.wasm.artifact_capability_requirements_invalid");
        }
        Ok(())
    }
}

pub(crate) fn valid_launch_requirements(requirements: &[WasmLaunchRequirement]) -> bool {
    requirements.iter().all(|requirement| {
        !requirement.function.is_empty()
            && reml_mir::is_canonical_capability_id(&requirement.id)
            && reml_mir::CapabilityStage::parse(&requirement.stage)
                .is_some_and(|stage| stage.as_str() == requirement.stage)
    }) && requirements
        .windows(2)
        .all(|pair| (&pair[0].function, &pair[0].id) < (&pair[1].function, &pair[1].id))
}

fn is_sorted_unique(values: &[String]) -> bool {
    values.iter().collect::<BTreeSet<_>>().len() == values.len()
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::ExecutionHostProfile;

    fn manifest() -> WasmArtifactManifest {
        WasmArtifactManifest {
            schema: WASM_ARTIFACT_MANIFEST_SCHEMA.into(),
            compiler_version: "test".into(),
            target_contract: ExecutionTargetContract::wasm32_core(ExecutionHostProfile::None),
            artifact_kind: "core_module".into(),
            entry_model: "reactor".into(),
            toolchain: BTreeMap::from([("llvm".into(), "19.1.7".into())]),
            digests: BTreeMap::from([("module.wasm".into(), "a".repeat(64))]),
            imports: Vec::new(),
            exports: vec!["memory".into(), "reml_core_entry_v1".into()],
            capabilities: Vec::new(),
            launch_capability_requirements: Vec::new(),
            validation_passed: true,
            size_bytes: 128,
            limits: BTreeMap::from([("fuel".into(), 10_000_000)]),
        }
    }

    #[test]
    fn canonical_manifest_is_valid() {
        assert_eq!(manifest().validate(), Ok(()));
    }

    #[test]
    fn unordered_surface_and_bad_digest_are_rejected() {
        let mut value = manifest();
        value.exports.reverse();
        assert_eq!(
            value.validate(),
            Err("execution.wasm.artifact_surface_not_canonical")
        );
        value.exports.sort();
        value.digests.insert("module.wasm".into(), "bad".into());
        assert_eq!(
            value.validate(),
            Err("execution.wasm.artifact_digest_invalid")
        );
    }

    #[test]
    fn artifact_size_budget_is_fail_closed() {
        let mut value = manifest();
        value.size_bytes = CORE_MODULE_SIZE_BUDGET_BYTES + 1;
        assert_eq!(
            value.validate(),
            Err("execution.wasm.artifact_size_budget_exceeded")
        );
    }
}
