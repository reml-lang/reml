use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

use reml_contracts::{realtime_plugin, resource_plugin};
use serde_json::{Map as JsonMap, Value};

use crate::{
    capability::{PluginCapabilityClass, PluginSandboxProfile},
    config::{
        manifest::{ManifestCapabilities, PluginMetadataSection},
        plugin_registry::parse_registry_plugin_metadata_value,
    },
    runtime::{
        plugin::{
            artifacts_match_for_bundle_diff, is_supported_plugin_wasm,
            record_registration_rollback, resolve_runtime_artifact_precedence, BundleContext,
            BundleRuntimeArtifacts, PluginBundleManifest, PluginBundleRegistration, PluginError,
            PluginInstallRouteContext, PluginInvokeErrorCode, PluginRuntimeArtifact,
            PluginRuntimeArtifactSource, SignatureRequirement, VerificationPolicy,
        },
        plugin_bridge::{PluginInstance, PluginLoadRequest},
        plugin_contract::{PluginActionRequest, PluginArtifactKind},
    },
};

use super::{
    plugin_manager_action_lane::{ArtifactAssessment, BundleResolutionSummary},
    PluginRuntimeHandle, PluginRuntimeManager, PluginRuntimeRecord, PluginRuntimeState,
};

fn artifact_blocking_reasons(
    request: &PluginActionRequest,
    artifact: &PluginRuntimeArtifact,
    kind: PluginArtifactKind,
) -> Vec<&'static str> {
    if kind == PluginArtifactKind::Wasm {
        return if is_supported_plugin_wasm(artifact) {
            Vec::new()
        } else {
            vec!["plugin.artifact.wasm_target_or_abi_unsupported"]
        };
    }
    let mut reasons = Vec::new();
    let mut target = artifact.target.split('-');
    if target.next() != Some(std::env::consts::ARCH) {
        reasons.push("plugin.artifact.native_arch_mismatch");
    }
    let host_os = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    };
    if !target.any(|component| component == host_os) {
        reasons.push("plugin.artifact.native_os_mismatch");
    }
    if artifact.abi_version.as_deref() != Some(reml_contracts::native_plugin::ABI_VERSION) {
        reasons.push("plugin.artifact.native_abi_mismatch");
    }
    if artifact
        .capability_profile
        .as_deref()
        .is_none_or(|profile| !matches!(profile, "privileged" | "unsafe"))
    {
        reasons.push("plugin.artifact.native_profile_required");
    }
    if request
        .extensions
        .get("approval_token")
        .and_then(Value::as_str)
        .is_none_or(|token| token.trim().is_empty())
    {
        reasons.push("plugin.artifact.native_approval_required");
    }
    if reml_contracts::native_plugin::host_target().is_none() {
        reasons.push("plugin.artifact.native_unsupported");
    } else if reasons.is_empty()
        && reml_contracts::native_plugin::host_target() != Some(artifact.target.as_str())
    {
        reasons.push("plugin.artifact.native_target_unsupported");
    }
    reasons
}

