//! Loads dependency trait artifacts and their aliases during initialization.
use super::{DependencyTraitCatalogEntry, JSONRPC_INVALID_PARAMS};
use crate::lsp::protocol::JsonRpcError;
use reml_contracts::trait_environment::{TraitEnvironmentArtifact, MAX_ARTIFACT_BYTES};
use serde_json::{json, Value};
use std::fs;

/// Validates and loads artifacts from `initializationOptions.reml.traitArtifacts`.
///
/// Each entry has an alias and path, for example `{ "alias": "Pkg", "path": "/.../trait-environment.json" }`.
pub(super) fn load_dependency_trait_catalog(
    params: Option<&Value>,
) -> Result<Vec<DependencyTraitCatalogEntry>, JsonRpcError> {
    let Some(entries) =
        params.and_then(|value| value.pointer("/initializationOptions/reml/traitArtifacts"))
    else {
        return Ok(Vec::new());
    };
    let Some(entries) = entries.as_array() else {
        return Err(invalid_dependency_artifact_option(
            None,
            "traitArtifacts must be an array",
        ));
    };
    let mut catalog = Vec::with_capacity(entries.len());
    let mut aliases = std::collections::BTreeSet::new();
    for entry in entries {
        let alias = entry.get("alias").and_then(Value::as_str).unwrap_or("");
        let path = entry.get("path").and_then(Value::as_str).unwrap_or("");
        if alias.is_empty() || path.is_empty() {
            return Err(invalid_dependency_artifact_option(
                (!path.is_empty()).then_some(path),
                "alias and path must be non-empty strings",
            ));
        }
        if !aliases.insert(alias.to_string()) {
            return Err(invalid_dependency_artifact_option(
                Some(path),
                "dependency trait alias must be unique",
            ));
        }
        let bytes = read_artifact_bytes(path)?;
        let artifact = decode_artifact(&bytes, path)?;
        catalog.push(DependencyTraitCatalogEntry {
            alias: alias.to_string(),
            artifact,
        });
    }
    catalog.sort_by(|left, right| left.alias.cmp(&right.alias));
    Ok(catalog)
}

// Keep file size limits and I/O here. The caller retains the buffer through the end of its loop iteration.
fn read_artifact_bytes(path: &str) -> Result<Vec<u8>, JsonRpcError> {
    let metadata = fs::metadata(path)
        .map_err(|error| invalid_dependency_artifact_option(Some(path), &error.to_string()))?;
    if metadata.len() > MAX_ARTIFACT_BYTES as u64 {
        return Err(invalid_dependency_artifact_option(
            Some(path),
            "trait environment artifact exceeds the resource limit",
        ));
    }
    fs::read(path)
        .map_err(|error| invalid_dependency_artifact_option(Some(path), &error.to_string()))
}

// Reuse contract validation and map its errors to LSP independently of server state and I/O.
fn decode_artifact(bytes: &[u8], path: &str) -> Result<TraitEnvironmentArtifact, JsonRpcError> {
    TraitEnvironmentArtifact::from_json(bytes)
        .map_err(|error| invalid_dependency_artifact_option(Some(path), &error.to_string()))
}

fn invalid_dependency_artifact_option(path: Option<&str>, detail: &str) -> JsonRpcError {
    JsonRpcError::new(
        JSONRPC_INVALID_PARAMS,
        "Invalid dependency trait artifact",
        Some(json!({
            "code": "typeclass.lsp.artifact_invalid",
            "path": path,
            "detail": detail,
        })),
    )
}
