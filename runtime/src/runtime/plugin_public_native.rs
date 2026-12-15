//! 固定されたネイティブ成果物の発行元と起動時権限を再検査する。

use std::{
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Mutex, OnceLock},
};

use reml_contracts::native_plugin::{host_target, ABI_VERSION};
use reml_mir::{MirPluginBootstrap, MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION};

use crate::{
    capability::{PluginCapabilityClass, PluginSandboxProfile},
    config::manifest::ManifestCapabilities,
    launch_capability_abi::{native_launch_grant, record_native_capability_check},
    stage::{StageId, StageRequirement},
};

use super::{
    plugin::{
        normalize_sandbox_constraint, IntegrityStatus, PluginError, PluginLoader,
        PluginSandboxOverrides, PluginTrustStore, SignatureRequirement, SignatureStatus,
        VerificationPolicy,
    },
    plugin_bridge::{
        NativePluginExecutionBridge, PluginExecutionBridge, PluginInstance, PluginInvokeRequest,
        PluginLoadRequest,
    },
};

// 起動元が指定する信頼設定。MIRとプロジェクトのキャッシュから信頼鍵を取得しない。
const TRUST_STORE_ENV: &str = "REML_NATIVE_PLUGIN_TRUST_STORE";
static BRIDGE: OnceLock<NativePluginExecutionBridge> = OnceLock::new();
static INSTANCES: Mutex<Vec<PluginInstance>> = Mutex::new(Vec::new());

