//! Shared contract for declared WASI 0.2 command capabilities and actual component imports.

use crate::wasm_artifact::WasmLaunchRequirement;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const WASI_CAPABILITY_MANIFEST_SCHEMA: &str = "reml.wasi-capabilities/1";
pub const WASI_CAPABILITY_PROFILE_V2_SCHEMA: &str = "reml.wasi-capabilities/2";
pub const WASI_EFFECTIVE_GRANT_SCHEMA: &str = "reml.wasi-effective-grant/1";

pub const WASI_COMMAND_CAPABILITIES: &[&str] = &[
    "wasi.args",
    "wasi.environment",
    "wasi.stdio",
    "wasi.exit",
    "wasi.clock.wall",
    "wasi.clock.monotonic",
    "wasi.random",
    "wasi.filesystem.preopen",
];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WasiCapabilityManifest {
    pub schema: String,
    pub canonical_target: String,
    pub entry_model: String,
    pub declared: BTreeSet<String>,
    pub actual_imports: BTreeSet<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WasiEffectiveGrant {
    pub schema: String,
    pub capabilities: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub launch_capability_grants: BTreeMap<String, String>,
    pub preopen_guest_paths: BTreeSet<String>,
    pub environment_keys: BTreeSet<String>,
    pub stdio_directions: BTreeSet<String>,
    pub clock_policy: String,
    pub random_policy: String,
    pub resource_ceilings: BTreeMap<String, u64>,
}

impl WasiEffectiveGrant {
    /// Uses BTree collections and field order to build digest input without secret values or host paths.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WasiCapabilityProfileV2 {
    pub schema: String,
    pub canonical_target: String,
    pub entry_model: String,
    pub declared: BTreeSet<String>,
    pub actual_imports: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch_capability_requirements: Vec<WasmLaunchRequirement>,
    pub effective_grant: WasiEffectiveGrant,
    pub effective_grant_sha256: String,
}

fn wasi02_interface(import: &str) -> Option<&str> {
    let (interface, version) = import.rsplit_once('@')?;
    let patch = version.strip_prefix("0.2.")?;
    (!patch.is_empty() && patch.bytes().all(|byte| byte.is_ascii_digit())).then_some(interface)
}

pub fn import_capability_alternatives(import: &str) -> &'static [&'static str] {
    match wasi02_interface(import) {
        Some("wasi:cli/environment") => &["wasi.args", "wasi.environment"],
        Some(
            "wasi:cli/stdin"
            | "wasi:cli/stdout"
            | "wasi:cli/stderr"
            | "wasi:cli/terminal-input"
            | "wasi:cli/terminal-output"
            | "wasi:cli/terminal-stdin"
            | "wasi:cli/terminal-stdout"
            | "wasi:cli/terminal-stderr",
        ) => &["wasi.stdio"],
        Some("wasi:cli/exit") => &["wasi.exit"],
        Some("wasi:clocks/wall-clock") => &["wasi.clock.wall"],
        Some("wasi:clocks/monotonic-clock") => &["wasi.clock.monotonic"],
        Some("wasi:random/random" | "wasi:random/insecure" | "wasi:random/insecure-seed") => {
            &["wasi.random"]
        }
        Some("wasi:filesystem/types" | "wasi:filesystem/preopens") => &["wasi.filesystem.preopen"],
        Some("wasi:io/streams" | "wasi:io/error") => &["wasi.stdio", "wasi.filesystem.preopen"],
        Some("wasi:io/poll") => &[
            "wasi.stdio",
            "wasi.filesystem.preopen",
            "wasi.clock.monotonic",
        ],
        _ => &[],
    }
}

/// Derives host authorities from the final component's versioned import surface.
pub fn required_wasi_capabilities(imports: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut required = BTreeSet::new();
    let mut infrastructure = Vec::new();
    for import in imports {
        let authorities = import_capability_alternatives(import);
        if authorities.is_empty() {
            return Err(format!("undeclared WASI interface import: {import}"));
        }
        if import.starts_with("wasi:io/") {
            infrastructure.push((import, authorities));
        } else {
            required.extend(authorities.iter().map(|authority| (*authority).to_owned()));
        }
    }
    for (import, authorities) in infrastructure {
        if !authorities
            .iter()
            .any(|authority| required.contains(*authority))
        {
            return Err(format!(
                "WASI import {import} lacks an associated host interface"
            ));
        }
    }
    Ok(required)
}

