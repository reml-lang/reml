//! Shared wire contract for `reml.semantic-query/1`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;

use crate::canonical_json::{
    canonical_json_sha256, CanonicalJsonError, CANONICAL_JSON_NORMALIZATION, CANONICAL_JSON_SCHEMA,
};

/// 複数の検査成果物で共用する、定義と意味の同一性。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContractTarget {
    pub definition: SemanticDefinitionIdentity,
    pub semantic_target_sha256: String,
}

/// Schema identifier for Semantic Query artifacts.
pub const SEMANTIC_QUERY_SCHEMA: &str = "reml.semantic-query/1";
pub const SEMANTIC_DEPENDENCY_CLOSURE_SCHEMA: &str = "reml.semantic-dependency-closure/1";
pub const SOURCE_BYTES_SCHEMA: &str = "reml.source-bytes/1";
pub const SOURCE_BYTES_NORMALIZATION: &str = "raw-utf8-v1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticDigest {
    pub schema: String,
    pub algorithm: String,
    pub domain: String,
    pub normalization: String,
    pub sha256: String,
}

impl SemanticDigest {
    pub fn seal(domain: &str, value: &impl Serialize) -> Result<Self, CanonicalJsonError> {
        Ok(Self {
            schema: CANONICAL_JSON_SCHEMA.into(),
            algorithm: "sha256".into(),
            domain: domain.into(),
            normalization: CANONICAL_JSON_NORMALIZATION.into(),
            sha256: canonical_json_sha256(value)?,
        })
    }

    pub fn seal_source(source: &str) -> Self {
        use sha2::{Digest, Sha256};
        Self {
            schema: SOURCE_BYTES_SCHEMA.into(),
            algorithm: "sha256".into(),
            domain: "source".into(),
            normalization: SOURCE_BYTES_NORMALIZATION.into(),
            sha256: format!("{:x}", Sha256::digest(source.as_bytes())),
        }
    }

    fn validate_header(&self, domain: &str) -> Result<(), SemanticQueryContractError> {
        if self.schema != CANONICAL_JSON_SCHEMA
            || self.algorithm != "sha256"
            || self.normalization != CANONICAL_JSON_NORMALIZATION
            || self.domain != domain
            || !valid_sha256(&self.sha256)
        {
            return Err(SemanticQueryContractError::DigestHeaderInvalid(
                domain.into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticDependencyNode {
    pub id: String,
    pub kind: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticDependencyEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticDependencyClosure {
    pub schema: String,
    pub status: String,
    pub root: String,
    pub nodes: Vec<SemanticDependencyNode>,
    pub edges: Vec<SemanticDependencyEdge>,
}

impl SemanticDependencyClosure {
    pub fn canonicalize(&mut self) {
        self.nodes
            .sort_by(|left, right| (&left.id, &left.kind).cmp(&(&right.id, &right.kind)));
        self.nodes.dedup();
        self.edges.sort_by(|left, right| {
            (&left.from, &left.to, &left.kind).cmp(&(&right.from, &right.to, &right.kind))
        });
        self.edges.dedup();
    }

    fn validate(&self) -> Result<(), SemanticQueryContractError> {
        if self.schema != SEMANTIC_DEPENDENCY_CLOSURE_SCHEMA || self.status != "complete" {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency closure schema/status is not accepted".into(),
            ));
        }
        if self.root.is_empty() {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency closure root is empty".into(),
            ));
        }
        let mut canonical = self.clone();
        canonical.canonicalize();
        if canonical != *self {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency closure is not sorted and deduplicated".into(),
            ));
        }
        if self
            .nodes
            .iter()
            .any(|node| node.id.is_empty() || node.kind.is_empty() || !valid_sha256(&node.sha256))
        {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency node is incomplete".into(),
            ));
        }
        let node_ids = self
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<BTreeSet<_>>();
        if node_ids.len() != self.nodes.len() {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency node identity is duplicated".into(),
            ));
        }
        if self
            .edges
            .iter()
            .any(|edge| edge.from.is_empty() || edge.to.is_empty() || edge.kind.is_empty())
        {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency edge is incomplete".into(),
            ));
        }
        if self.edges.iter().any(|edge| {
            (edge.from != self.root && !node_ids.contains(edge.from.as_str()))
                || (edge.to != self.root && !node_ids.contains(edge.to.as_str()))
        }) {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency edge endpoint is absent".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticQueryDigests {
    pub source: SemanticDigest,
    pub contract_target: SemanticDigest,
    pub typed: SemanticDigest,
    pub mir: SemanticDigest,
    pub dependency_closure: SemanticDigest,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SemanticQueryContractError {
    SchemaMismatch(String),
    DigestHeaderInvalid(String),
    DigestMismatch(String),
    StaleDependency(String),
    Canonicalization(String),
    InvalidField(String),
}

impl fmt::Display for SemanticQueryContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaMismatch(value) => {
                write!(formatter, "semantic query schema mismatch: {value}")
            }
            Self::DigestHeaderInvalid(domain) => write!(
                formatter,
                "semantic query digest header is invalid for domain: {domain}"
            ),
            Self::DigestMismatch(domain) => {
                write!(
                    formatter,
                    "semantic query digest mismatch for domain: {domain}"
                )
            }
            Self::StaleDependency(message) => {
                write!(
                    formatter,
                    "semantic query dependency closure is stale: {message}"
                )
            }
            Self::Canonicalization(message) => {
                write!(
                    formatter,
                    "semantic query canonicalization failed: {message}"
                )
            }
            Self::InvalidField(message) => {
                write!(formatter, "semantic query field is invalid: {message}")
            }
        }
    }
}

