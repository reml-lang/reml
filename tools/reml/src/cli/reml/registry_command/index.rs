//! Checks capability, records the audit, fetches and parses JSON, optionally caches it, records audit, and displays the result.
use super::super::{command_failed, fail, registry_audit};
use reml_execution::registry::{
    fetch_registry_index, save_verified_license_policy, write_json_transaction,
};
use std::path::PathBuf;

pub(super) fn run(
    action: &str,
    registry: Option<String>,
    token: Option<&str>,
    cache: Option<PathBuf>,
    audit_log: Option<PathBuf>,
    network_capability: bool,
) {
    if !network_capability {
        command_failed("registry.network.capability_required".into());
    }
    let audit_path = audit_log.unwrap_or_else(|| fail("registry.audit_log.missing".into()));
    let bytes = fetch_registry_index(
        &registry.unwrap_or_else(|| fail("registry.url.missing".into())),
        token,
    )
    .unwrap_or_else(|error| command_failed(error));
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|error| command_failed(format!("registry.index.invalid: {error}")));
    if action == "sync" {
        write_json_transaction(
            &cache.unwrap_or_else(|| fail("registry.cache.missing".into())),
            &value,
        )
        .unwrap_or_else(|error| command_failed(error));
    }
    registry_audit::append(&audit_path, action, "registry", "redacted");
    println!(
        "{}",
        serde_json::to_string_pretty(&value).expect("registry index")
    );
}

pub(super) fn sync_license_policy(
    registry: Option<String>,
    token: Option<&str>,
    cache: Option<PathBuf>,
    trust: Option<PathBuf>,
    audit_log: Option<PathBuf>,
    network_capability: bool,
) {
    if !network_capability {
        command_failed("registry.network.capability_required".into());
    }
    let audit = audit_log.unwrap_or_else(|| fail("registry.audit_log.missing".into()));
    let registry = registry.unwrap_or_else(|| fail("registry.url.missing".into()));
    let cache = cache.unwrap_or_else(|| fail("registry.cache.missing".into()));
    let trust = trust.unwrap_or_else(|| fail("registry.license.trust_missing".into()));
    let version = save_verified_license_policy(&registry, token, &trust, &cache)
        .unwrap_or_else(|error| command_failed(error));
    registry_audit::append(&audit, "sync-license-policy", &registry, "redacted");
    println!(
        "{}",
        serde_json::json!({"registry":registry, "policy_version":version, "saved":cache})
    );
}
