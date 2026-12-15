//! Typed failure and panic outcome classification artifact for RCPS-6D.

use crate::canonical_json::canonical_json_sha256;
use crate::semantic_query::ContractTarget;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const EFFECT_OUTCOME_SCHEMA: &str = "reml.effect-outcome/1";
pub const MAX_EFFECT_OUTCOME_SITES: usize = 65_536;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectOutcomeKind {
    TypedFailure,
    Panic,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectOutcomeSource {
    Propagate,
    ResultErr,
    DirectPanic,
    TransitivePanic,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EffectOutcomeSite {
    pub kind: EffectOutcomeKind,
    pub source: EffectOutcomeSource,
    pub ordinal: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EffectOutcomeArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub effect_contract_sha256: String,
    pub sites: Vec<EffectOutcomeSite>,
    pub panic_effect: bool,
    pub no_panic_contract: bool,
    pub panic_free: bool,
    pub effect_outcome_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectOutcomeError {
    InvalidField(String),
    DigestMismatch,
}

impl fmt::Display for EffectOutcomeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "effect outcome is invalid: {message}")
            }
            Self::DigestMismatch => write!(formatter, "effect outcome digest mismatch"),
        }
    }
}

impl std::error::Error for EffectOutcomeError {}

impl EffectOutcomeArtifact {
    pub fn compute_sha256(&self) -> Result<String, EffectOutcomeError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.target,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.effect_contract_sha256,
            &self.sites,
            self.panic_effect,
            self.no_panic_contract,
            self.panic_free,
        ))
        .map_err(|error| EffectOutcomeError::InvalidField(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), EffectOutcomeError> {
        self.effect_outcome_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), EffectOutcomeError> {
        let has_panic_site = self
            .sites
            .iter()
            .any(|site| site.kind == EffectOutcomeKind::Panic);
        if self.schema != EFFECT_OUTCOME_SCHEMA
            || self.target.definition.package_id.is_empty()
            || self.target.definition.module_id.is_empty()
            || self.target.definition.def_id.is_empty()
            || !valid_sha256(&self.target.semantic_target_sha256)
            || !valid_sha256(&self.typed_sha256)
            || !valid_sha256(&self.mir_sha256)
            || !valid_sha256(&self.effect_contract_sha256)
            || !valid_sha256(&self.effect_outcome_sha256)
            || self.sites.len() > MAX_EFFECT_OUTCOME_SITES
            || !self.sites.windows(2).all(|window| window[0] < window[1])
            || self.sites.iter().any(|site| {
                !matches!(
                    (site.kind, site.source),
                    (
                        EffectOutcomeKind::TypedFailure,
                        EffectOutcomeSource::Propagate
                    ) | (
                        EffectOutcomeKind::TypedFailure,
                        EffectOutcomeSource::ResultErr
                    ) | (EffectOutcomeKind::Panic, EffectOutcomeSource::DirectPanic)
                        | (
                            EffectOutcomeKind::Panic,
                            EffectOutcomeSource::TransitivePanic
                        )
                )
            })
            || self.panic_effect != has_panic_site
            || self.panic_free != (self.no_panic_contract && !self.panic_effect)
        {
            return Err(EffectOutcomeError::InvalidField(
                "schema, site order, panic classification, or authority is invalid".into(),
            ));
        }
        if self.compute_sha256()? != self.effect_outcome_sha256 {
            return Err(EffectOutcomeError::DigestMismatch);
        }
        Ok(())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_query::SemanticDefinitionIdentity;

    fn artifact() -> EffectOutcomeArtifact {
        let mut artifact = EffectOutcomeArtifact {
            schema: EFFECT_OUTCOME_SCHEMA.into(),
            target: ContractTarget {
                definition: SemanticDefinitionIdentity {
                    package_id: "pkg".into(),
                    module_id: "Demo".into(),
                    def_id: "Demo::run".into(),
                },
                semantic_target_sha256: "1".repeat(64),
            },
            typed_sha256: "2".repeat(64),
            mir_sha256: "3".repeat(64),
            effect_contract_sha256: "4".repeat(64),
            sites: vec![EffectOutcomeSite {
                kind: EffectOutcomeKind::Panic,
                source: EffectOutcomeSource::DirectPanic,
                ordinal: 7,
            }],
            panic_effect: true,
            no_panic_contract: false,
            panic_free: false,
            effect_outcome_sha256: String::new(),
        };
        artifact.reseal().unwrap();
        artifact
    }

    #[test]
    fn panic_effect_matches_its_site() {
        artifact().validate().unwrap();
    }

    #[test]
    fn rejects_resealed_panic_reclassified_as_typed_failure() {
        let mut artifact = artifact();
        artifact.sites[0].kind = EffectOutcomeKind::TypedFailure;
        artifact.reseal().unwrap();
        assert!(artifact.validate().is_err());
    }
}