pub(crate) fn bootstrap(
    value: &serde_json::Value,
    launch: u64,
    publish_metadata: impl FnOnce(&serde_json::Value) -> Result<(), String>,
) -> Result<(), String> {
    let metadata: MirPluginBootstrap =
        serde_json::from_value(value.clone()).map_err(|err| diagnostic("manifest_invalid", err))?;
    if metadata.schema_version != MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION
        || metadata.abi_version.as_deref() != Some(ABI_VERSION)
        || metadata.integrity_status.as_deref() != Some("integrity_checked")
        || metadata.signature_status.as_deref() != Some("signature_verified")
    {
        return Err(diagnostic(
            "native_identity_mismatch",
            "ネイティブ導入の署名済み情報が必要です。",
        ));
    }
    let target = host_target().ok_or_else(|| {
        diagnostic(
            "native_unsupported",
            "この実行対象にはネイティブABIがありません。",
        )
    })?;
    let bundle_path = PathBuf::from(
        metadata
            .bundle_manifest_path
            .as_deref()
            .filter(|path| Path::new(path).is_absolute())
            .ok_or_else(|| {
                diagnostic(
                    "native_identity_mismatch",
                    "署名済みバンドルの絶対パスが必要です。",
                )
            })?,
    );
    let trust_path = std::env::var_os(TRUST_STORE_ENV)
        .ok_or_else(|| diagnostic("native_trust_required", TRUST_STORE_ENV))?;
    let trust = PluginTrustStore::load_path(trust_path)
        .map_err(|err| diagnostic("native_trust_required", err))?;
    let loader = PluginLoader::new()
        .with_trust_store(trust)
        .map_err(|err| diagnostic("native_trust_required", err))?;
    let (bundle, artifacts) = loader
        .load_bundle_for_action(&bundle_path)
        .map_err(|err| diagnostic("native_integrity_mismatch", err))?;
    let (integrity, signature) = loader
        .verify_bundle_trust_for(
            &bundle,
            VerificationPolicy::Strict,
            SignatureRequirement::Publisher,
        )
        .map_err(|err| diagnostic("native_integrity_mismatch", err))?;
    if metadata.bundle_hash.is_none()
        || metadata.bundle_hash != bundle.bundle_hash
        || integrity != IntegrityStatus::Checked
        || signature != Some(SignatureStatus::Verified)
    {
        return Err(diagnostic(
            "native_integrity_mismatch",
            "起動時の署名と導入済みバンドルが一致しません。",
        ));
    }
    let manifest = bundle
        .plugins
        .iter()
        .find(|manifest| {
            manifest.project.name.0 == metadata.plugin_id
                && manifest.project.version.0 == metadata.plugin_version
                && manifest.plugin.abi_version.as_deref() == Some(ABI_VERSION)
                && manifest.plugin.entrypoints == metadata.entrypoints
                && manifest
                    .manifest_path()
                    .is_some_and(|path| path == Path::new(&metadata.manifest_path))
        })
        .ok_or_else(|| {
            diagnostic(
                "native_identity_mismatch",
                "署名済みマニフェストと起動情報が一致しません。",
            )
        })?;

    let candidates = artifacts.get(&metadata.plugin_id).into_iter().flatten();
    let mut selected = candidates.filter(|signed| {
        signed.kind == "native"
            && signed.target == target
            && signed.abi_version.as_deref() == Some(ABI_VERSION)
            && signed.digest.is_some()
            && metadata.runtime_artifacts.iter().any(|pinned| {
                pinned.kind == signed.kind
                    && pinned.target == signed.target
                    && pinned.path_or_uri == signed.path_or_uri
                    && pinned.digest == signed.digest
                    && pinned.abi_version == signed.abi_version
                    && pinned.capability_profile == signed.capability_profile
            })
    });
    let artifact = selected
        .next()
        .filter(|_| selected.next().is_none())
        .ok_or_else(|| {
            diagnostic(
                "native_identity_mismatch",
                "署名済み成果物と選択されたネイティブ成果物が一致しません。",
            )
        })?;
    let profile = match artifact.capability_profile.as_deref() {
        Some("privileged") => PluginCapabilityClass::Privileged,
        Some("unsafe") => PluginCapabilityClass::Unsafe,
        _ => {
            return Err(diagnostic(
                "native_identity_mismatch",
                "ネイティブ成果物の権限区分が不正です。",
            ))
        }
    };

    let required = ManifestCapabilities::from_manifest(manifest)
        .map_err(|err| diagnostic("manifest_invalid", err))?;
    if metadata.plugin_id == reml_contracts::realtime_plugin::PLUGIN_ID
        && reml_contracts::realtime_plugin::declares_scheduler(&metadata.entrypoints)
        && !has_stable_realtime(&required)
    {
        return Err(diagnostic(
            "native_identity_mismatch",
            "公式スケジューラーにはrealtimeのstable宣言が必要です。",
        ));
    }
    if reml_contracts::resource_plugin::required_capability(&metadata.plugin_id)
        .is_some_and(|capability| required.get(capability).is_none())
    {
        return Err(diagnostic(
            "native_identity_mismatch",
            "公式提供元に対応する起動権限の宣言が必要です。",
        ));
    }
    if metadata.capabilities.is_empty() || required.iter().count() != metadata.capabilities.len() {
        return Err(diagnostic(
            "native_identity_mismatch",
            "起動権限の宣言が一致しません。",
        ));
    }
    for (id, cap) in required.iter() {
        let (StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage)) = cap.stage;
        if !metadata.capabilities.iter().any(|entry| {
            entry.id == *id
                && entry.stage == stage.as_str()
                && entry.declared_effects == cap.declared_effects
        }) {
            return Err(diagnostic(
                "native_identity_mismatch",
                format!("署名済み権限 {id} が起動情報と一致しません。"),
            ));
        }
        let actual = native_launch_grant(launch, id).flatten();
        let permitted = actual
            .and_then(|stage| StageId::from_str(stage.as_str()).ok())
            .is_some_and(|actual| {
                cap.stage.matches(actual)
                    && artifact
                        .stage_requirement
                        .is_none_or(|required| required.matches(actual))
            });
        record_native_capability_check(
            id,
            stage.as_str(),
            actual.map(|stage| stage.as_str()),
            "native-plugin",
            (!permitted).then_some("execution.capability.denied"),
        );
        if !permitted {
            return Err(diagnostic(
                "native_capability_denied",
                format!("ネイティブ起動に {id} の付与が必要です。"),
            ));
        }
    }
    // 信頼済みの起動元がトラストストアと宣言済み権限を明示した場合にロードする。
    let bridge = BRIDGE.get_or_init(NativePluginExecutionBridge::new);
    let sandbox = normalize_sandbox_constraint(
        profile,
        match profile {
            PluginCapabilityClass::Privileged => PluginSandboxProfile::Balanced,
            _ => PluginSandboxProfile::Permissive,
        },
        PluginSandboxOverrides {
            approval_token_present: true,
            ..Default::default()
        },
        true,
    );
    let instance = bridge
        .load(PluginLoadRequest {
            manifest,
            bundle_hash: bundle.bundle_hash.as_deref(),
            module_path: Some(Path::new(&artifact.path_or_uri)),
            expected_module_digest: artifact.digest.as_deref(),
            sandbox_constraint: sandbox,
        })
        .map_err(|error| {
            format!(
                "{}: {error}",
                super::plugin::PluginInvokeError::from(&error).code
            )
        })?;
    if let Err(error) = publish_metadata(value) {
        return match bridge.unload(instance) {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!("{error}\n{cleanup}")),
        };
    }
    INSTANCES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(instance);
    Ok(())
}

