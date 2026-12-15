//! Handler operation completeness and signature correspondence artifact for RCPS-6D-C2.

use crate::canonical_json::canonical_json_sha256;
use crate::semantic_query::ContractTarget;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const HANDLER_COMPLETENESS_SCHEMA: &str = "reml.handler-completeness/1";
pub const MAX_HANDLERS: usize = 4_096;
pub const MAX_HANDLER_OPERATIONS: usize = 4_096;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedHandlerOperation {
    pub name: String,
    pub signature: String,
    pub parameter_types: Vec<String>,
    pub return_type: String,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HandlerOperationBinding {
    pub name: String,
    /// Payload parameter types, excluding the final continuation binder.
    pub handler_parameter_types: Vec<String>,
    /// Types of all resume values in the operation body. Abort handlers may have none.
    pub resume_value_types: Vec<String>,
    pub has_resume_binder: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HandlerCompletenessEntry {
    pub ordinal: u32,
    pub effect_name: String,
    pub expected_operations: Vec<ExpectedHandlerOperation>,
    pub bindings: Vec<HandlerOperationBinding>,
    pub has_return_clause: bool,
    pub complete: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HandlerCompletenessArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub effect_contract_sha256: String,
    pub handlers: Vec<HandlerCompletenessEntry>,
    pub handler_completeness_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HandlerCompletenessError {
    InvalidField(String),
    DigestMismatch,
}

impl fmt::Display for HandlerCompletenessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "handler completeness is invalid: {message}")
            }
            Self::DigestMismatch => write!(formatter, "handler completeness digest mismatch"),
        }
    }
}

impl std::error::Error for HandlerCompletenessError {}

impl HandlerCompletenessArtifact {
    pub fn compute_sha256(&self) -> Result<String, HandlerCompletenessError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.target,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.effect_contract_sha256,
            &self.handlers,
        ))
        .map_err(|error| HandlerCompletenessError::InvalidField(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), HandlerCompletenessError> {
        self.handler_completeness_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), HandlerCompletenessError> {
        if self.schema != HANDLER_COMPLETENESS_SCHEMA
            || self.target.definition.package_id.is_empty()
            || self.target.definition.module_id.is_empty()
            || self.target.definition.def_id.is_empty()
            || !valid_sha256(&self.target.semantic_target_sha256)
            || !valid_sha256(&self.typed_sha256)
            || !valid_sha256(&self.mir_sha256)
            || !valid_sha256(&self.effect_contract_sha256)
            || !valid_sha256(&self.handler_completeness_sha256)
            || self.handlers.len() > MAX_HANDLERS
            || !self
                .handlers
                .windows(2)
                .all(|window| window[0].ordinal < window[1].ordinal)
            || self.handlers.iter().any(|handler| !valid_handler(handler))
        {
            return Err(HandlerCompletenessError::InvalidField(
                "schema, target, handler order, operation signature, or completeness is invalid"
                    .into(),
            ));
        }
        if self.compute_sha256()? != self.handler_completeness_sha256 {
            return Err(HandlerCompletenessError::DigestMismatch);
        }
        Ok(())
    }
}

fn valid_handler(handler: &HandlerCompletenessEntry) -> bool {
    if handler.effect_name.is_empty()
        || handler.effect_name.len() > 256
        || handler.expected_operations.len() > MAX_HANDLER_OPERATIONS
        || handler.bindings.len() > MAX_HANDLER_OPERATIONS
        || !handler
            .expected_operations
            .windows(2)
            .all(|window| window[0].name < window[1].name)
        || !handler
            .bindings
            .windows(2)
            .all(|window| window[0].name < window[1].name)
    {
        return false;
    }
    let mut complete = handler.expected_operations.len() == handler.bindings.len();
    for expected in &handler.expected_operations {
        let Some(binding) = handler
            .bindings
            .iter()
            .find(|binding| binding.name == expected.name)
        else {
            complete = false;
            continue;
        };
        let expected_payload = if expected.parameter_types == ["Unit"] {
            &[][..]
        } else {
            expected.parameter_types.as_slice()
        };
        complete &= !expected.name.is_empty()
            && !expected.signature.is_empty()
            && !expected.return_type.is_empty()
            && expected
                .parameter_types
                .iter()
                .chain(std::iter::once(&expected.return_type))
                .all(|ty| valid_type_label(ty))
            && binding.has_resume_binder
            && binding.handler_parameter_types == expected_payload
            && binding
                .resume_value_types
                .iter()
                .all(|ty| ty == &expected.return_type);
    }
    complete && handler.complete
}

fn valid_type_label(value: &str) -> bool {
    !value.is_empty() && value.len() <= 1_024 && !value.chars().any(char::is_control)
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_query::SemanticDefinitionIdentity;

    fn artifact() -> HandlerCompletenessArtifact {
        let mut artifact = HandlerCompletenessArtifact {
            schema: HANDLER_COMPLETENESS_SCHEMA.into(),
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
            handlers: vec![HandlerCompletenessEntry {
                ordinal: 0,
                effect_name: "Console".into(),
                expected_operations: vec![ExpectedHandlerOperation {
                    name: "log".into(),
                    signature: "Str -> Unit".into(),
                    parameter_types: vec!["Str".into()],
                    return_type: "Unit".into(),
                }],
                bindings: vec![HandlerOperationBinding {
                    name: "log".into(),
                    handler_parameter_types: vec!["Str".into()],
                    resume_value_types: vec!["Unit".into()],
                    has_resume_binder: true,
                }],
                has_return_clause: true,
                complete: true,
            }],
            handler_completeness_sha256: String::new(),
        };
        artifact.reseal().unwrap();
        artifact
    }

    #[test]
    fn declarations_handlers_and_resume_types_agree() {
        artifact().validate().unwrap();
    }

    #[test]
    fn rejects_missing_operations_after_resealing() {
        let mut artifact = artifact();
        artifact.handlers[0].bindings.clear();
        artifact.reseal().unwrap();
        assert!(artifact.validate().is_err());
    }

    #[test]
    fn rejects_replaced_resume_type_after_resealing() {
        let mut artifact = artifact();
        artifact.handlers[0].bindings[0].resume_value_types = vec!["Int".into()];
        artifact.reseal().unwrap();
        assert!(artifact.validate().is_err());
    }
}
