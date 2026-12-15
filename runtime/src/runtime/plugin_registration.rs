//! 署名済みWasmプラグインの登録コールバックを隔離して実行する。

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    capability::{
        CapabilityRegistry, PluginCapabilityClass, PluginDefinition, PluginDefinitionKind,
    },
    config::ManifestCapabilities,
    runtime::{
        plugin::{
            record_registration_rollback, BundleContext, PluginBundleRegistration, PluginError,
            PluginLoadError, PluginLoader, PluginModuleInfo, SignatureRequirement,
            VerificationPolicy,
        },
        plugin_bridge::{
            PluginExecutionBridge, PluginInvokeRequest, PluginLoadRequest, PluginSandboxConstraint,
            PluginSandboxFileAccess, PluginSandboxNetworkAccess, PluginWasmBridge,
        },
    },
    stage::StageRequirement,
};

const REGISTER_ENTRYPOINT: &str = "plugin.register";

/// 利用者が別途指定した、プロジェクトと版の組み合わせに対する審査結果。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginRegistrationApproval {
    pub project_root: PathBuf,
    pub grants: Vec<PluginRegistrationGrant>,
}

/// 個々のプラグインに許可する登録名と、登録前に確認する権限。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginRegistrationGrant {
    pub plugin_id: String,
    pub version: String,
    pub reviewed: bool,
    pub required_capability: String,
    pub required_stage: StageRequirement,
    pub scopes: Vec<PluginRegistrationScope>,
}

/// 登録操作と対象名の組み合わせ。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginRegistrationScope {
    pub operation: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CallbackRegistration {
    operation: String,
    name: String,
    #[serde(default)]
    definition: Value,
}

/// 公開された定義を取得する。
pub fn lookup_plugin_definition(
    project_root: impl AsRef<Path>,
    kind: PluginDefinitionKind,
    name: &str,
) -> Option<PluginDefinition> {
    let project_root = project_root.as_ref().canonicalize().ok()?;
    CapabilityRegistry::registry().plugin_definition(&project_root, kind, name)
}

