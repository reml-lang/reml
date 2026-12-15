//! Link-time contract closure for the runtime, standard library, and FFI in RCPS-9E.

use reml_analysis_model::canonical_json::canonical_json_sha256;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub mod linux_gui;
pub mod windows_gui;

pub const RUNTIME_LINK_CONTRACT_SCHEMA: &str = "reml.runtime-link-contract/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkBindingKind {
    RuntimePrimitive,
    StdlibRoute,
    FfiImport,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkBindingAssurance {
    ContractValidated,
    TrustedBoundary,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RequiredLinkBinding {
    pub symbol: String,
    pub kind: LinkBindingKind,
    pub contract_sha256: String,
    pub assurance: LinkBindingAssurance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted_assumption_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedLinkBinding {
    pub symbol: String,
    pub contract_sha256: String,
    pub implementation_sha256: String,
    pub object_name: String,
    pub object_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LinkTrustedAssumption {
    pub id: String,
    pub owner: String,
    pub rationale: String,
    pub impact: String,
    pub revisit_condition: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeLinkContractArtifact {
    pub schema: String,
    pub target_triple: String,
    pub data_layout_sha256: String,
    pub linked_artifact_sha256: String,
    pub required_bindings: Vec<RequiredLinkBinding>,
    pub resolved_bindings: Vec<ResolvedLinkBinding>,
    pub trusted_assumptions: Vec<LinkTrustedAssumption>,
    pub unverified_bindings: Vec<String>,
    pub closure_sha256: String,
    pub link_time_validated: bool,
    pub artifact_sha256: String,
}

#[derive(Debug, Eq, PartialEq)]
pub enum RuntimeLinkContractError {
    Invalid(String),
    DigestMismatch(String),
    Incomplete(Vec<String>),
    FalsePromotion(String),
    Canonicalization(String),
}

impl fmt::Display for RuntimeLinkContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(value) => write!(formatter, "runtime link contract is invalid: {value}"),
            Self::DigestMismatch(value) => {
                write!(formatter, "runtime link contract digest mismatch: {value}")
            }
            Self::Incomplete(values) => {
                write!(
                    formatter,
                    "runtime link contract is incomplete: {}",
                    values.join(", ")
                )
            }
            Self::FalsePromotion(value) => {
                write!(
                    formatter,
                    "runtime link contract cannot be promoted: {value}"
                )
            }
            Self::Canonicalization(value) => {
                write!(
                    formatter,
                    "runtime link contract canonicalization failed: {value}"
                )
            }
        }
    }
}

impl std::error::Error for RuntimeLinkContractError {}

impl RuntimeLinkContractArtifact {
    pub fn seal(
        target_triple: String,
        data_layout_sha256: String,
        linked_artifact_sha256: String,
        mut required_bindings: Vec<RequiredLinkBinding>,
        mut resolved_bindings: Vec<ResolvedLinkBinding>,
        mut trusted_assumptions: Vec<LinkTrustedAssumption>,
    ) -> Result<Self, RuntimeLinkContractError> {
        required_bindings.sort();
        resolved_bindings.sort();
        trusted_assumptions.sort();
        let unverified_bindings =
            compute_unverified(&required_bindings, &resolved_bindings, &trusted_assumptions);
        let closure_sha256 = digest(&(
            "reml.runtime-link-contract-closure/1",
            &target_triple,
            &data_layout_sha256,
            &required_bindings,
            &resolved_bindings,
            &trusted_assumptions,
        ))?;
        let mut artifact = Self {
            schema: RUNTIME_LINK_CONTRACT_SCHEMA.into(),
            target_triple,
            data_layout_sha256,
            linked_artifact_sha256,
            required_bindings,
            resolved_bindings,
            trusted_assumptions,
            link_time_validated: unverified_bindings.is_empty(),
            unverified_bindings,
            closure_sha256,
            artifact_sha256: String::new(),
        };
        artifact.artifact_sha256 = artifact.compute_artifact_sha256()?;
        artifact.validate()?;
        Ok(artifact)
    }

    pub fn compute_artifact_sha256(&self) -> Result<String, RuntimeLinkContractError> {
        digest(&(
            &self.schema,
            &self.target_triple,
            &self.data_layout_sha256,
            &self.linked_artifact_sha256,
            &self.required_bindings,
            &self.resolved_bindings,
            &self.trusted_assumptions,
            &self.unverified_bindings,
            &self.closure_sha256,
            self.link_time_validated,
        ))
    }

    pub fn reseal_artifact(&mut self) -> Result<(), RuntimeLinkContractError> {
        self.artifact_sha256 = self.compute_artifact_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), RuntimeLinkContractError> {
        if self.schema != RUNTIME_LINK_CONTRACT_SCHEMA
            || self.target_triple.is_empty()
            || [
                &self.data_layout_sha256,
                &self.linked_artifact_sha256,
                &self.closure_sha256,
                &self.artifact_sha256,
            ]
            .into_iter()
            .any(|value| !valid_digest(value))
            || !strictly_sorted_unique(&self.required_bindings)
            || !strictly_sorted_unique(&self.resolved_bindings)
            || !strictly_sorted_unique(&self.trusted_assumptions)
            || !is_sorted_unique_strings(&self.unverified_bindings)
        {
            return Err(RuntimeLinkContractError::Invalid(
                "schema, target, digest, or canonical order".into(),
            ));
        }
        validate_entries(
            &self.required_bindings,
            &self.resolved_bindings,
            &self.trusted_assumptions,
        )?;
        let expected_unverified = compute_unverified(
            &self.required_bindings,
            &self.resolved_bindings,
            &self.trusted_assumptions,
        );
        if self.unverified_bindings != expected_unverified {
            return Err(RuntimeLinkContractError::Incomplete(expected_unverified));
        }
        let expected_closure = digest(&(
            "reml.runtime-link-contract-closure/1",
            &self.target_triple,
            &self.data_layout_sha256,
            &self.required_bindings,
            &self.resolved_bindings,
            &self.trusted_assumptions,
        ))?;
        if expected_closure != self.closure_sha256 {
            return Err(RuntimeLinkContractError::DigestMismatch("closure".into()));
        }
        if self.link_time_validated != self.unverified_bindings.is_empty() {
            return Err(RuntimeLinkContractError::FalsePromotion(
                "validated status does not match closure".into(),
            ));
        }
        if self.compute_artifact_sha256()? != self.artifact_sha256 {
            return Err(RuntimeLinkContractError::DigestMismatch("artifact".into()));
        }
        Ok(())
    }
}

fn validate_entries(
    required: &[RequiredLinkBinding],
    resolved: &[ResolvedLinkBinding],
    assumptions: &[LinkTrustedAssumption],
) -> Result<(), RuntimeLinkContractError> {
    let assumption_ids = assumptions
        .iter()
        .map(|entry| entry.id.as_str())
        .collect::<BTreeSet<_>>();
    if assumptions.iter().any(|entry| {
        entry.id.is_empty()
            || entry.owner.is_empty()
            || entry.rationale.is_empty()
            || entry.impact.is_empty()
            || entry.revisit_condition.is_empty()
    }) {
        return Err(RuntimeLinkContractError::Invalid(
            "trusted assumption".into(),
        ));
    }
    for binding in required {
        if binding.symbol.is_empty() || !valid_digest(&binding.contract_sha256) {
            return Err(RuntimeLinkContractError::Invalid("required binding".into()));
        }
        match binding.assurance {
            LinkBindingAssurance::ContractValidated => {
                if binding.kind == LinkBindingKind::FfiImport
                    || binding.trusted_assumption_id.is_some()
                {
                    return Err(RuntimeLinkContractError::FalsePromotion(format!(
                        "FFI or assumed binding marked contract-validated: {}",
                        binding.symbol
                    )));
                }
            }
            LinkBindingAssurance::TrustedBoundary => {
                if binding
                    .trusted_assumption_id
                    .as_deref()
                    .is_none_or(|id| id.is_empty() || !assumption_ids.contains(id))
                {
                    return Err(RuntimeLinkContractError::Invalid(format!(
                        "trusted binding assumption: {}",
                        binding.symbol
                    )));
                }
            }
            LinkBindingAssurance::Unsupported => {
                if binding.trusted_assumption_id.is_some() {
                    return Err(RuntimeLinkContractError::Invalid(format!(
                        "unsupported binding assumption: {}",
                        binding.symbol
                    )));
                }
            }
        }
    }
    if resolved.iter().any(|binding| {
        binding.symbol.is_empty()
            || binding.object_name.is_empty()
            || !valid_digest(&binding.contract_sha256)
            || !valid_digest(&binding.implementation_sha256)
            || !valid_digest(&binding.object_sha256)
    }) {
        return Err(RuntimeLinkContractError::Invalid("resolved binding".into()));
    }
    Ok(())
}

fn compute_unverified(
    required: &[RequiredLinkBinding],
    resolved: &[ResolvedLinkBinding],
    assumptions: &[LinkTrustedAssumption],
) -> Vec<String> {
    let resolved_by_symbol = resolved
        .iter()
        .map(|entry| (entry.symbol.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let assumption_ids = assumptions
        .iter()
        .map(|entry| entry.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut unverified = Vec::new();
    for binding in required {
        let resolution = resolved_by_symbol.get(binding.symbol.as_str());
        let resolved_matches =
            resolution.is_some_and(|entry| entry.contract_sha256 == binding.contract_sha256);
        let assurance_closes = match binding.assurance {
            LinkBindingAssurance::ContractValidated => binding.kind != LinkBindingKind::FfiImport,
            LinkBindingAssurance::TrustedBoundary => binding
                .trusted_assumption_id
                .as_deref()
                .is_some_and(|id| assumption_ids.contains(id)),
            LinkBindingAssurance::Unsupported => false,
        };
        if !resolved_matches || !assurance_closes {
            unverified.push(binding.symbol.clone());
        }
    }
    unverified.sort();
    unverified.dedup();
    unverified
}

fn digest(value: &impl Serialize) -> Result<String, RuntimeLinkContractError> {
    canonical_json_sha256(value)
        .map_err(|error| RuntimeLinkContractError::Canonicalization(error.to_string()))
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn strictly_sorted_unique<T: Ord>(values: &[T]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}

fn is_sorted_unique_strings(values: &[String]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(symbol: &str, contract: char) -> ResolvedLinkBinding {
        ResolvedLinkBinding {
            symbol: symbol.into(),
            contract_sha256: contract.to_string().repeat(64),
            implementation_sha256: "d".repeat(64),
            object_name: "libreml_runtime.a".into(),
            object_sha256: "e".repeat(64),
        }
    }

    #[test]
    fn runtime_stdlib_and_trusted_ffi_close_exactly() {
        let artifact = RuntimeLinkContractArtifact::seal(
            "x86_64-unknown-linux-gnu".into(),
            "a".repeat(64),
            "b".repeat(64),
            vec![
                RequiredLinkBinding {
                    symbol: "reml_checked_div_i64".into(),
                    kind: LinkBindingKind::RuntimePrimitive,
                    contract_sha256: "1".repeat(64),
                    assurance: LinkBindingAssurance::ContractValidated,
                    trusted_assumption_id: None,
                },
                RequiredLinkBinding {
                    symbol: "foreign_clock".into(),
                    kind: LinkBindingKind::FfiImport,
                    contract_sha256: "2".repeat(64),
                    assurance: LinkBindingAssurance::TrustedBoundary,
                    trusted_assumption_id: Some("ffi-clock".into()),
                },
            ],
            vec![
                resolved("reml_checked_div_i64", '1'),
                resolved("foreign_clock", '2'),
            ],
            vec![LinkTrustedAssumption {
                id: "ffi-clock".into(),
                owner: "platform".into(),
                rationale: "foreign implementation".into(),
                impact: "clock result".into(),
                revisit_condition: "verified provider available".into(),
            }],
        )
        .unwrap();
        assert!(artifact.link_time_validated);
        assert!(artifact.unverified_bindings.is_empty());
    }

    #[test]
    fn missing_or_contract_mismatched_symbol_remains_unverified() {
        let artifact = RuntimeLinkContractArtifact::seal(
            "wasm32-unknown-unknown".into(),
            "a".repeat(64),
            "b".repeat(64),
            vec![RequiredLinkBinding {
                symbol: "reml_runtime_missing".into(),
                kind: LinkBindingKind::RuntimePrimitive,
                contract_sha256: "1".repeat(64),
                assurance: LinkBindingAssurance::ContractValidated,
                trusted_assumption_id: None,
            }],
            vec![resolved("reml_runtime_missing", '2')],
            Vec::new(),
        )
        .unwrap();
        assert!(!artifact.link_time_validated);
        assert_eq!(artifact.unverified_bindings, vec!["reml_runtime_missing"]);
    }

    #[test]
    fn ffi_cannot_claim_foreign_body_contract_validation() {
        assert!(matches!(
            RuntimeLinkContractArtifact::seal(
                "x86_64-unknown-linux-gnu".into(),
                "a".repeat(64),
                "b".repeat(64),
                vec![RequiredLinkBinding {
                    symbol: "foreign".into(),
                    kind: LinkBindingKind::FfiImport,
                    contract_sha256: "1".repeat(64),
                    assurance: LinkBindingAssurance::ContractValidated,
                    trusted_assumption_id: None,
                }],
                vec![resolved("foreign", '1')],
                Vec::new(),
            ),
            Err(RuntimeLinkContractError::FalsePromotion(_))
        ));
    }

    #[test]
    fn stale_implementation_is_detected_after_outer_reseal() {
        let mut artifact = RuntimeLinkContractArtifact::seal(
            "x86_64-unknown-linux-gnu".into(),
            "a".repeat(64),
            "b".repeat(64),
            vec![RequiredLinkBinding {
                symbol: "runtime".into(),
                kind: LinkBindingKind::RuntimePrimitive,
                contract_sha256: "1".repeat(64),
                assurance: LinkBindingAssurance::ContractValidated,
                trusted_assumption_id: None,
            }],
            vec![resolved("runtime", '1')],
            Vec::new(),
        )
        .unwrap();
        artifact.resolved_bindings[0].implementation_sha256 = "f".repeat(64);
        artifact.reseal_artifact().unwrap();
        assert!(matches!(
            artifact.validate(),
            Err(RuntimeLinkContractError::DigestMismatch(_))
        ));
    }
}