impl PluginRuntimeManager {
    pub(super) fn load_bundle_and_attach_with_profile(
        &self,
        path: impl AsRef<Path>,
        policy: VerificationPolicy,
        sandbox_profile: PluginSandboxProfile,
        request: Option<&crate::runtime::plugin_contract::PluginActionRequest>,
        route_context: Option<PluginInstallRouteContext>,
        signature_requirement: SignatureRequirement,
    ) -> Result<PluginBundleRegistration, PluginError> {
        let bundle_path = path.as_ref();
        let bundle = self.loader.load_bundle_manifest(bundle_path)?;
        Self::evaluate_bundle_class_constraints(&bundle, request, sandbox_profile)?;
        {
            let state_guard = self
                .state
                .lock()
                .map_err(|_| PluginError::InvocationFailed {
                    code: PluginInvokeErrorCode::InternalState,
                    message: "plugin runtime state lock is poisoned".to_string(),
                })?;
            let mut seen = BTreeSet::new();
            for manifest in &bundle.plugins {
                let plugin_id = manifest.project.name.0.clone();
                if !seen.insert(manifest.project.name.0.as_str())
                    || matches!(
                        state_guard.get(&plugin_id).map(|record| record.state),
                        Some(PluginRuntimeState::Loaded)
                    )
                {
                    return Err(PluginError::AlreadyLoaded { plugin_id });
                }
            }
        }
        let (integrity_status, signature_status) =
            self.loader
                .verify_bundle_trust_for(&bundle, policy, signature_requirement)?;
        let install_route = route_context.unwrap_or_else(|| {
            crate::runtime::plugin::PluginInstallRouteContext::bundle(Some(
                bundle_path.to_string_lossy().to_string(),
            ))
        });
        let context =
            BundleContext::with_route_context(&bundle, integrity_status.clone(), install_route);
        let pending = self
            .loader
            .prepare_bundle_registration(&bundle, &context)
            .map_err(|error| PluginError::BundleInstallFailed {
                message: error.to_string(),
                capability_error: None,
            })?;

        let mut instances: HashMap<String, PluginInstance> = HashMap::new();
        let mut load_error: Option<PluginError> = None;
        let sandbox_overrides = Self::collect_sandbox_overrides(request)?;

        for (index, manifest) in bundle.plugins.iter().enumerate() {
            let plugin_id = manifest.project.name.0.clone();
            let module_info = bundle.module_info_for(&plugin_id);
            let class = bundle
                .plugin_capability_classes
                .get(index)
                .copied()
                .unwrap_or(PluginCapabilityClass::Safe);
            let request = PluginLoadRequest {
                manifest,
                bundle_hash: bundle.bundle_hash.as_deref(),
                module_path: module_info.map(|info| info.module_path.as_path()),
                expected_module_digest: module_info
                    .and_then(|info| info.expected_digest.as_deref()),
                sandbox_constraint: Self::resolve_class_constraint(
                    class,
                    sandbox_profile,
                    sandbox_overrides,
                ),
            };
            match self.bridge.load(request) {
                Ok(instance) => {
                    instances.insert(plugin_id, instance);
                }
                Err(err) => {
                    record_registration_rollback(
                        &context,
                        Some(&plugin_id),
                        "load",
                        &err.to_string(),
                    );
                    load_error = Some(err);
                    break;
                }
            }
        }

        let mut state_guard = match self.state.lock() {
            Ok(state_guard) => state_guard,
            Err(error) => {
                drop(error);
                self.unload_pending_instances(instances);
                return Err(PluginError::InvocationFailed {
                    code: PluginInvokeErrorCode::InternalState,
                    message: "plugin runtime state lock is poisoned".to_string(),
                });
            }
        };
        if let Some(error) = load_error {
            for entry in pending {
                let plugin_id = entry.registration.plugin_id;
                state_guard
                    .entry(plugin_id.clone())
                    .or_insert_with(|| PluginRuntimeRecord {
                        state: PluginRuntimeState::Failed,
                        handle: PluginRuntimeHandle {
                            bundle_id: bundle.bundle_id.clone(),
                            plugin_id,
                        },
                        bundle_version: bundle.bundle_version.clone(),
                        integrity_status: integrity_status.clone(),
                        capabilities: Vec::new(),
                        instance: None,
                        install_route: context.route_context().clone(),
                    });
            }
            drop(state_guard);
            self.unload_pending_instances(instances);
            return Err(PluginError::BundleInstallFailed {
                message: error.to_string(),
                capability_error: None,
            });
        }
        if let Some(plugin_id) = pending
            .iter()
            .map(|entry| &entry.registration.plugin_id)
            .find(|plugin_id| {
                state_guard
                    .get(*plugin_id)
                    .is_some_and(|record| matches!(record.state, PluginRuntimeState::Loaded))
            })
        {
            drop(state_guard);
            self.unload_pending_instances(instances);
            return Err(PluginError::AlreadyLoaded {
                plugin_id: plugin_id.clone(),
            });
        }
        let plugins = match self.loader.publish_registrations(pending, Some(&context)) {
            Ok(plugins) => plugins,
            Err(error) => {
                drop(state_guard);
                self.unload_pending_instances(instances);
                let message = error.to_string();
                let capability_error = match error {
                    crate::runtime::plugin::PluginLoadError::CapabilityRegistration(error)
                    | crate::runtime::plugin::PluginLoadError::RegistrationConflict {
                        reason: error,
                        ..
                    } => Some(error),
                    _ => None,
                };
                return Err(PluginError::BundleInstallFailed {
                    message,
                    capability_error,
                });
            }
        };
        for plugin in &plugins {
            let instance = instances.remove(&plugin.plugin_id);
            let state = if instance.is_some() {
                PluginRuntimeState::Loaded
            } else {
                PluginRuntimeState::Unloaded
            };
            state_guard.insert(
                plugin.plugin_id.clone(),
                PluginRuntimeRecord {
                    state,
                    handle: PluginRuntimeHandle {
                        bundle_id: bundle.bundle_id.clone(),
                        plugin_id: plugin.plugin_id.clone(),
                    },
                    bundle_version: bundle.bundle_version.clone(),
                    integrity_status: integrity_status.clone(),
                    capabilities: plugin.capabilities.clone(),
                    instance,
                    install_route: context.route_context().clone(),
                },
            );
        }

        Ok(PluginBundleRegistration {
            bundle_id: bundle.bundle_id,
            bundle_version: bundle.bundle_version,
            plugins,
            integrity_status,
            signature_status,
        })
    }