/// 承認を確認したバンドルをロードし、全コールバックの登録を一括公開する。
pub fn register_bundle_with_approval(
    bundle_path: impl AsRef<Path>,
    project_root: impl AsRef<Path>,
    loader: &PluginLoader,
    approval: &PluginRegistrationApproval,
) -> Result<PluginBundleRegistration, PluginError> {
    let (bundle, artifacts) =
        loader.load_bundle_for_action(bundle_path.as_ref().to_str().ok_or_else(|| {
            PluginError::Io {
                message: "バンドルのパスを UTF-8 として読めません".into(),
            }
        })?)?;
    let (integrity_status, signature_status) = loader.verify_bundle_trust_for(
        &bundle,
        VerificationPolicy::Strict,
        SignatureRequirement::Publisher,
    )?;
    let context = BundleContext::new(&bundle, integrity_status.clone()).register_enabled();
    let project = project_root
        .as_ref()
        .canonicalize()
        .map_err(|error| reject(&context, None, "authorize", &error.to_string()))?;
    if !project.join("reml.toml").is_file()
        || approval.project_root.canonicalize().ok().as_deref() != Some(project.as_path())
    {
        return Err(reject(
            &context,
            None,
            "authorize",
            "plugin.registration.project_mismatch",
        ));
    }

    let pending = loader.prepare_bundle_registration(&bundle, &context)?;
    let mut callbacks = Vec::new();
    for (index, manifest) in bundle.plugins.iter().enumerate() {
        let plugin_id = &manifest.project.name.0;
        if !manifest
            .plugin
            .entrypoints
            .iter()
            .any(|entrypoint| entrypoint == REGISTER_ENTRYPOINT)
        {
            continue;
        }
        let grant = approval
            .grants
            .iter()
            .find(|grant| {
                grant.plugin_id == *plugin_id && grant.version == manifest.project.version.0
            })
            .filter(|grant| grant.reviewed)
            .ok_or_else(|| {
                reject(
                    &context,
                    Some(plugin_id),
                    "authorize",
                    "plugin.registration.approval_required",
                )
            })?;
        let capabilities =
            ManifestCapabilities::from_manifest(manifest).map_err(PluginLoadError::from)?;
        if !capabilities
            .get(&grant.required_capability)
            .is_some_and(|record| {
                let declared_stage = match record.stage {
                    StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => stage,
                };
                grant.required_stage.satisfies(declared_stage)
            })
        {
            return Err(reject(
                &context,
                Some(plugin_id),
                "authorize",
                "plugin.registration.capability_or_stage_denied",
            ));
        }
        let module = bundle
            .module_info_for(plugin_id)
            .filter(|module| {
                bundle.plugin_capability_classes.get(index) == Some(&PluginCapabilityClass::Safe)
                    && artifacts.get(plugin_id).is_some_and(|entries| {
                        entries.iter().any(|entry| {
                            Path::new(&entry.path_or_uri) == module.module_path
                                && entry.capability_profile.as_deref() == Some("safe")
                        })
                    })
            })
            .ok_or_else(|| {
                reject(
                    &context,
                    Some(plugin_id),
                    "authorize",
                    "plugin.registration.safe_wasm_required",
                )
            })?;
        callbacks.push((manifest, grant, capabilities, module));
    }

    let bridge = PluginWasmBridge::new();
    let mut definitions = Vec::new();
    for (manifest, grant, capabilities, module) in callbacks {
        let plugin_id = &manifest.project.name.0;
        let response =
            invoke_registration(&bridge, manifest, module, bundle.bundle_hash.as_deref()).map_err(
                |error| reject(&context, Some(plugin_id), "callback", &error.to_string()),
            )?;
        let registrations: Vec<CallbackRegistration> = serde_json::from_slice(&response)
            .map_err(|error| reject(&context, Some(plugin_id), "decode", &error.to_string()))?;
        let mut names = BTreeSet::new();
        for registration in registrations {
            let operation = registration.operation.as_str();
            let name = registration.name.as_str();
            if name.is_empty()
                || name.trim() != name
                || !names.insert((registration.operation.clone(), registration.name.clone()))
                || !grant
                    .scopes
                    .iter()
                    .any(|scope| scope.operation == operation && scope.name == name)
            {
                return Err(reject(
                    &context,
                    Some(plugin_id),
                    operation,
                    &format!("plugin.registration.scope_denied: {name}"),
                ));
            }
            let kind = match operation {
                "parser" => PluginDefinitionKind::Parser,
                "schema" => PluginDefinitionKind::Schema,
                "diagnostic" => PluginDefinitionKind::Diagnostic,
                "capability" if capabilities.get(name).is_some() => continue,
                _ => {
                    return Err(reject(
                        &context,
                        Some(plugin_id),
                        operation,
                        "plugin.registration.operation_denied",
                    ))
                }
            };
            if !registration.definition.is_object()
                || (kind == PluginDefinitionKind::Parser
                    && registration.definition["literal"]
                        .as_str()
                        .is_none_or(str::is_empty))
            {
                return Err(reject(
                    &context,
                    Some(plugin_id),
                    operation,
                    "plugin.registration.invalid_definition",
                ));
            }
            definitions.push(PluginDefinition {
                project_root: project.clone(),
                plugin_id: plugin_id.clone(),
                kind,
                name: registration.name,
                definition: registration.definition,
            });
        }
    }

    let plugins = loader
        .publish_plugin_registrations(pending, definitions, Some(&context))
        .map_err(|error| PluginError::BundleInstallFailed {
            message: error.to_string(),
            capability_error: None,
        })?;
    Ok(PluginBundleRegistration {
        bundle_id: bundle.bundle_id,
        bundle_version: bundle.bundle_version,
        plugins,
        integrity_status,
        signature_status,
    })
}

fn invoke_registration(
    bridge: &PluginWasmBridge,
    manifest: &crate::config::Manifest,
    module: &PluginModuleInfo,
    bundle_hash: Option<&str>,
) -> Result<Vec<u8>, PluginError> {
    let instance = bridge.load(PluginLoadRequest {
        manifest,
        bundle_hash,
        module_path: Some(&module.module_path),
        expected_module_digest: Some(&module.module_hash),
        sandbox_constraint: PluginSandboxConstraint {
            capability_class: PluginCapabilityClass::Safe,
            network_access: PluginSandboxNetworkAccess::None,
            file_access: PluginSandboxFileAccess::None,
            memory_limit_mb: Some(16),
            cpu_limit_millis: Some(50),
            audit_required_satisfied: true,
            approval_token_present: true,
        },
    })?;
    let response = bridge.invoke(
        &instance,
        PluginInvokeRequest {
            entrypoint: REGISTER_ENTRYPOINT.into(),
            payload: serde_json::to_vec(&json!({
                "plugin_id": manifest.project.name.0, "version": manifest.project.version.0,
            }))
            .expect("プラグインIDと版はJSONに変換できる"),
        },
    );
    let unload = bridge.unload(instance);
    let response = response?;
    unload?;
    Ok(response.payload)
}

fn reject(
    context: &BundleContext,
    plugin: Option<&str>,
    operation: &str,
    cause: &str,
) -> PluginError {
    record_registration_rollback(context, plugin, operation, cause);
    PluginError::PolicyViolation {
        message: format!(
            "plugin.registration.not_applied: {} {operation}: {cause}",
            plugin.unwrap_or("")
        ),
    }
}