impl std::error::Error for SemanticQueryContractError {}

/// Function definition identity established by the frontend.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticDefinitionIdentity {
    pub package_id: String,
    pub module_id: String,
    pub def_id: String,
}

/// Source location and content identity.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticSourceIdentity {
    pub sha256: String,
    pub span_start: u32,
    pub span_end: u32,
}

/// Language and compiler profile used to produce the query.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticProducerProfile {
    pub language_profile: String,
    pub edition: String,
    pub compiler: String,
    pub compiler_version: String,
    pub mir_schema_version: String,
}

/// Canonicalized function signature.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticFunctionSignature {
    pub parameters: Vec<SemanticParameter>,
    pub return_type: String,
    pub is_async: bool,
    pub is_unsafe: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_effects: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticParameter {
    pub name: String,
    pub ty: String,
}

/// Read-only semantic snapshot of one function.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticQueryArtifact {
    pub schema: String,
    pub producer: SemanticProducerProfile,
    pub definition: SemanticDefinitionIdentity,
    pub name: String,
    pub visibility: String,
    pub source: SemanticSourceIdentity,
    pub signature: SemanticFunctionSignature,
    pub effects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_details: Option<crate::effect_row::FunctionEffectDetails>,
    pub capabilities: Vec<String>,
    pub allocation_summary: String,
    pub trait_witnesses: Vec<String>,
    pub resolved_calls: Vec<Value>,
    pub typed_projection: Value,
    pub mir_projection: Value,
    pub dependency_closure: SemanticDependencyClosure,
    pub digests: SemanticQueryDigests,
}

