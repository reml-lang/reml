//! Builds manifest diagnostics, including their configuration and audit metadata.
use reml_runtime_core::ensure::{DiagnosticNote, DiagnosticSeverity, GuardDiagnostic};
use serde_json::{Map, Value};
use std::path::Path;

/// Manifest-derived identifier used in configuration diagnostics.
const CONFIG_SOURCE_MANIFEST: &str = "manifest";
/// Domain name for configuration diagnostics.
const CONFIG_DOMAIN: &str = "config";

/// Builds a `GuardDiagnostic` for manifest validation.
pub(super) fn manifest_diagnostic(
    code: &'static str,
    message: String,
    manifest_path: Option<&Path>,
    key_path: &[&str],
    notes: Vec<String>,
) -> GuardDiagnostic {
    let config_info = manifest_config_info(manifest_path, key_path);

    let mut extensions = Map::new();
    extensions.insert("config".into(), Value::Object(config_info.clone()));

    let audit_metadata = manifest_audit_metadata(manifest_path, &config_info);

    GuardDiagnostic {
        code,
        domain: CONFIG_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message,
        notes: notes.into_iter().map(DiagnosticNote::plain).collect(),
        extensions,
        audit_metadata,
    }
}

fn manifest_config_info(manifest_path: Option<&Path>, key_path: &[&str]) -> Map<String, Value> {
    let mut config_info = Map::new();
    config_info.insert(
        "source".into(),
        Value::String(CONFIG_SOURCE_MANIFEST.into()),
    );
    if let Some(path) = manifest_path {
        config_info.insert("path".into(), Value::String(path.display().to_string()));
    }
    if !key_path.is_empty() {
        let segments: Vec<Value> = key_path
            .iter()
            .map(|segment| Value::String(segment.to_string()))
            .collect();
        config_info.insert("key_path".into(), Value::Array(segments));
    }

    config_info
}

fn manifest_audit_metadata(
    manifest_path: Option<&Path>,
    config_info: &Map<String, Value>,
) -> Map<String, Value> {
    let mut audit_metadata = Map::new();
    audit_metadata.insert(
        "config.source".into(),
        Value::String(CONFIG_SOURCE_MANIFEST.into()),
    );
    if let Some(path) = manifest_path {
        audit_metadata.insert(
            "config.path".into(),
            Value::String(path.display().to_string()),
        );
    }
    if let Some(key_path_value) = config_info.get("key_path") {
        audit_metadata.insert("config.key_path".into(), key_path_value.clone());
    }

    audit_metadata
}

#[cfg(test)]
#[path = "manifest_diagnostic_tests.rs"]
mod tests;