pub fn validate_wasi_capability_manifest(manifest: &WasiCapabilityManifest) -> Result<(), String> {
    if manifest.schema != WASI_CAPABILITY_MANIFEST_SCHEMA {
        return Err("execution.wasi.capability_schema_mismatch".into());
    }
    if manifest.canonical_target != "wasm32-wasip2" || manifest.entry_model != "command" {
        return Err("execution.wasi.capability_target_mismatch".into());
    }
    let known = WASI_COMMAND_CAPABILITIES
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    if let Some(unknown) = manifest
        .declared
        .iter()
        .filter(|capability| capability.starts_with("wasi."))
        .find(|capability| !known.contains(capability.as_str()))
    {
        return Err(format!("unknown initial WASI capability: {unknown}"));
    }
    for import in &manifest.actual_imports {
        let alternatives = import_capability_alternatives(import);
        if alternatives.is_empty() {
            return Err(format!("undeclared WASI interface import: {import}"));
        }
        if import.starts_with("wasi:cli/environment") {
            if !alternatives
                .iter()
                .all(|capability| manifest.declared.contains(*capability))
            {
                return Err(format!(
                    "WASI import {import} requires capabilities {}",
                    alternatives.join(", ")
                ));
            }
        } else if !alternatives
            .iter()
            .any(|capability| manifest.declared.contains(*capability))
        {
            return Err(format!(
                "WASI import {import} requires one of {}",
                alternatives.join(", ")
            ));
        }
    }
    Ok(())
}