    fn unload_pending_instances(&self, instances: HashMap<String, PluginInstance>) {
        for instance in instances.into_values() {
            let _ = self.bridge.unload(instance);
        }
    }

    pub(super) fn resolve_bundle_metadata_precedence(
        request: &PluginActionRequest,
        bundle: &PluginBundleManifest,
        loaded_artifacts: &BundleRuntimeArtifacts,
    ) -> Result<BundleResolutionSummary, PluginError> {
        let registry_metadata = Self::collect_registry_metadata_by_plugin_id(request)?;
        let route_context = Self::derive_action_route_context(request);
        let mut legacy_format = false;
        let mut runtime_artifacts = Vec::new();
        let mut assessments = Vec::new();
        let mut blocking_reasons = Vec::new();
        let requested = request
            .extensions
            .get("artifact_kind")
            .map(|kind| {
                serde_json::from_value::<PluginArtifactKind>(kind.clone()).map_err(|error| {
                    PluginError::PolicyViolation {
                        message: format!("plugin.artifact.invalid_kind: {error}"),
                    }
                })
            })
            .transpose()?;
        let preferred = requested.unwrap_or(PluginArtifactKind::Wasm);

        if request.extensions.contains_key("registry.remote_metadata")
            && !registry_metadata.iter().any(|(plugin_id, metadata)| {
                bundle.plugins.iter().any(|manifest| {
                    manifest.project.name.0 == *plugin_id
                        && metadata
                            .plugin_version
                            .as_ref()
                            .is_none_or(|version| manifest.project.version.0 == *version)
                })
            })
        {
            return Err(PluginError::VerificationFailed {
                message: "レジストリの配布情報とバンドルのプラグインIDまたは版が一致しません"
                    .into(),
            });
        }

        for manifest in &bundle.plugins {
            let plugin_id = manifest.project.name.0.as_str();
            let bundle_artifacts = loaded_artifacts
                .get(plugin_id)
                .map_or(&[][..], Vec::as_slice);
            let bundle_legacy_format = bundle
                .module_info_for(plugin_id)
                .map(|info| info.legacy_format)
                .unwrap_or(false);
            let resolution = resolve_runtime_artifact_precedence(
                bundle_artifacts,
                bundle_legacy_format,
                &manifest.plugin,
                registry_metadata.get(plugin_id),
            );

            let selected_source = resolution.source;
            let mut selected_artifacts = resolution.artifacts;
            if selected_source != PluginRuntimeArtifactSource::Bundle
                && !bundle_artifacts.is_empty()
                && !artifacts_match_for_bundle_diff(&selected_artifacts, bundle_artifacts)
            {
                return Err(PluginError::VerificationFailed {
                    message: format!(
                        "bundle metadata mismatch: plugin={plugin_id}, selected_source={}, bundle_source=bundle",
                        selected_source.as_str()
                    ),
                });
            }
            if route_context.route == crate::runtime::plugin::PluginInstallRoute::Registry
                && selected_source == PluginRuntimeArtifactSource::Registry
            {
                Self::enforce_registry_runtime_artifact_digest(
                    plugin_id,
                    &selected_artifacts,
                    bundle_artifacts,
                )?;
            } else {
                for (selected, checked) in selected_artifacts.iter_mut().zip(bundle_artifacts) {
                    if selected.digest.is_none() {
                        selected.digest.clone_from(&checked.digest);
                    }
                }
            }
            legacy_format |= resolution.legacy_format;
            let mut selected = false;
            let has_artifacts = !selected_artifacts.is_empty();
            let mut preferred_reasons = Vec::new();
            let mut found_preferred = false;
            for artifact in selected_artifacts {
                let kind = if artifact.kind.eq_ignore_ascii_case("native") {
                    PluginArtifactKind::Native
                } else {
                    PluginArtifactKind::Wasm
                };
                let mut reasons = artifact_blocking_reasons(request, &artifact, kind);
                if kind == PluginArtifactKind::Native
                    && (manifest.plugin.abi_version.as_deref()
                        != Some(reml_contracts::native_plugin::ABI_VERSION)
                        || manifest.plugin.entrypoints.is_empty()
                        || manifest.run.target.capabilities.is_empty())
                {
                    reasons.push("plugin.artifact.native_public_contract_required");
                }
                if kind == PluginArtifactKind::Native
                    && plugin_id == realtime_plugin::PLUGIN_ID
                    && !realtime_plugin::has_required_entrypoints(&manifest.plugin.entrypoints)
                {
                    reasons.push("plugin.artifact.realtime_timer_contract_required");
                }
                if kind == PluginArtifactKind::Native
                    && plugin_id == realtime_plugin::PLUGIN_ID
                    && realtime_plugin::declares_scheduler(&manifest.plugin.entrypoints)
                    && !ManifestCapabilities::from_manifest(manifest).is_ok_and(|required| {
                        crate::runtime::plugin_public_native::has_stable_realtime(&required)
                    })
                {
                    reasons.push("plugin.artifact.realtime_scheduler_capability_required");
                }
                if kind == PluginArtifactKind::Native
                    && !resource_plugin::has_required_entrypoints(
                        plugin_id,
                        &manifest.plugin.entrypoints,
                    )
                {
                    reasons.push("plugin.artifact.native_resource_contract_required");
                }
                if kind == PluginArtifactKind::Native
                    && plugin_id == resource_plugin::HARDWARE_ID
                    && artifact.target != resource_plugin::HARDWARE_TARGET
                {
                    reasons.push("plugin.artifact.native_resource_target_unsupported");
                }
                if kind == PluginArtifactKind::Native
                    && resource_plugin::required_capability(plugin_id).is_some_and(|required| {
                        !manifest
                            .run
                            .target
                            .capabilities
                            .iter()
                            .any(|entry| entry.id.0 == required)
                    })
                {
                    reasons.push("plugin.artifact.native_resource_capability_required");
                }
                let choose = preferred == kind && !selected && reasons.is_empty();
                if preferred == kind {
                    found_preferred = true;
                    preferred_reasons.extend(reasons.iter().copied());
                }
                if choose {
                    selected = true;
                    runtime_artifacts.push(artifact.clone());
                }
                let public_contract = kind == PluginArtifactKind::Native
                    || (crate::runtime::plugin::resolve_manifest_capability_class(manifest)
                        == PluginCapabilityClass::Safe
                        && artifact.capability_profile.as_deref() == Some("safe")
                        && manifest.plugin.abi_version.as_deref() == Some("reml.bytes.v1")
                        && !manifest.plugin.entrypoints.is_empty());
                assessments.push(ArtifactAssessment {
                    plugin_id: plugin_id.into(),
                    artifact,
                    selected: choose,
                    blocking_reasons: reasons,
                    public_contract,
                });
            }
            if !selected && (has_artifacts || requested.is_some()) {
                if !found_preferred {
                    preferred_reasons.push(match preferred {
                        PluginArtifactKind::Wasm => "plugin.artifact.wasm_missing",
                        PluginArtifactKind::Native => "plugin.artifact.native_missing",
                    });
                }
                preferred_reasons.sort_unstable();
                preferred_reasons.dedup();
                blocking_reasons.extend(
                    preferred_reasons
                        .into_iter()
                        .map(|reason| format!("{reason}: {plugin_id}")),
                );
            }
        }

        Ok(BundleResolutionSummary {
            legacy_format,
            runtime_artifacts,
            assessments,
            blocking_reasons,
        })
    }