impl SemanticQueryArtifact {
    /// Rejects inputs that violate the minimum invariants at the schema boundary.
    pub fn validate(&self) -> Result<(), SemanticQueryContractError> {
        if self.schema != SEMANTIC_QUERY_SCHEMA {
            return Err(SemanticQueryContractError::SchemaMismatch(
                self.schema.clone(),
            ));
        }
        if self.definition.package_id.is_empty()
            || self.definition.module_id.is_empty()
            || self.definition.def_id.is_empty()
        {
            return Err(SemanticQueryContractError::InvalidField(
                "semantic definition identity must be non-empty".into(),
            ));
        }
        if !valid_sha256(&self.source.sha256) {
            return Err(SemanticQueryContractError::InvalidField(
                "source sha256 must be 64 lowercase hexadecimal characters".into(),
            ));
        }
        if self.source.span_start > self.source.span_end {
            return Err(SemanticQueryContractError::InvalidField(
                "source span start must not exceed end".into(),
            ));
        }
        if self.typed_projection.is_null() || self.mir_projection.is_null() {
            return Err(SemanticQueryContractError::InvalidField(
                "typed and MIR projections are required".into(),
            ));
        }
        if let Some(details) = &self.effect_details {
            let value = serde_json::to_value(details)
                .map_err(|error| SemanticQueryContractError::Canonicalization(error.to_string()))?;
            if self.typed_projection.get("effect_details") != Some(&value)
                || self.mir_projection.get("effect_details") != Some(&value)
            {
                return Err(SemanticQueryContractError::InvalidField(
                    "公開表示・Typed・MIR の効果明細が一致しません。".into(),
                ));
            }
        }
        if self
            .signature
            .call_effects
            .as_ref()
            .is_some_and(|effects| effects != &self.effects)
        {
            return Err(SemanticQueryContractError::InvalidField(
                "関数型の潜在効果と旧形式の効果行が一致しません。".into(),
            ));
        }
        self.dependency_closure.validate()?;
        if self.digests.source.schema != SOURCE_BYTES_SCHEMA
            || self.digests.source.algorithm != "sha256"
            || self.digests.source.domain != "source"
            || self.digests.source.normalization != SOURCE_BYTES_NORMALIZATION
            || !valid_sha256(&self.digests.source.sha256)
        {
            return Err(SemanticQueryContractError::DigestHeaderInvalid(
                "source".into(),
            ));
        }
        if self.digests.source.sha256 != self.source.sha256 {
            return Err(SemanticQueryContractError::DigestMismatch("source".into()));
        }
        self.validate_digest(
            "contract_target",
            &self.digests.contract_target,
            Some(&self.definition),
        )?;
        self.validate_digest("typed", &self.digests.typed, Some(&self.typed_projection))?;
        self.validate_digest("mir", &self.digests.mir, Some(&self.mir_projection))?;
        self.digests
            .dependency_closure
            .validate_header("dependency_closure")?;
        let actual = canonical_json_sha256(&self.dependency_closure)
            .map_err(|error| SemanticQueryContractError::Canonicalization(error.to_string()))?;
        if actual != self.digests.dependency_closure.sha256 {
            return Err(SemanticQueryContractError::StaleDependency(
                "dependency closure digest mismatch".into(),
            ));
        }
        Ok(())
    }

    fn validate_digest(
        &self,
        domain: &str,
        digest: &SemanticDigest,
        value: Option<&impl Serialize>,
    ) -> Result<(), SemanticQueryContractError> {
        digest.validate_header(domain)?;
        if let Some(value) = value {
            let actual = canonical_json_sha256(value)
                .map_err(|error| SemanticQueryContractError::Canonicalization(error.to_string()))?;
            if actual != digest.sha256 {
                return Err(SemanticQueryContractError::DigestMismatch(domain.into()));
            }
        }
        Ok(())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_schema() {
        let artifact = SemanticQueryArtifact {
            schema: "reml.semantic-query/0".into(),
            producer: SemanticProducerProfile {
                language_profile: "canonical".into(),
                edition: "2026".into(),
                compiler: "reml-frontend".into(),
                compiler_version: "0".into(),
                mir_schema_version: "frontend-mir/0.8".into(),
            },
            definition: SemanticDefinitionIdentity {
                package_id: "workspace".into(),
                module_id: "demo".into(),
                def_id: "workspace::demo::answer".into(),
            },
            name: "answer".into(),
            visibility: "private".into(),
            source: SemanticSourceIdentity {
                sha256: "0".repeat(64),
                span_start: 0,
                span_end: 1,
            },
            signature: SemanticFunctionSignature {
                parameters: Vec::new(),
                return_type: "Int64".into(),
                is_async: false,
                is_unsafe: false,
                call_effects: None,
            },
            effects: Vec::new(),
            effect_details: None,
            capabilities: Vec::new(),
            allocation_summary: "unknown".into(),
            trait_witnesses: Vec::new(),
            resolved_calls: Vec::new(),
            typed_projection: serde_json::json!({}),
            mir_projection: serde_json::json!({}),
            dependency_closure: SemanticDependencyClosure {
                schema: SEMANTIC_DEPENDENCY_CLOSURE_SCHEMA.into(),
                status: "complete".into(),
                root: "workspace::demo::answer".into(),
                nodes: Vec::new(),
                edges: Vec::new(),
            },
            digests: SemanticQueryDigests {
                source: placeholder_digest("source"),
                contract_target: placeholder_digest("contract_target"),
                typed: placeholder_digest("typed"),
                mir: placeholder_digest("mir"),
                dependency_closure: placeholder_digest("dependency_closure"),
            },
        };
        assert!(artifact.validate().is_err());
    }

    fn placeholder_digest(domain: &str) -> SemanticDigest {
        SemanticDigest {
            schema: CANONICAL_JSON_SCHEMA.into(),
            algorithm: "sha256".into(),
            domain: domain.into(),
            normalization: CANONICAL_JSON_NORMALIZATION.into(),
            sha256: "0".repeat(64),
        }
    }
}
