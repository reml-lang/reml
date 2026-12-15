use time::OffsetDateTime;

use crate::{
    capability::{PluginCapabilityClass, PluginSandboxProfile},
    config::{
        parse_plugin_policy_mode_value, parse_plugin_policy_stage_value,
        resolve_plugin_policy_from_env, resolve_plugin_policy_precedence, PluginPolicyMode,
        PluginPolicyResolutionInput, PluginPolicyStage, ResolvedPluginPolicy,
    },
    runtime::{
        plugin::{
            evaluate_sandbox, is_permissive_exception_expired, normalize_sandbox_constraint,
            record_action_phase_audit, ActionPhaseAuditContext, PluginBundleManifest, PluginError,
            PluginFailureClass, PluginSandboxOverrides, PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED,
            PLUGIN_AUDIT_EVENT_SIGNATURE_POLICY_VIOLATION,
        },
        plugin_audit_fields::PermissiveAuditFields,
        plugin_bridge::{
            PluginSandboxConstraint, PluginSandboxFileAccess, PluginSandboxNetworkAccess,
        },
        plugin_contract::{PluginActionRequest, PluginVerificationPolicyContract},
    },
};

use super::{plugin_manager_action_lane::ActionPolicyDecision, PluginRuntimeManager};

impl PluginRuntimeManager {
    pub(super) fn resolve_action_policy(
        request: &PluginActionRequest,
    ) -> Result<ActionPolicyDecision, PluginError> {
        let cli_stage = request.requested_stage.map(|stage| match stage {
            crate::runtime::plugin_contract::PluginStage::Dev => PluginPolicyStage::Dev,
            crate::runtime::plugin_contract::PluginStage::Staging => PluginPolicyStage::Staging,
            crate::runtime::plugin_contract::PluginStage::Prod => PluginPolicyStage::Prod,
        });
        let cli_policy = request.policy.map(|policy| match policy {
            PluginVerificationPolicyContract::Strict
            | PluginVerificationPolicyContract::Balanced => PluginPolicyMode::Strict,
            PluginVerificationPolicyContract::Permissive => PluginPolicyMode::Permissive,
        });
        let (env_stage, env_policy) = resolve_plugin_policy_from_env();
        let config_stage = request
            .extensions
            .get("config.stage")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_plugin_policy_stage_value);
        let config_policy = request
            .extensions
            .get("config.policy")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_plugin_policy_mode_value);
        let default_stage = match request.stage {
            crate::runtime::plugin_contract::PluginStage::Dev => PluginPolicyStage::Dev,
            crate::runtime::plugin_contract::PluginStage::Staging => PluginPolicyStage::Staging,
            crate::runtime::plugin_contract::PluginStage::Prod => PluginPolicyStage::Prod,
        };
        let default_policy = Self::fallback_resolved_policy(request).policy;

        let resolved = resolve_plugin_policy_precedence(PluginPolicyResolutionInput {
            cli_stage,
            config_stage,
            env_stage,
            default_stage,
            cli_policy,
            config_policy,
            env_policy,
            default_policy,
        });

        if Self::is_prod_permissive_combination(&resolved) {
            let route_context = Self::derive_action_route_context(request);
            record_action_phase_audit(
                PLUGIN_AUDIT_EVENT_SIGNATURE_POLICY_VIOLATION,
                ActionPhaseAuditContext {
                    action: request.action,
                    request_id: &request.request_id,
                    plugin_ref: request.plugin_ref.as_str(),
                    route_context: Some(&route_context),
                    outcome: "error",
                    register_api: None,
                    failure_class: Some(PluginFailureClass::PolicyViolation),
                    resolved_stage: Some(resolved.stage.as_str()),
                    resolved_stage_source: Some(resolved.stage_source.as_str()),
                    resolved_policy: Some(resolved.policy.as_str()),
                    resolved_policy_source: Some(resolved.policy_source.as_str()),
                    legacy_format: Some(request.legacy_module_path),
                },
            );
            return Err(PluginError::PolicyViolation {
                message: format!(
                    "prod + permissive は fail-closed です (stage_source={}, policy_source={})",
                    resolved.stage_source.as_str(),
                    resolved.policy_source.as_str()
                ),
            });
        }

        let verification_policy = match resolved.policy {
            PluginPolicyMode::Strict => crate::runtime::plugin::VerificationPolicy::Strict,
            PluginPolicyMode::Permissive => crate::runtime::plugin::VerificationPolicy::Permissive,
        };
        Ok(ActionPolicyDecision {
            resolved,
            verification_policy,
        })
    }

    pub(super) fn fallback_resolved_policy(request: &PluginActionRequest) -> ResolvedPluginPolicy {
        let stage = match request.stage {
            crate::runtime::plugin_contract::PluginStage::Dev => PluginPolicyStage::Dev,
            crate::runtime::plugin_contract::PluginStage::Staging => PluginPolicyStage::Staging,
            crate::runtime::plugin_contract::PluginStage::Prod => PluginPolicyStage::Prod,
        };
        let policy = match request.policy.unwrap_or(request.policy_profile) {
            PluginVerificationPolicyContract::Strict
            | PluginVerificationPolicyContract::Balanced => PluginPolicyMode::Strict,
            PluginVerificationPolicyContract::Permissive => PluginPolicyMode::Permissive,
        };
        ResolvedPluginPolicy {
            stage,
            stage_source: crate::config::PluginPolicySource::Cli,
            policy,
            policy_source: crate::config::PluginPolicySource::Cli,
        }
    }

    pub(super) fn enforce_bundle_route_mode(
        &self,
        request: &PluginActionRequest,
        resolved_policy: &ResolvedPluginPolicy,
    ) -> Result<(), PluginError> {
        let route_context = Self::derive_action_route_context(request);
        if route_context.route != crate::runtime::plugin::PluginInstallRoute::Bundle {
            return Ok(());
        }

        let rejection_message = if resolved_policy.stage == PluginPolicyStage::Prod {
            Some("bundle 直導線は prod で fail-closed 拒否されます".to_string())
        } else if resolved_policy.stage != PluginPolicyStage::Dev || !request.dev_mode {
            Some(
                "ローカル開発用バンドルには dev 環境で --dev と --bundle の指定が必要です"
                    .to_string(),
            )
        } else {
            None
        };
        let Some(message) = rejection_message else {
            return Ok(());
        };

        record_action_phase_audit(
            PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED,
            ActionPhaseAuditContext {
                action: request.action,
                request_id: &request.request_id,
                plugin_ref: request.plugin_ref.as_str(),
                route_context: Some(&route_context),
                outcome: "error",
                register_api: None,
                failure_class: Some(PluginFailureClass::PolicyViolation),
                resolved_stage: Some(resolved_policy.stage.as_str()),
                resolved_stage_source: Some(resolved_policy.stage_source.as_str()),
                resolved_policy: Some(resolved_policy.policy.as_str()),
                resolved_policy_source: Some(resolved_policy.policy_source.as_str()),
                legacy_format: Some(request.legacy_module_path),
            },
        );
        Err(PluginError::PolicyViolation { message })
    }

    pub(super) fn evaluate_bundle_class_constraints(
        bundle: &PluginBundleManifest,
        request: Option<&PluginActionRequest>,
        profile: PluginSandboxProfile,
    ) -> Result<(), PluginError> {
        let overrides = Self::collect_sandbox_overrides(request)?;
        for (index, manifest) in bundle.plugins.iter().enumerate() {
            let class = bundle
                .plugin_capability_classes
                .get(index)
                .copied()
                .unwrap_or(PluginCapabilityClass::Safe);
            Self::ensure_profile_not_below_class_minimum(class, profile, &manifest.project.name.0)?;
            let constraint = Self::resolve_class_constraint(class, profile, overrides);
            evaluate_sandbox(&manifest.project.name.0, constraint)?;
        }
        Ok(())
    }

    pub(super) fn resolve_class_constraint(
        class: PluginCapabilityClass,
        profile: PluginSandboxProfile,
        overrides: PluginSandboxOverrides,
    ) -> PluginSandboxConstraint {
        normalize_sandbox_constraint(class, profile, overrides, true)
    }

    fn minimum_profile_for_class(class: PluginCapabilityClass) -> PluginSandboxProfile {
        match class {
            PluginCapabilityClass::Safe => PluginSandboxProfile::Strict,
            PluginCapabilityClass::Privileged => PluginSandboxProfile::Balanced,
            PluginCapabilityClass::Unsafe => PluginSandboxProfile::Permissive,
        }
    }

    fn ensure_profile_not_below_class_minimum(
        class: PluginCapabilityClass,
        profile: PluginSandboxProfile,
        plugin_id: &str,
    ) -> Result<(), PluginError> {
        let minimum = Self::minimum_profile_for_class(class);
        if profile.strictness_rank() > minimum.strictness_rank() {
            return Err(PluginError::PolicyViolation {
                message: format!(
                    "plugin `{plugin_id}`: class `{}` では profile `{}` は許可されません（最低 `{}`）",
                    class.as_str(),
                    profile.as_str(),
                    minimum.as_str()
                ),
            });
        }
        Ok(())
    }

    fn sandbox_profile_from_contract(
        policy: PluginVerificationPolicyContract,
    ) -> PluginSandboxProfile {
        match policy {
            PluginVerificationPolicyContract::Strict => PluginSandboxProfile::Strict,
            PluginVerificationPolicyContract::Balanced => PluginSandboxProfile::Balanced,
            PluginVerificationPolicyContract::Permissive => PluginSandboxProfile::Permissive,
        }
    }

    pub(super) fn resolve_sandbox_profile_for_request(
        request: &PluginActionRequest,
        force_strict: bool,
    ) -> PluginSandboxProfile {
        if force_strict {
            return PluginSandboxProfile::Strict;
        }

        if let Some(policy) = request.policy {
            return Self::sandbox_profile_from_contract(policy);
        }

        let config_policy = request
            .extensions
            .get("config.policy")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_plugin_policy_mode_value);
        if let Some(policy) = config_policy {
            return match policy {
                PluginPolicyMode::Strict => PluginSandboxProfile::Strict,
                PluginPolicyMode::Permissive => PluginSandboxProfile::Permissive,
            };
        }

        let (_, env_policy) = resolve_plugin_policy_from_env();
        if let Some(policy) = env_policy {
            return match policy {
                PluginPolicyMode::Strict => PluginSandboxProfile::Strict,
                PluginPolicyMode::Permissive => PluginSandboxProfile::Permissive,
            };
        }

        Self::sandbox_profile_from_contract(request.policy_profile)
    }

    pub(super) fn collect_sandbox_overrides(
        request: Option<&PluginActionRequest>,
    ) -> Result<PluginSandboxOverrides, PluginError> {
        let mut overrides = PluginSandboxOverrides {
            network_access: None,
            file_access: None,
            memory_limit_mb: None,
            cpu_limit_millis: None,
            approval_token_present: false,
        };

        let Some(request) = request else {
            return Ok(overrides);
        };
        let extensions = &request.extensions;
        let sandbox_section = extensions
            .get("sandbox")
            .and_then(serde_json::Value::as_object);

        let network = extensions
            .get("sandbox.network_access")
            .or_else(|| sandbox_section.and_then(|sandbox| sandbox.get("network_access")))
            .and_then(serde_json::Value::as_str);
        if let Some(value) = network {
            overrides.network_access = Some(Self::parse_network_access(value)?);
        }

        let file = extensions
            .get("sandbox.file_access")
            .or_else(|| sandbox_section.and_then(|sandbox| sandbox.get("file_access")))
            .and_then(serde_json::Value::as_str);
        if let Some(value) = file {
            overrides.file_access = Some(Self::parse_file_access(value)?);
        }

        overrides.memory_limit_mb = Self::parse_u64_override(
            extensions,
            sandbox_section,
            "sandbox.memory_limit_mb",
            "memory_limit_mb",
        )?;
        overrides.cpu_limit_millis = Self::parse_u64_override(
            extensions,
            sandbox_section,
            "sandbox.cpu_limit_millis",
            "cpu_limit_millis",
        )?;
        overrides.approval_token_present = extensions
            .get("approval_token")
            .or_else(|| sandbox_section.and_then(|sandbox| sandbox.get("approval_token")))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|token| !token.trim().is_empty());
        Ok(overrides)
    }

    fn parse_u64_override(
        extensions: &serde_json::Map<String, serde_json::Value>,
        sandbox_section: Option<&serde_json::Map<String, serde_json::Value>>,
        flat_key: &str,
        nested_key: &str,
    ) -> Result<Option<u64>, PluginError> {
        let Some(value) = extensions
            .get(flat_key)
            .or_else(|| sandbox_section.and_then(|sandbox| sandbox.get(nested_key)))
        else {
            return Ok(None);
        };

        let Some(parsed) = value.as_u64() else {
            return Err(PluginError::PolicyViolation {
                message: format!("{flat_key} must be unsigned integer"),
            });
        };

        Ok(Some(parsed))
    }

    fn parse_network_access(value: &str) -> Result<PluginSandboxNetworkAccess, PluginError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(PluginSandboxNetworkAccess::None),
            "restricted" => Ok(PluginSandboxNetworkAccess::Restricted),
            "full" => Ok(PluginSandboxNetworkAccess::Full),
            other => Err(PluginError::PolicyViolation {
                message: format!("unknown sandbox.network_access `{other}`"),
            }),
        }
    }

    fn parse_file_access(value: &str) -> Result<PluginSandboxFileAccess, PluginError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(PluginSandboxFileAccess::None),
            "read_only_scoped" => Ok(PluginSandboxFileAccess::ReadOnlyScoped),
            "restricted" => Ok(PluginSandboxFileAccess::Restricted),
            "full" => Ok(PluginSandboxFileAccess::Full),
            other => Err(PluginError::PolicyViolation {
                message: format!("unknown sandbox.file_access `{other}`"),
            }),
        }
    }

    pub(super) fn ensure_permissive_audit_fields(
        request: &PluginActionRequest,
        resolved_policy: &ResolvedPluginPolicy,
    ) -> Result<bool, PluginError> {
        if resolved_policy.policy != PluginPolicyMode::Permissive {
            return Ok(false);
        }

        let metadata = Self::collect_permissive_audit_metadata(request);
        let validation = PermissiveAuditFields::validate_metadata(&metadata);
        if validation.is_ok() {
            let expires_at = metadata
                .get("expires_at")
                .and_then(serde_json::Value::as_str)
                .expect("expires_at should be non-empty string when validation succeeds");
            return is_permissive_exception_expired(expires_at, OffsetDateTime::now_utc());
        }

        let mut reasons = Vec::new();
        if !validation.missing.is_empty() {
            reasons.push(format!("不足: {}", validation.missing.join(", ")));
        }
        if !validation.invalid.is_empty() {
            reasons.push(format!("不正値: {}", validation.invalid.join(", ")));
        }

        Err(PluginError::PolicyViolation {
            message: format!(
                "permissive 監査必須項目が不足しています: {}",
                reasons.join(" / ")
            ),
        })
    }

    fn collect_permissive_audit_metadata(
        request: &PluginActionRequest,
    ) -> serde_json::Map<String, serde_json::Value> {
        let mut metadata = serde_json::Map::new();
        for key in PermissiveAuditFields::required_keys() {
            if let Some(value) = request.extensions.get(*key) {
                metadata.insert((*key).to_string(), value.clone());
            }
        }
        if let Some(serde_json::Value::Object(permissive_audit)) =
            request.extensions.get("permissive_audit")
        {
            for key in PermissiveAuditFields::required_keys() {
                if let Some(value) = permissive_audit.get(*key) {
                    metadata.insert((*key).to_string(), value.clone());
                }
            }
        }
        metadata
    }
}