    fn enforce_registry_runtime_artifact_digest(
        plugin_id: &str,
        artifacts: &[PluginRuntimeArtifact],
        checked_artifacts: &[PluginRuntimeArtifact],
    ) -> Result<(), PluginError> {
        if artifacts.len() != checked_artifacts.len() {
            return Err(PluginError::VerificationFailed {
                message: format!(
                    "registry metadata の成果物をバンドルで照合できません: plugin={plugin_id}"
                ),
            });
        }
        for (artifact, checked) in artifacts.iter().zip(checked_artifacts) {
            let Some(digest) = artifact.digest.as_deref() else {
                return Err(PluginError::VerificationFailed {
                    message: format!(
                        "registry metadata digest missing: plugin={plugin_id}, artifact={}",
                        artifact.path_or_uri
                    ),
                });
            };
            if checked.digest.as_deref() != Some(digest) {
                return Err(PluginError::VerificationFailed {
                    message: format!(
                        "registry metadata digest mismatch: plugin={plugin_id}, artifact={}, expected={digest}, actual={}",
                        artifact.path_or_uri, checked.digest.as_deref().unwrap_or("unknown")
                    ),
                });
            }
        }
        Ok(())
    }

    fn collect_registry_metadata_by_plugin_id(
        request: &crate::runtime::plugin_contract::PluginActionRequest,
    ) -> Result<HashMap<String, PluginMetadataSection>, PluginError> {
        let mut resolved = HashMap::new();
        let Some(value) = request.extensions.get("registry.plugin_metadata") else {
            return Ok(resolved);
        };

        let metadata_entries = Self::parse_registry_metadata_entries(value)?;
        for metadata in metadata_entries {
            if let Some(plugin_id) = metadata.plugin_id.as_ref() {
                resolved.insert(plugin_id.clone(), metadata);
            }
        }

        Ok(resolved)
    }

