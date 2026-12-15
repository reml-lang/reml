//! Declared and effective effect row correspondence artifact for RCPS-6D.

use crate::canonical_json::canonical_json_sha256;
use crate::semantic_query::ContractTarget;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

pub const EFFECT_CONTRACT_SCHEMA: &str = "reml.effect-contract/1";
pub const MAX_EFFECT_ROW_ITEMS: usize = 4_096;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EffectContractArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub declared_effects: Vec<String>,
    pub effective_effects: Vec<String>,
    pub inferred_effects: Vec<String>,
    pub effect_contract_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectContractError {
    InvalidField(String),
    DigestMismatch,
}

impl fmt::Display for EffectContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "effect contract is invalid: {message}")
            }
            Self::DigestMismatch => write!(formatter, "effect contract digest mismatch"),
        }
    }
}

impl std::error::Error for EffectContractError {}

impl EffectContractArtifact {
    pub fn new(
        target: ContractTarget,
        typed_sha256: String,
        mir_sha256: String,
        mut declared_effects: Vec<String>,
        mut effective_effects: Vec<String>,
    ) -> Result<Self, EffectContractError> {
        declared_effects.sort();
        declared_effects.dedup();
        effective_effects.sort();
        effective_effects.dedup();
        let declared = declared_effects.iter().cloned().collect::<BTreeSet<_>>();
        let inferred_effects = effective_effects
            .iter()
            .filter(|effect| !declared.contains(*effect))
            .cloned()
            .collect();
        let mut artifact = Self {
            schema: EFFECT_CONTRACT_SCHEMA.into(),
            target,
            typed_sha256,
            mir_sha256,
            declared_effects,
            effective_effects,
            inferred_effects,
            effect_contract_sha256: String::new(),
        };
        artifact.reseal()?;
        artifact.validate()?;
        Ok(artifact)
    }

    pub fn compute_sha256(&self) -> Result<String, EffectContractError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.target,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.declared_effects,
            &self.effective_effects,
            &self.inferred_effects,
        ))
        .map_err(|error| EffectContractError::InvalidField(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), EffectContractError> {
        self.effect_contract_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), EffectContractError> {
        let declared = self
            .declared_effects
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        let effective = self
            .effective_effects
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        let expected_inferred = effective.difference(&declared).cloned().collect::<Vec<_>>();
        if self.schema != EFFECT_CONTRACT_SCHEMA
            || self.target.definition.package_id.is_empty()
            || self.target.definition.module_id.is_empty()
            || self.target.definition.def_id.is_empty()
            || !valid_sha256(&self.target.semantic_target_sha256)
            || !valid_sha256(&self.typed_sha256)
            || !valid_sha256(&self.mir_sha256)
            || !valid_sha256(&self.effect_contract_sha256)
            || !strictly_sorted_unique(&self.declared_effects)
            || !strictly_sorted_unique(&self.effective_effects)
            || !strictly_sorted_unique(&self.inferred_effects)
            || self.declared_effects.len() > MAX_EFFECT_ROW_ITEMS
            || self.effective_effects.len() > MAX_EFFECT_ROW_ITEMS
            || self.inferred_effects.len() > MAX_EFFECT_ROW_ITEMS
            || self
                .declared_effects
                .iter()
                .chain(&self.effective_effects)
                .any(|effect| !valid_effect(effect))
            || !declared.is_subset(&effective)
            || self.inferred_effects != expected_inferred
        {
            return Err(EffectContractError::InvalidField(
                "schema, target, effect row order, or inferred delta is invalid".into(),
            ));
        }
        if self.compute_sha256()? != self.effect_contract_sha256 {
            return Err(EffectContractError::DigestMismatch);
        }
        Ok(())
    }
}

fn strictly_sorted_unique(values: &[String]) -> bool {
    values.windows(2).all(|window| window[0] < window[1])
}

fn valid_effect(effect: &str) -> bool {
    let normalized = effect.replace("::", ".");
    !normalized.is_empty()
        && normalized.len() <= 256
        && !normalized.contains(':')
        && normalized.split('.').all(|segment| {
            !segment.is_empty()
                && segment.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
                })
        })
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_query::SemanticDefinitionIdentity;

    fn target() -> ContractTarget {
        ContractTarget {
            definition: SemanticDefinitionIdentity {
                package_id: "pkg".into(),
                module_id: "Demo".into(),
                def_id: "Demo::run".into(),
            },
            semantic_target_sha256: "1".repeat(64),
        }
    }

    #[test]
    fn canonicalizes_the_difference_between_declared_and_inferred_effects() {
        let artifact = EffectContractArtifact::new(
            target(),
            "2".repeat(64),
            "3".repeat(64),
            vec!["io".into()],
            vec!["panic".into(), "io".into()],
        )
        .unwrap();
        assert_eq!(artifact.declared_effects, vec!["io"]);
        assert_eq!(artifact.inferred_effects, vec!["panic"]);
    }

    #[test]
    fn rejects_a_forged_inferred_difference_after_resealing() {
        let mut artifact = EffectContractArtifact::new(
            target(),
            "2".repeat(64),
            "3".repeat(64),
            Vec::new(),
            vec!["panic".into()],
        )
        .unwrap();
        artifact.inferred_effects.clear();
        artifact.reseal().unwrap();
        assert!(artifact.validate().is_err());
    }

    #[test]
    fn accepts_custom_operation_identity() {
        EffectContractArtifact::new(
            target(),
            "2".repeat(64),
            "3".repeat(64),
            Vec::new(),
            vec!["console::write_line".into()],
        )
        .unwrap();
    }
}
