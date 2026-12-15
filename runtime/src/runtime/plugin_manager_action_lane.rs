use crate::config::{
    ManifestCapabilities, PluginPolicyMode, PluginPolicyStage, ResolvedPluginPolicy,
};
use crate::runtime::{
    plugin::{
        record_action_phase_audit, IntegrityStatus, PluginError, PluginFailureClass,
        PluginInstallRoute, PluginInstallRouteContext, PluginLoadError, PluginRuntimeArtifact,
        SignatureRequirement, SignatureStatus,
    },
    plugin_contract::{
        PluginActionRequest, PluginDecision, PluginDryRunCheck, PluginDryRunResponse,
        PluginInstallResponse, PluginInstalledEntry, PluginResolvedRuntimeArtifact,
        PluginVerificationResult, PluginVerifyResponse,
    },
};

use super::PluginRuntimeManager;

#[derive(Debug, Clone, Copy)]
pub(super) struct ActionPolicyDecision {
    pub(super) resolved: ResolvedPluginPolicy,
    pub(super) verification_policy: crate::runtime::plugin::VerificationPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BundleResolutionSummary {
    pub(super) legacy_format: bool,
    pub(super) runtime_artifacts: Vec<PluginRuntimeArtifact>,
    pub(super) assessments: Vec<ArtifactAssessment>,
    pub(super) blocking_reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ArtifactAssessment {
    pub(super) plugin_id: String,
    pub(super) artifact: PluginRuntimeArtifact,
    pub(super) selected: bool,
    pub(super) blocking_reasons: Vec<&'static str>,
    pub(super) public_contract: bool,
}

impl PluginRuntimeManager {
    /// Performs plugin installation from a contract request.
    pub fn execute_install_action(
        &self,
        request: &PluginActionRequest,
    ) -> Result<PluginInstallResponse, PluginError> {
        Self::reject_legacy_module_path_action(request)?;
        let bundle_ref = Self::resolve_bundle_ref(request)?;
        let mut policy = match Self::resolve_action_policy(request) {
            Ok(policy) => policy,
            Err(error) => {
                let resolved = Self::fallback_resolved_policy(request);
                self.emit_action_phase_events(
                    request,
                    "error",
                    None,
                    Some(PluginFailureClass::from(&error)),
                    &resolved,
                    Some(request.legacy_module_path),
                );
                return Err(error);
            }
        };
        let permissive_expired =
            match Self::ensure_permissive_audit_fields(request, &policy.resolved) {
                Ok(permissive_expired) => permissive_expired,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        None,
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        if permissive_expired {
            policy.verification_policy = crate::runtime::plugin::VerificationPolicy::Strict;
            policy.resolved.policy = PluginPolicyMode::Strict;
        }
        if let Err(error) = self.enforce_bundle_route_mode(request, &policy.resolved) {
            self.emit_action_phase_events(
                request,
                "error",
                None,
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(request.legacy_module_path),
            );
            return Err(error);
        }
        let sandbox_profile =
            Self::resolve_sandbox_profile_for_request(request, permissive_expired);
        let (bundle, loaded_artifacts) = self
            .loader
            .load_bundle_for_action(bundle_ref)
            .map_err(PluginError::from)
            .inspect_err(|error| {
                self.emit_action_phase_events(
                    request,
                    "error",
                    None,
                    Some(PluginFailureClass::from(error)),
                    &policy.resolved,
                    Some(request.legacy_module_path),
                );
            })?;
        let resolved_metadata =
            match Self::resolve_bundle_metadata_precedence(request, &bundle, &loaded_artifacts) {
                Ok(resolved_metadata) => resolved_metadata,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        None,
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        let BundleResolutionSummary {
            legacy_format,
            runtime_artifacts,
            assessments,
            blocking_reasons,
        } = resolved_metadata;
        if !blocking_reasons.is_empty() {
            let verification = self.loader.verify_loaded_bundle(
                &bundle,
                policy.verification_policy,
                Self::signature_requirement(request, &policy.resolved),
            )?;
            self.emit_action_phase_events(
                request,
                "error",
                None,
                Some(PluginFailureClass::CompatibilityFailure),
                &policy.resolved,
                Some(legacy_format),
            );
            return Ok(PluginInstallResponse {
                decision: PluginDecision::Deny,
                source: Some(Self::action_source_label(request)),
                resolved_artifacts: vec![bundle_ref.to_string()],
                resolved_runtime_artifacts: Self::contract_runtime_artifacts(runtime_artifacts),
                audit_event_id: "plugin.install".into(),
                failure_class: Some(PluginFailureClass::CompatibilityFailure.as_str().into()),
                bundle_id: Some(verification.bundle_id),
                bundle_version: Some(verification.bundle_version),
                installed_plugins: Vec::new(),
                integrity_status: Some(Self::integrity_status_label(
                    &verification.integrity_status,
                )),
                signature_status: verification
                    .signature_status
                    .as_ref()
                    .map(Self::signature_status_label),
                audit_events: Self::action_audit_events(verification.signature_status.as_ref()),
                extensions: Self::artifact_assessment_extensions(
                    request,
                    legacy_format,
                    policy.resolved.stage,
                    &assessments,
                    &blocking_reasons,
                    verification.signature_status.as_ref(),
                ),
            });
        }
        if let Err(error) =
            Self::evaluate_bundle_class_constraints(&bundle, Some(request), sandbox_profile)
        {
            self.emit_action_phase_events(
                request,
                "error",
                None,
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(legacy_format),
            );
            return Err(error);
        }
        let registration = match self.load_bundle_and_attach_with_profile(
            bundle_ref,
            policy.verification_policy,
            sandbox_profile,
            Some(request),
            Some(Self::derive_action_route_context(request)),
            Self::signature_requirement(request, &policy.resolved),
        ) {
            Ok(registration) => registration,
            Err(error) => {
                self.emit_action_phase_events(
                    request,
                    "error",
                    None,
                    Some(PluginFailureClass::from(&error)),
                    &policy.resolved,
                    Some(legacy_format),
                );
                return Err(error);
            }
        };

        self.emit_action_phase_events(
            request,
            "success",
            None,
            None,
            &policy.resolved,
            Some(legacy_format),
        );

        let extensions = Self::artifact_assessment_extensions(
            request,
            legacy_format,
            policy.resolved.stage,
            &assessments,
            &blocking_reasons,
            registration.signature_status.as_ref(),
        );

        Ok(PluginInstallResponse {
            decision: PluginDecision::Allow,
            source: Some(Self::action_source_label(request)),
            resolved_artifacts: vec![bundle_ref.to_string()],
            resolved_runtime_artifacts: Self::contract_runtime_artifacts(runtime_artifacts),
            audit_event_id: "plugin.install".to_string(),
            failure_class: None,
            bundle_id: Some(registration.bundle_id),
            bundle_version: Some(registration.bundle_version),
            installed_plugins: registration
                .plugins
                .into_iter()
                .map(|plugin| PluginInstalledEntry {
                    plugin_id: plugin.plugin_id,
                    capabilities: plugin.capabilities,
                })
                .collect(),
            integrity_status: Some(Self::integrity_status_label(&registration.integrity_status)),
            signature_status: registration
                .signature_status
                .as_ref()
                .map(Self::signature_status_label),
            audit_events: Self::action_audit_events(registration.signature_status.as_ref()),
            extensions,
        })
    }

    /// Performs plugin verification from a contract request.
    pub fn execute_verify_action(
        &self,
        request: &PluginActionRequest,
    ) -> Result<PluginVerifyResponse, PluginError> {
        Self::reject_legacy_module_path_action(request)?;
        let bundle_ref = Self::resolve_bundle_ref(request)?;
        let mut policy = match Self::resolve_action_policy(request) {
            Ok(policy) => policy,
            Err(error) => {
                let resolved = Self::fallback_resolved_policy(request);
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(&error)),
                    &resolved,
                    Some(request.legacy_module_path),
                );
                return Err(error);
            }
        };
        let permissive_expired =
            match Self::ensure_permissive_audit_fields(request, &policy.resolved) {
                Ok(permissive_expired) => permissive_expired,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        Some("not_applicable"),
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        if permissive_expired {
            policy.verification_policy = crate::runtime::plugin::VerificationPolicy::Strict;
            policy.resolved.policy = PluginPolicyMode::Strict;
        }
        if let Err(error) = self.enforce_bundle_route_mode(request, &policy.resolved) {
            self.emit_action_phase_events(
                request,
                "error",
                Some("not_applicable"),
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(request.legacy_module_path),
            );
            return Err(error);
        }
        let sandbox_profile =
            Self::resolve_sandbox_profile_for_request(request, permissive_expired);
        let (bundle, loaded_artifacts) = self
            .loader
            .load_bundle_for_action(bundle_ref)
            .map_err(PluginError::from)
            .inspect_err(|error| {
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(error)),
                    &policy.resolved,
                    Some(request.legacy_module_path),
                );
            })?;
        let resolved_metadata =
            match Self::resolve_bundle_metadata_precedence(request, &bundle, &loaded_artifacts) {
                Ok(resolved_metadata) => resolved_metadata,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        Some("not_applicable"),
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        let BundleResolutionSummary {
            legacy_format,
            runtime_artifacts,
            assessments,
            blocking_reasons,
        } = resolved_metadata;
        if let Err(error) =
            Self::evaluate_bundle_class_constraints(&bundle, Some(request), sandbox_profile)
        {
            self.emit_action_phase_events(
                request,
                "error",
                Some("not_applicable"),
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(legacy_format),
            );
            return Err(error);
        }
        let verification = self
            .loader
            .verify_loaded_bundle(
                &bundle,
                policy.verification_policy,
                Self::signature_requirement(request, &policy.resolved),
            )
            .map_err(PluginError::from)
            .inspect_err(|error| {
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(error)),
                    &policy.resolved,
                    Some(legacy_format),
                );
            })?;
        let integrity_result = match verification.integrity_status {
            IntegrityStatus::Checked => PluginVerificationResult::Pass,
            IntegrityStatus::Skipped => PluginVerificationResult::Warn,
        };
        let denied = !blocking_reasons.is_empty();
        self.emit_action_phase_events(
            request,
            if denied { "error" } else { "success" },
            Some("not_applicable"),
            denied.then_some(PluginFailureClass::CompatibilityFailure),
            &policy.resolved,
            Some(legacy_format),
        );

        let extensions = Self::artifact_assessment_extensions(
            request,
            legacy_format,
            policy.resolved.stage,
            &assessments,
            &blocking_reasons,
            verification.signature_status.as_ref(),
        );

        Ok(PluginVerifyResponse {
            decision: if denied {
                PluginDecision::Deny
            } else {
                PluginDecision::Allow
            },
            source: Some(Self::action_source_label(request)),
            resolved_runtime_artifacts: Self::contract_runtime_artifacts(runtime_artifacts),
            integrity_result,
            signature_result: verification
                .signature_status
                .as_ref()
                .filter(|status| **status == SignatureStatus::Verified)
                .map_or(PluginVerificationResult::NotApplicable, |_| {
                    PluginVerificationResult::Pass
                }),
            capability_result: PluginVerificationResult::NotApplicable,
            sandbox_result: PluginVerificationResult::NotApplicable,
            failure_class: denied.then(|| PluginFailureClass::CompatibilityFailure.as_str().into()),
            bundle_id: Some(verification.bundle_id),
            bundle_version: Some(verification.bundle_version),
            integrity_status: Some(Self::integrity_status_label(&verification.integrity_status)),
            signature_status: verification
                .signature_status
                .as_ref()
                .map(Self::signature_status_label),
            bundle_hash: verification.bundle_hash,
            manifest_paths: verification.manifest_paths,
            audit_events: Self::action_audit_events(verification.signature_status.as_ref()),
            extensions,
        })
    }

