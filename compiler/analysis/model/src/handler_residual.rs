//! Handler target capture and clause residual row artifact for RCPS-6D-C3.

use crate::canonical_json::canonical_json_sha256;
use crate::semantic_query::ContractTarget;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

pub const HANDLER_RESIDUAL_SCHEMA: &str = "reml.handler-residual/1";
pub const MAX_HANDLER_RESIDUAL_ENTRIES: usize = 4_096;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HandlerResidualEntry {
    pub ordinal: u32,
    pub effect_name: String,
    pub target_effects: Vec<String>,
    pub captured_effects: Vec<String>,
    pub clause_effects: Vec<String>,
    pub residual_effects: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HandlerResidualArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub effect_contract_sha256: String,
    pub handler_completeness_sha256: String,
    pub handlers: Vec<HandlerResidualEntry>,
    pub function_residual_effects: Vec<String>,
    pub handler_residual_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HandlerResidualError {
    InvalidField(String),
    DigestMismatch,
}

impl fmt::Display for HandlerResidualError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "handler residual is invalid: {message}")
            }
            Self::DigestMismatch => write!(formatter, "handler residual digest mismatch"),
        }
    }
}

impl std::error::Error for HandlerResidualError {}

impl HandlerResidualArtifact {
    pub fn compute_sha256(&self) -> Result<String, HandlerResidualError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.target,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.effect_contract_sha256,
            &self.handler_completeness_sha256,
            &self.handlers,
            &self.function_residual_effects,
        ))
        .map_err(|error| HandlerResidualError::InvalidField(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), HandlerResidualError> {
        self.handler_residual_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), HandlerResidualError> {
        if self.schema != HANDLER_RESIDUAL_SCHEMA
            || self.target.definition.package_id.is_empty()
            || !valid_sha256(&self.target.semantic_target_sha256)
            || !valid_sha256(&self.typed_sha256)
            || !valid_sha256(&self.mir_sha256)
            || !valid_sha256(&self.effect_contract_sha256)
            || !valid_sha256(&self.handler_completeness_sha256)
            || !valid_sha256(&self.handler_residual_sha256)
            || self.handlers.len() > MAX_HANDLER_RESIDUAL_ENTRIES
            || !self
                .handlers
                .windows(2)
                .all(|pair| pair[0].ordinal < pair[1].ordinal)
            || !sorted_unique(&self.function_residual_effects)
            || self.handlers.iter().any(|entry| !valid_entry(entry))
        {
            return Err(HandlerResidualError::InvalidField(
                "schema, authority, order, capture, or residual equation is invalid".into(),
            ));
        }
        if self.compute_sha256()? != self.handler_residual_sha256 {
            return Err(HandlerResidualError::DigestMismatch);
        }
        Ok(())
    }
}

fn valid_entry(entry: &HandlerResidualEntry) -> bool {
    if entry.effect_name.is_empty()
        || !sorted_unique(&entry.target_effects)
        || !sorted_unique(&entry.captured_effects)
        || !sorted_unique(&entry.clause_effects)
        || !sorted_unique(&entry.residual_effects)
    {
        return false;
    }
    let target = entry
        .target_effects
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let captured = entry
        .captured_effects
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let clause = entry
        .clause_effects
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let expected = target
        .difference(&captured)
        .cloned()
        .chain(clause)
        .collect::<BTreeSet<_>>();
    captured.is_subset(&target)
        && entry.captured_effects.iter().all(|operation| {
            operation
                .split_once("::")
                .is_some_and(|(effect, _)| effect == entry.effect_name)
        })
        && entry.residual_effects == expected.into_iter().collect::<Vec<_>>()
}

fn sorted_unique(values: &[String]) -> bool {
    values
        .iter()
        .all(|value| !value.is_empty() && value.len() <= 512)
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_query::SemanticDefinitionIdentity;

    fn artifact() -> HandlerResidualArtifact {
        let mut artifact = HandlerResidualArtifact {
            schema: HANDLER_RESIDUAL_SCHEMA.into(),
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
            handler_completeness_sha256: "5".repeat(64),
            handlers: vec![HandlerResidualEntry {
                ordinal: 0,
                effect_name: "console".into(),
                target_effects: vec!["console::log".into(), "io::write".into()],
                captured_effects: vec!["console::log".into()],
                clause_effects: vec!["audit::record".into()],
                residual_effects: vec!["audit::record".into(), "io::write".into()],
            }],
            function_residual_effects: vec!["audit::record".into(), "io::write".into()],
            handler_residual_sha256: String::new(),
        };
        artifact.reseal().unwrap();
        artifact
    }

    #[test]
    fn validates_target_difference_and_clause_union() {
        artifact().validate().unwrap();
    }

    #[test]
    fn rejects_hidden_clause_reperform_after_resealing() {
        let mut artifact = artifact();
        artifact.handlers[0].residual_effects.clear();
        artifact.reseal().unwrap();
        assert!(artifact.validate().is_err());
    }
}