pub(crate) fn invoke(
    id: &str,
    entrypoint: &str,
    payload: &mut Vec<u8>,
) -> Option<Result<Vec<u8>, PluginError>> {
    let bridge = BRIDGE.get()?;
    let instance = INSTANCES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|instance| instance.plugin_id == id)
        .cloned()?;
    Some(
        bridge
            .invoke(
                &instance,
                PluginInvokeRequest {
                    entrypoint: entrypoint.to_owned(),
                    payload: std::mem::take(payload),
                },
            )
            .map(|response| response.payload),
    )
}

pub(crate) fn shutdown() -> bool {
    let Some(bridge) = BRIDGE.get() else {
        return true;
    };
    let instances = std::mem::take(
        &mut *INSTANCES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    let mut success = true;
    for instance in instances.into_iter().rev() {
        if let Err(error) = bridge.unload(instance) {
            eprintln!(
                "{}: {error}",
                super::plugin::PluginInvokeError::from(&error).code
            );
            success = false;
        }
    }
    success
}

pub(super) fn has_stable_realtime(required: &ManifestCapabilities) -> bool {
    required.get("realtime").is_some_and(|record| {
        matches!(
            record.stage,
            StageRequirement::Exact(StageId::Stable) | StageRequirement::AtLeast(StageId::Stable)
        )
    })
}

#[cfg(reml_native_plugin_host)]
pub(crate) fn with_timer_api<T>(
    call: impl FnOnce(reml_contracts::realtime_plugin::TimerApiV1, *mut std::ffi::c_void) -> T,
) -> Result<T, PluginError> {
    let id = reml_contracts::realtime_plugin::PLUGIN_ID;
    enrolled_bridge(id)
        .ok_or_else(|| PluginError::NotLoaded {
            plugin_id: id.into(),
        })?
        .with_timer_api(call)
}

#[cfg(reml_native_plugin_host)]
pub(crate) fn with_scheduler_api<T>(
    call: impl FnOnce(reml_contracts::realtime_plugin::SchedulerApiV1) -> T,
) -> Result<T, PluginError> {
    let id = reml_contracts::realtime_plugin::PLUGIN_ID;
    enrolled_bridge(id)
        .ok_or_else(|| PluginError::NotLoaded {
            plugin_id: id.into(),
        })?
        .with_scheduler_api(call)
}

#[cfg(reml_native_plugin_host)]
pub(crate) fn with_process_pipes<T>(
    builtin: reml_contracts::resource_plugin::ProcessPipeApiV1,
    call: impl FnOnce(reml_contracts::resource_plugin::ProcessPipeApiV1) -> T,
) -> Result<T, PluginError> {
    match enrolled_bridge(reml_contracts::resource_plugin::PROCESS_ID) {
        Some(bridge) => bridge.with_process_pipes(call),
        None => Ok(call(builtin)),
    }
}

#[cfg(reml_native_plugin_host)]
pub(crate) fn with_memory_mapping<T>(
    builtin: reml_contracts::resource_plugin::MemoryMappingApiV1,
    call: impl FnOnce(reml_contracts::resource_plugin::MemoryMappingApiV1) -> T,
) -> Result<T, PluginError> {
    match enrolled_bridge(reml_contracts::resource_plugin::MEMORY_ID) {
        Some(bridge) => bridge.with_memory_mapping(call),
        None => Ok(call(builtin)),
    }
}

#[cfg(reml_native_plugin_host)]
fn enrolled_bridge(id: &str) -> Option<&'static NativePluginExecutionBridge> {
    let bridge = BRIDGE.get()?;
    INSTANCES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|instance| instance.plugin_id == id)
        .then_some(bridge)
}

fn diagnostic(code: &str, detail: impl std::fmt::Display) -> String {
    format!("runtime.plugin.invoke.{code}: {detail}")
}