    /// Performs a plugin dry run from a contract request.
    pub fn execute_dry_run_action(
        &self,
        request: &PluginActionRequest,
    ) -> Result<PluginDryRunResponse, PluginError> {
        Self::reject_legacy_module_path_action(request)?;
        let bundle_ref = Self::resolve_bundle_ref(request)?;
        let mut policy = match Self::resolve_action_policy(request) {
            Ok(policy) => policy,
            Err(error) => {
                let resolved = Self::fallback_resolved_policy(request);
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(&error)),
                    &resolved,
                    Some(request.legacy_module_path),
                );
                return Err(error);
            }
        };
        let permissive_expired =
            match Self::ensure_permissive_audit_fields(request, &policy.resolved) {
                Ok(permissive_expired) => permissive_expired,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        Some("not_applicable"),
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        if permissive_expired {
            policy.verification_policy = crate::runtime::plugin::VerificationPolicy::Strict;
            policy.resolved.policy = PluginPolicyMode::Strict;
        }
        if let Err(error) = self.enforce_bundle_route_mode(request, &policy.resolved) {
            self.emit_action_phase_events(
                request,
                "error",
                Some("not_applicable"),
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(request.legacy_module_path),
            );
            return Err(error);
        }
        let sandbox_profile =
            Self::resolve_sandbox_profile_for_request(request, permissive_expired);
        let (bundle, loaded_artifacts) = self
            .loader
            .load_bundle_for_action(bundle_ref)
            .map_err(PluginError::from)
            .inspect_err(|error| {
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(error)),
                    &policy.resolved,
                    Some(request.legacy_module_path),
                );
            })?;
        let resolved_metadata =
            match Self::resolve_bundle_metadata_precedence(request, &bundle, &loaded_artifacts) {
                Ok(resolved_metadata) => resolved_metadata,
                Err(error) => {
                    self.emit_action_phase_events(
                        request,
                        "error",
                        Some("not_applicable"),
                        Some(PluginFailureClass::from(&error)),
                        &policy.resolved,
                        Some(request.legacy_module_path),
                    );
                    return Err(error);
                }
            };
        let BundleResolutionSummary {
            legacy_format,
            runtime_artifacts,
            assessments,
            mut blocking_reasons,
        } = resolved_metadata;
        if let Err(error) =
            Self::evaluate_bundle_class_constraints(&bundle, Some(request), sandbox_profile)
        {
            self.emit_action_phase_events(
                request,
                "error",
                Some("not_applicable"),
                Some(PluginFailureClass::from(&error)),
                &policy.resolved,
                Some(legacy_format),
            );
            return Err(error);
        }

        let verification = self
            .loader
            .verify_loaded_bundle(
                &bundle,
                policy.verification_policy,
                Self::signature_requirement(request, &policy.resolved),
            )
            .map_err(PluginError::from)
            .inspect_err(|error| {
                self.emit_action_phase_events(
                    request,
                    "error",
                    Some("not_applicable"),
                    Some(PluginFailureClass::from(error)),
                    &policy.resolved,
                    Some(request.legacy_module_path),
                );
            })?;
        let mut warnings = Vec::new();
        let mut checks = Vec::new();

        match verification.integrity_status {
            IntegrityStatus::Checked => checks.push(PluginDryRunCheck {
                name: "verify_integrity".to_string(),
                passed: true,
                message: Some("bundle integrity checked".to_string()),
            }),
            IntegrityStatus::Skipped => {
                checks.push(PluginDryRunCheck {
                    name: "verify_integrity".to_string(),
                    passed: true,
                    message: Some("bundle integrity skipped (permissive)".to_string()),
                });
                warnings.push("integrity_check_skipped".to_string());
            }
        }
        if legacy_format {
            warnings.push(Self::LEGACY_MODULE_PATH_WARNING_CODE.to_string());
        }
        if let Some(status) = &verification.signature_status {
            checks.push(PluginDryRunCheck {
                name: "verify_signature".into(),
                passed: true,
                message: Some(Self::signature_status_label(status)),
            });
        }

        let mut planned_capabilities = serde_json::Map::new();
        for manifest in &bundle.plugins {
            let capabilities =
                ManifestCapabilities::from_manifest(manifest).map_err(PluginLoadError::from)?;
            planned_capabilities.insert(
                manifest.project.name.0.clone(),
                serde_json::json!(capabilities.ids()),
            );
            if matches!(
                self.state_of(&manifest.project.name.0),
                Some(super::PluginRuntimeState::Loaded)
            ) {
                blocking_reasons.push(format!("already_loaded:{}", manifest.project.name.0));
            }
        }

        let would_install = blocking_reasons.is_empty();
        self.emit_action_phase_events(
            request,
            if would_install { "success" } else { "error" },
            Some("not_applicable"),
            (!would_install).then_some(PluginFailureClass::CompatibilityFailure),
            &policy.resolved,
            Some(legacy_format),
        );
        let mut extensions = Self::artifact_assessment_extensions(
            request,
            legacy_format,
            policy.resolved.stage,
            &assessments,
            &blocking_reasons,
            verification.signature_status.as_ref(),
        );
        extensions.insert("planned_capabilities".into(), planned_capabilities.into());
        Ok(PluginDryRunResponse {
            decision: if would_install {
                PluginDecision::Allow
            } else {
                PluginDecision::Deny
            },
            source: Some(Self::action_source_label(request)),
            resolved_runtime_artifacts: Self::contract_runtime_artifacts(runtime_artifacts),
            would_install,
            blocking_reasons,
            warnings,
            failure_class: (!would_install)
                .then(|| PluginFailureClass::CompatibilityFailure.as_str().into()),
            action: Some(request.action),
            stage: Some(match policy.resolved.stage {
                PluginPolicyStage::Dev => crate::runtime::plugin_contract::PluginStage::Dev,
                PluginPolicyStage::Staging => crate::runtime::plugin_contract::PluginStage::Staging,
                PluginPolicyStage::Prod => crate::runtime::plugin_contract::PluginStage::Prod,
            }),
            checks,
            planned_plugins: bundle
                .plugins
                .iter()
                .map(|manifest| manifest.project.name.0.clone())
                .collect(),
            audit_events: Self::action_audit_events(verification.signature_status.as_ref()),
            extensions,
        })
    }

    fn reject_legacy_module_path_action(request: &PluginActionRequest) -> Result<(), PluginError> {
        if request.legacy_module_path {
            return Err(PluginError::PolicyViolation {
                message: "legacy_module_path は 2026-07-01 に互換受理を終了しました。runtime_artifacts[] を指定してください".to_string(),
            });
        }
        Ok(())
    }

    pub(super) fn resolve_bundle_ref(request: &PluginActionRequest) -> Result<&str, PluginError> {
        if let Some(bundle_ref) = request.bundle_ref.as_deref() {
            return Ok(bundle_ref);
        }
        if !request.plugin_ref.trim().is_empty() {
            return Ok(request.plugin_ref.as_str());
        }
        Err(PluginError::VerificationFailed {
            message: "plugin_ref または bundle_ref が必要です".to_string(),
        })
    }

    fn signature_status_label(status: &SignatureStatus) -> String {
        match status {
            SignatureStatus::Verified => "signature_verified".to_string(),
            SignatureStatus::Skipped => "skipped".to_string(),
            SignatureStatus::UnsignedDevelopment => "unsigned_development".to_string(),
        }
    }

    fn signature_requirement(
        request: &PluginActionRequest,
        policy: &ResolvedPluginPolicy,
    ) -> SignatureRequirement {
        if request
            .extensions
            .get("artifact_kind")
            .and_then(serde_json::Value::as_str)
            == Some("native")
        {
            return SignatureRequirement::Publisher;
        }
        if policy.stage == PluginPolicyStage::Dev
            && request.dev_mode
            && Self::derive_action_route_context(request).route == PluginInstallRoute::Bundle
        {
            SignatureRequirement::Development
        } else {
            SignatureRequirement::Publisher
        }
    }

    fn integrity_status_label(status: &IntegrityStatus) -> String {
        match status {
            IntegrityStatus::Checked => "integrity_checked".to_string(),
            IntegrityStatus::Skipped => "skipped".to_string(),
        }
    }

    fn action_audit_events(signature_status: Option<&SignatureStatus>) -> Vec<String> {
        let mut events = Self::ACTION_AUDIT_EVENTS
            .iter()
            .map(|event| (*event).to_string())
            .collect::<Vec<_>>();
        if matches!(signature_status, Some(SignatureStatus::Verified)) {
            events.push(crate::runtime::plugin::PLUGIN_AUDIT_EVENT_VERIFY_SIGNATURE.to_string());
        }
        events
    }

    fn emit_action_phase_events(
        &self,
        request: &PluginActionRequest,
        outcome: &str,
        register_api: Option<&str>,
        failure_class: Option<PluginFailureClass>,
        resolved_policy: &ResolvedPluginPolicy,
        legacy_format: Option<bool>,
    ) {
        let route_context = Self::derive_action_route_context(request);
        let plugin_ref = request.plugin_ref.as_str();
        for event_kind in Self::ACTION_AUDIT_EVENTS {
            let register_api_value =
                if event_kind == crate::runtime::plugin::PLUGIN_AUDIT_EVENT_REGISTER_API {
                    Some(register_api.unwrap_or("applicable"))
                } else {
                    None
                };
            record_action_phase_audit(
                event_kind,
                crate::runtime::plugin::ActionPhaseAuditContext {
                    action: request.action,
                    request_id: &request.request_id,
                    plugin_ref,
                    route_context: Some(&route_context),
                    outcome,
                    register_api: register_api_value,
                    failure_class,
                    resolved_stage: Some(resolved_policy.stage.as_str()),
                    resolved_stage_source: Some(resolved_policy.stage_source.as_str()),
                    resolved_policy: Some(resolved_policy.policy.as_str()),
                    resolved_policy_source: Some(resolved_policy.policy_source.as_str()),
                    legacy_format,
                },
            );
        }
    }

    fn legacy_format_extensions(legacy_format: bool) -> serde_json::Map<String, serde_json::Value> {
        let mut extensions = serde_json::Map::new();
        if legacy_format {
            extensions.insert("legacy_format".to_string(), serde_json::Value::Bool(true));
            extensions.insert(
                "warnings".to_string(),
                serde_json::Value::Array(vec![
                    serde_json::Value::String(Self::LEGACY_MODULE_PATH_WARNING_CODE.to_string()),
                    serde_json::Value::String(Self::LEGACY_MODULE_PATH_WARNING_MESSAGE.to_string()),
                ]),
            );
        }
        extensions
    }

    fn artifact_assessment_extensions(
        request: &PluginActionRequest,
        legacy_format: bool,
        stage: PluginPolicyStage,
        assessments: &[ArtifactAssessment],
        blocking_reasons: &[String],
        signature_status: Option<&SignatureStatus>,
    ) -> serde_json::Map<String, serde_json::Value> {
        let mut extensions = Self::legacy_format_extensions(legacy_format);
        let publisher_verified = signature_status == Some(&SignatureStatus::Verified);
        let registry =
            Self::derive_action_route_context(request).route == PluginInstallRoute::Registry;
        let artifacts: Vec<_> = assessments
            .iter()
            .map(|assessment| {
                let mut reasons = assessment.blocking_reasons.clone();
                if reasons.is_empty() && !assessment.public_contract {
                    reasons.push("plugin.artifact.public_wasm_contract_required");
                }
                if reasons.is_empty() && assessment.artifact.kind == "native" && !publisher_verified
                {
                    reasons.push("plugin.artifact.native_publisher_signature_required");
                }
                let executable = reasons.is_empty();
                serde_json::json!({
                    "plugin_id": assessment.plugin_id,
                    "artifact": assessment.artifact,
                    "selected": assessment.selected,
                    "publisher_signature": signature_status.map(Self::signature_status_label),
                    "executable": executable,
                    "distribution_eligible": registry && publisher_verified && executable,
                    "blocking_reasons": reasons,
                })
            })
            .collect();
        extensions.insert("artifact_assessments".into(), serde_json::json!(artifacts));
        extensions.insert("deployment_stage".into(), serde_json::json!(stage.as_str()));
        if !blocking_reasons.is_empty() {
            extensions.insert(
                "artifact_blocking_reasons".into(),
                serde_json::json!(blocking_reasons),
            );
        }
        extensions
    }

    fn action_source_label(request: &PluginActionRequest) -> String {
        Self::derive_action_route_context(request)
            .route_label()
            .to_string()
    }

    fn contract_runtime_artifacts(
        artifacts: Vec<PluginRuntimeArtifact>,
    ) -> Vec<PluginResolvedRuntimeArtifact> {
        artifacts
            .into_iter()
            .map(|artifact| PluginResolvedRuntimeArtifact {
                kind: artifact.kind,
                target: artifact.target,
                path_or_uri: artifact.path_or_uri,
                abi_version: artifact.abi_version,
                digest: artifact.digest,
                signature: artifact.signature,
                capability_profile: artifact.capability_profile,
                stage_requirement: artifact.stage_requirement,
            })
            .collect()
    }

    pub(super) fn derive_action_route_context(
        request: &PluginActionRequest,
    ) -> PluginInstallRouteContext {
        let route_override = request
            .extensions
            .get("install.route")
            .and_then(serde_json::Value::as_str);
        let locator_override = request
            .extensions
            .get("install.locator")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);

        match route_override {
            Some("registry") => {
                PluginInstallRouteContext::registry(locator_override.or_else(|| {
                    if request.plugin_ref.trim().is_empty() {
                        None
                    } else {
                        Some(request.plugin_ref.clone())
                    }
                }))
            }
            Some("bundle") => PluginInstallRouteContext::bundle(
                locator_override
                    .or_else(|| request.bundle_ref.clone())
                    .or_else(|| {
                        if request.plugin_ref.trim().is_empty() {
                            None
                        } else {
                            Some(request.plugin_ref.clone())
                        }
                    }),
            ),
            _ => {
                if let Some(bundle_ref) = request.bundle_ref.as_ref() {
                    PluginInstallRouteContext::bundle(Some(bundle_ref.clone()))
                } else if request.plugin_ref.starts_with("reml:") {
                    PluginInstallRouteContext::registry(Some(request.plugin_ref.clone()))
                } else {
                    PluginInstallRouteContext::bundle(if request.plugin_ref.trim().is_empty() {
                        None
                    } else {
                        Some(request.plugin_ref.clone())
                    })
                }
            }
        }
    }
}
