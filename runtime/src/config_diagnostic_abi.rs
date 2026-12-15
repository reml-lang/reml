//! Pure configuration diagnostic envelopes and ABI result construction.
use super::{reml_result_err_payload, runtime_build_guard_diagnostic_payload};
use serde_json::Value;
use std::ffi::c_void;

pub(super) fn config_result_err(
    payload: crate::config::ConfigLoadDiagnosticPayload,
) -> *mut c_void {
    let extensions = config_diagnostic_extensions(&payload);
    let code: &'static str = Box::leak(payload.code.into_boxed_str());
    let diagnostic = config_guard_diagnostic(code, payload.message, extensions);
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

pub(super) fn config_operation_error(
    code: &'static str,
    field: &str,
    message: &str,
) -> *mut c_void {
    let mut extensions = serde_json::Map::new();
    extensions.insert(
        "config".into(),
        serde_json::json!({
            "source": "runtime-witness",
            "key_path": [field],
        }),
    );
    let diagnostic = config_guard_diagnostic(code, message.into(), extensions);
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

fn config_diagnostic_extensions(
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) -> serde_json::Map<String, Value> {
    let config = config_diagnostic_details(payload);
    let mut extensions = serde_json::Map::new();
    extensions.insert("config".into(), Value::Object(config));
    extensions
}

fn config_guard_diagnostic(
    code: &'static str,
    message: String,
    extensions: serde_json::Map<String, Value>,
) -> crate::prelude::ensure::GuardDiagnostic {
    crate::prelude::ensure::GuardDiagnostic {
        code,
        domain: "config",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata: serde_json::Map::new(),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "all fields map one-to-one to the stable config diagnostic envelope"
)]
pub(super) fn config_runtime_payload(
    code: &str,
    reason: &str,
    source: &str,
    key_path: Vec<String>,
    manifest_path: Option<String>,
    compatibility: Option<String>,
    feature_guard: Vec<String>,
    diff: Vec<String>,
) -> crate::config::ConfigLoadDiagnosticPayload {
    crate::config::ConfigLoadDiagnosticPayload {
        message: code.into(),
        code: code.into(),
        reason: reason.into(),
        source: source.into(),
        key_path,
        snapshot_line: 1,
        snapshot_column: 1,
        snapshot_fragment: String::new(),
        manifest_path,
        compatibility,
        feature_guard,
        diff,
    }
}

fn config_diagnostic_details(
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) -> serde_json::Map<String, Value> {
    let mut config = serde_json::Map::new();
    config.insert("reason".into(), Value::String(payload.reason.clone()));
    config.insert("source".into(), Value::String(payload.source.clone()));
    config.insert(
        "key_path".into(),
        Value::Array(
            payload
                .key_path
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    add_config_optional_details(&mut config, payload);
    config.insert(
        "feature_guard".into(),
        Value::Array(
            payload
                .feature_guard
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    config.insert(
        "diff".into(),
        Value::Array(payload.diff.iter().cloned().map(Value::String).collect()),
    );
    config
}

fn add_config_optional_details(
    config: &mut serde_json::Map<String, Value>,
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) {
    if let Some(path) = &payload.manifest_path {
        config.insert("manifest_path".into(), Value::String(path.clone()));
    }
    if let Some(compatibility) = &payload.compatibility {
        config.insert("compatibility".into(), Value::String(compatibility.clone()));
    }
}

#[cfg(test)]
mod config_diagnostic_boundary_tests {
    use super::*;

    #[test]
    fn config_diagnostic_preserves_optional_fields_and_snapshot_in_one_envelope() {
        for include_optional in [false, true] {
            let payload = config_runtime_payload(
                "config.test.invalid",
                "invalid",
                "runtime",
                vec!["service".into(), "port".into()],
                include_optional.then(|| "config.yaml".into()),
                include_optional.then(|| "yaml-stream-current".into()),
                vec!["feature.a".into()],
                vec!["changed".into()],
            );
            assert_eq!(payload.snapshot_line, 1);
            assert_eq!(payload.snapshot_column, 1);
            assert_eq!(payload.snapshot_fragment, "");
            let extensions = config_diagnostic_extensions(&payload);
            let diagnostic =
                config_guard_diagnostic("config.test.invalid", payload.message, extensions);
            assert_eq!(diagnostic.code, "config.test.invalid");
            assert_eq!(diagnostic.message, "config.test.invalid");
            assert_eq!(diagnostic.domain, "config");
            assert!(matches!(
                diagnostic.severity,
                crate::prelude::ensure::DiagnosticSeverity::Error
            ));
            assert!(diagnostic.notes.is_empty());
            assert!(diagnostic.audit_metadata.is_empty());
            let mut expected = serde_json::json!({"config": {"reason":"invalid", "source":"runtime", "key_path":["service", "port"], "feature_guard":["feature.a"], "diff":["changed"]}});
            if include_optional {
                expected["config"]["manifest_path"] = Value::String("config.yaml".into());
                expected["config"]["compatibility"] = Value::String("yaml-stream-current".into());
            }
            assert_eq!(Value::Object(diagnostic.extensions), expected);
        }
    }
}