pub fn validate_wasi_capability_profile_v2(
    profile: &WasiCapabilityProfileV2,
) -> Result<(), String> {
    if profile.schema != WASI_CAPABILITY_PROFILE_V2_SCHEMA
        || profile.effective_grant.schema != WASI_EFFECTIVE_GRANT_SCHEMA
    {
        return Err("execution.wasi.capability_schema_mismatch".into());
    }
    if !crate::wasm_artifact::valid_launch_requirements(&profile.launch_capability_requirements)
        || profile
            .effective_grant
            .launch_capability_grants
            .iter()
            .any(|(id, stage)| {
                !profile
                    .launch_capability_requirements
                    .iter()
                    .any(|requirement| requirement.id == *id)
                    || !reml_mir::CapabilityStage::parse(stage)
                        .is_some_and(|parsed| parsed.as_str() == stage)
            })
    {
        return Err("execution.wasi.launch_capability_profile_invalid".into());
    }
    validate_wasi_capability_manifest(&WasiCapabilityManifest {
        schema: WASI_CAPABILITY_MANIFEST_SCHEMA.into(),
        canonical_target: profile.canonical_target.clone(),
        entry_model: profile.entry_model.clone(),
        declared: profile.declared.clone(),
        actual_imports: profile.actual_imports.clone(),
    })?;
    if let Some(capability) = profile
        .declared
        .iter()
        .find(|capability| !profile.effective_grant.capabilities.contains(*capability))
    {
        return Err(format!(
            "execution.wasi.grant_insufficient: capability={capability}"
        ));
    }
    let mut required_by_imports = BTreeSet::new();
    for import in &profile.actual_imports {
        for capability in import_capability_alternatives(import) {
            if profile.declared.contains(*capability) {
                required_by_imports.insert((*capability).to_string());
            }
        }
    }
    if let Some(capability) = profile
        .declared
        .iter()
        .find(|capability| !required_by_imports.contains(*capability))
    {
        return Err(format!(
            "execution.wasi.capability_overdeclared: capability={capability}"
        ));
    }
    if profile.effective_grant_sha256.len() != 64
        || !profile
            .effective_grant_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("execution.wasi.grant_digest_invalid".into());
    }
    for path in &profile.effective_grant.preopen_guest_paths {
        if path.contains('\\') || path.split('/').any(|segment| segment == "..") {
            return Err("execution.wasi.grant_guest_path_invalid".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(import: &str, declared: &[&str]) -> WasiCapabilityManifest {
        WasiCapabilityManifest {
            schema: WASI_CAPABILITY_MANIFEST_SCHEMA.into(),
            canonical_target: "wasm32-wasip2".into(),
            entry_model: "command".into(),
            declared: declared.iter().map(|value| (*value).into()).collect(),
            actual_imports: BTreeSet::from([import.into()]),
        }
    }

    #[test]
    fn actual_import_requires_declared_capability() {
        assert!(
            validate_wasi_capability_manifest(&manifest("wasi:filesystem/types@0.2.12", &[]))
                .is_err()
        );
        validate_wasi_capability_manifest(&manifest(
            "wasi:filesystem/types@0.2.12",
            &["wasi.filesystem.preopen"],
        ))
        .unwrap();
    }

    #[test]
    fn ambient_or_initially_unsupported_interface_fails_closed() {
        assert!(validate_wasi_capability_manifest(&manifest(
            "wasi:sockets/tcp@0.2.12",
            &["wasi.network"]
        ))
        .is_err());
    }

    #[test]
    fn derives_only_host_authorities_for_the_final_imports() {
        let imports = BTreeSet::from([
            "wasi:cli/exit@0.2.12".into(),
            "wasi:cli/stdout@0.2.12".into(),
            "wasi:io/error@0.2.12".into(),
            "wasi:io/streams@0.2.12".into(),
        ]);
        assert_eq!(
            required_wasi_capabilities(&imports).unwrap(),
            BTreeSet::from(["wasi.exit".into(), "wasi.stdio".into()])
        );

        let unversioned = BTreeSet::from(["wasi:cli/stdout".into()]);
        assert!(required_wasi_capabilities(&unversioned).is_err());
        let incompatible = BTreeSet::from(["wasi:cli/stdout@0.3.0".into()]);
        assert!(required_wasi_capabilities(&incompatible).is_err());
        let spoofed = BTreeSet::from(["wasi:cli/stdout-extra@0.2.12".into()]);
        assert!(required_wasi_capabilities(&spoofed).is_err());
    }

    #[test]
    fn effective_grant_contains_declared_grants_and_preserves_host_secret_spelling() {
        let grant = WasiEffectiveGrant {
            schema: WASI_EFFECTIVE_GRANT_SCHEMA.into(),
            capabilities: BTreeSet::from(["wasi.stdio".into()]),
            launch_capability_grants: BTreeMap::new(),
            preopen_guest_paths: BTreeSet::from([".".into()]),
            environment_keys: BTreeSet::from(["MODE".into()]),
            stdio_directions: BTreeSet::from(["stdout".into()]),
            clock_policy: "host".into(),
            random_policy: "host".into(),
            resource_ceilings: BTreeMap::from([("stdout_bytes".into(), 1024)]),
        };
        let bytes = grant.canonical_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("/host/private"));
        let profile = WasiCapabilityProfileV2 {
            schema: WASI_CAPABILITY_PROFILE_V2_SCHEMA.into(),
            canonical_target: "wasm32-wasip2".into(),
            entry_model: "command".into(),
            declared: BTreeSet::from(["wasi.stdio".into()]),
            actual_imports: BTreeSet::from(["wasi:cli/stdout@0.2.12".into()]),
            launch_capability_requirements: Vec::new(),
            effective_grant: grant,
            effective_grant_sha256: "a".repeat(64),
        };
        validate_wasi_capability_profile_v2(&profile).unwrap();
        let mut insufficient = profile;
        insufficient.effective_grant.capabilities.clear();
        assert!(validate_wasi_capability_profile_v2(&insufficient)
            .unwrap_err()
            .starts_with("execution.wasi.grant_insufficient"));
    }

    #[test]
    fn effective_profile_distinguishes_excess_declarations_from_missing_grants() {
        let profile = WasiCapabilityProfileV2 {
            schema: WASI_CAPABILITY_PROFILE_V2_SCHEMA.into(),
            canonical_target: "wasm32-wasip2".into(),
            entry_model: "command".into(),
            declared: BTreeSet::from(["wasi.stdio".into(), "wasi.random".into()]),
            actual_imports: BTreeSet::from(["wasi:cli/stdout@0.2.12".into()]),
            launch_capability_requirements: Vec::new(),
            effective_grant: WasiEffectiveGrant {
                schema: WASI_EFFECTIVE_GRANT_SCHEMA.into(),
                capabilities: BTreeSet::from(["wasi.stdio".into(), "wasi.random".into()]),
                launch_capability_grants: BTreeMap::new(),
                preopen_guest_paths: BTreeSet::new(),
                environment_keys: BTreeSet::new(),
                stdio_directions: BTreeSet::from(["stdout".into()]),
                clock_policy: "denied".into(),
                random_policy: "host".into(),
                resource_ceilings: BTreeMap::new(),
            },
            effective_grant_sha256: "a".repeat(64),
        };
        assert!(validate_wasi_capability_profile_v2(&profile)
            .unwrap_err()
            .starts_with("execution.wasi.capability_overdeclared"));
    }
}