    fn parse_registry_metadata_entries(
        value: &Value,
    ) -> Result<Vec<PluginMetadataSection>, PluginError> {
        match value {
            Value::String(raw) => {
                let parsed: Value =
                    serde_json::from_str(raw).map_err(|error| PluginError::VerificationFailed {
                        message: format!("registry metadata JSON の解析に失敗しました: {error}"),
                    })?;
                Self::parse_registry_metadata_entries(&parsed)
            }
            Value::Array(entries) => entries
                .iter()
                .map(Self::parse_registry_metadata_entry)
                .collect(),
            Value::Object(object) => {
                if let Some(entries) = object.get("plugins").and_then(Value::as_array) {
                    entries
                        .iter()
                        .map(Self::parse_registry_metadata_entry)
                        .collect()
                } else if Self::looks_like_registry_metadata_payload(object) {
                    Ok(vec![Self::parse_registry_metadata_entry(value)?])
                } else {
                    let mut parsed = Vec::new();
                    for entry in object.values() {
                        parsed.push(Self::parse_registry_metadata_entry(entry)?);
                    }
                    Ok(parsed)
                }
            }
            _ => Err(PluginError::VerificationFailed {
                message:
                    "registry metadata は object / array / string のいずれかで指定してください"
                        .to_string(),
            }),
        }
    }

    fn parse_registry_metadata_entry(value: &Value) -> Result<PluginMetadataSection, PluginError> {
        parse_registry_plugin_metadata_value(value).map_err(|error| {
            PluginError::VerificationFailed {
                message: format!("registry metadata の変換に失敗しました: {error}"),
            }
        })
    }

    fn looks_like_registry_metadata_payload(object: &JsonMap<String, Value>) -> bool {
        object.contains_key("plugin")
            || object.contains_key("plugin_metadata")
            || object.contains_key("plugin_id")
            || object.contains_key("runtime_artifacts")
            || object.contains_key("module_path")
            || object.contains_key("name")
            || object.contains_key("version")
    }
}
