//! Capability verification, contract checks, and audit integration for `CapabilityRegistry`.

use super::*;

impl CapabilityRegistry {
    /// Checks that contract requirements match capability definitions in the manifest.
    fn ensure_manifest_alignment(
        &self,
        requirement: &CapabilityRequirement,
        descriptor: &CapabilityDescriptor,
        manifest: &ManifestCapabilities,
        manifest_path: Option<&PathBuf>,
    ) -> Result<(), CapabilityError> {
        let manifest_entry = match manifest.get(&requirement.id) {
            Some(entry) => entry,
            None => {
                let error = CapabilityError::contract_violation(
                    requirement.id.clone(),
                    manifest_path.cloned(),
                    requirement.source_span.clone(),
                    Some(descriptor.clone()),
                    format!(
                        "manifest entry for capability '{}' is missing",
                        requirement.id
                    ),
                );
                self.record_capability_check(
                    &requirement.id,
                    requirement.stage,
                    Some(descriptor.stage()),
                    Some(descriptor),
                    &requirement.declared_effects,
                    Err(&error),
                );
                return Err(error);
            }
        };

        if manifest_entry.stage != requirement.stage {
            let message = format!(
                "manifest stage {} does not match contract stage {} for '{}'",
                manifest_entry.stage, requirement.stage, requirement.id
            );
            let error = CapabilityError::contract_violation(
                requirement.id.clone(),
                manifest_path.cloned(),
                requirement.source_span.clone(),
                Some(descriptor.clone()),
                message,
            );
            self.record_capability_check(
                &requirement.id,
                requirement.stage,
                Some(descriptor.stage()),
                Some(descriptor),
                &requirement.declared_effects,
                Err(&error),
            );
            return Err(error);
        }

        let required_effects: HashSet<_> = requirement.declared_effects.iter().cloned().collect();
        let manifest_effects: HashSet<_> =
            manifest_entry.declared_effects.iter().cloned().collect();
        if required_effects != manifest_effects {
            let missing: Vec<_> = required_effects
                .difference(&manifest_effects)
                .cloned()
                .collect();
            let extra: Vec<_> = manifest_effects
                .difference(&required_effects)
                .cloned()
                .collect();
            let message = format!(
                "declared_effects mismatch for '{}': missing {:?}, unexpected {:?}",
                requirement.id, missing, extra
            );
            let error = CapabilityError::contract_violation(
                requirement.id.clone(),
                manifest_path.cloned(),
                requirement.source_span.clone(),
                Some(descriptor.clone()),
                message,
            );
            self.record_capability_check(
                &requirement.id,
                requirement.stage,
                Some(descriptor.stage()),
                Some(descriptor),
                &requirement.declared_effects,
                Err(&error),
            );
            return Err(error);
        }

        if manifest_entry.source_span != requirement.source_span {
            let message = format!(
                "source span mismatch for '{}': manifest={:?}, contract={:?}",
                requirement.id, manifest_entry.source_span, requirement.source_span
            );
            let error = CapabilityError::contract_violation(
                requirement.id.clone(),
                manifest_path.cloned(),
                requirement.source_span.clone(),
                Some(descriptor.clone()),
                message,
            );
            self.record_capability_check(
                &requirement.id,
                requirement.stage,
                Some(descriptor.stage()),
                Some(descriptor),
                &requirement.declared_effects,
                Err(&error),
            );
            return Err(error);
        }

        Ok(())
    }

    /// Retrieves the handle and validates its stage and effect scope.
    pub fn verify_capability(
        &self,
        capability: &str,
        requirement: StageRequirement,
        required_effects: &[String],
    ) -> Result<CapabilityHandle, CapabilityError> {
        let (handle, descriptor) = {
            let entries = self.entries.read().unwrap();
            match entries.entries.get(capability) {
                Some(entry) => (entry.handle.clone(), entry.descriptor.clone()),
                None => {
                    let error = CapabilityError::not_registered(capability);
                    self.record_capability_check(
                        capability,
                        requirement,
                        None,
                        None,
                        required_effects,
                        Err(&error),
                    );
                    return Err(error);
                }
            }
        };
        let actual_stage = descriptor.stage();
        if !requirement.matches(actual_stage) {
            let error = CapabilityError::stage_violation(
                capability,
                requirement,
                actual_stage,
                Some(descriptor.clone()),
            );
            self.record_capability_check(
                capability,
                requirement,
                Some(actual_stage),
                Some(&descriptor),
                required_effects,
                Err(&error),
            );
            return Err(error);
        }
        if let Some(mismatch) =
            missing_effects(required_effects, descriptor.effect_scope().iter().cloned())
        {
            let error = CapabilityError::effect_scope_mismatch(
                capability,
                requirement,
                actual_stage,
                Some(descriptor.clone()),
                required_effects.to_vec(),
                mismatch,
            );
            self.record_capability_check(
                capability,
                requirement,
                Some(actual_stage),
                Some(&descriptor),
                required_effects,
                Err(&error),
            );
            return Err(error);
        }
        self.record_capability_check(
            capability,
            requirement,
            Some(actual_stage),
            Some(&descriptor),
            required_effects,
            Ok(()),
        );
        self.update_last_verified_at(capability);
        Ok(handle)
    }

    /// Checks only the capability's stage.
    pub fn verify_capability_stage(
        &self,
        capability: &str,
        requirement: StageRequirement,
        required_effects: &[String],
    ) -> Result<StageId, CapabilityError> {
        self.verify_capability(capability, requirement, required_effects)
            .map(|handle| handle.descriptor().stage())
    }

    /// Verifies capability requirement sets shared by execution plans, DSLs, and manifests.
    pub fn verify_requirement_set(
        &self,
        contract: CapabilityRequirementSet,
    ) -> Result<(), CapabilityError> {
        let manifest_bundle = if let Some(path) = contract.manifest_path.as_ref() {
            let manifest_caps = ManifestCapabilities::load(path).map_err(|source| {
                CapabilityError::manifest_load_failure(Some(path.clone()), source)
            })?;
            Some((path.clone(), manifest_caps))
        } else {
            None
        };

        for requirement in contract.requirements {
            let handle = self.verify_capability(
                &requirement.id,
                requirement.stage,
                &requirement.declared_effects,
            )?;
            if let Some((manifest_path, manifest_caps)) = &manifest_bundle {
                self.ensure_manifest_alignment(
                    &requirement,
                    handle.descriptor(),
                    manifest_caps,
                    Some(manifest_path),
                )?;
            }
        }
        Ok(())
    }

    #[allow(dead_code)]
    /// Retrieves a descriptor by ID for internal use.
    fn descriptor_for(&self, capability: &str) -> Option<CapabilityDescriptor> {
        let entries = self.entries.read().unwrap();
        entries
            .entries
            .get(capability)
            .map(|entry| entry.descriptor.clone())
    }

    /// Records capability verification as an audit event.
    fn record_capability_check(
        &self,
        capability: &str,
        requirement: StageRequirement,
        actual_stage: Option<StageId>,
        descriptor: Option<&CapabilityDescriptor>,
        required_effects: &[String],
        outcome: Result<(), &CapabilityError>,
    ) {
        let mut metadata = JsonMap::new();
        metadata.insert(
            "schema.version".into(),
            Value::String(CAPABILITY_SCHEMA_VERSION.into()),
        );
        metadata.insert(
            "event.kind".into(),
            Value::String(AuditEventKind::CapabilityCheck.as_str().into_owned()),
        );
        metadata.insert(
            "event.domain".into(),
            Value::String("runtime.capability".into()),
        );
        metadata.insert(
            "capability.id".into(),
            Value::String(capability.to_string()),
        );
        metadata.insert(
            "capability.ids".into(),
            Value::Array(vec![Value::String(capability.to_string())]),
        );
        metadata.insert(
            "effect.capability".into(),
            Value::String(capability.to_string()),
        );
        metadata.insert(
            "effect.stage.required".into(),
            Value::String(stage_requirement_label(requirement)),
        );
        metadata.insert(
            "effect.stage.actual".into(),
            Value::String(
                actual_stage
                    .map(|stage| stage.as_str().to_string())
                    .unwrap_or_else(|| "unknown".into()),
            ),
        );
        let required_caps = Value::Array(vec![Value::String(capability.to_string())]);
        metadata.insert("effect.required_capabilities".into(), required_caps.clone());
        metadata.insert("effect.stage.required_capabilities".into(), required_caps);
        let actual_caps = Value::Array(
            actual_stage
                .into_iter()
                .map(|_| Value::String(capability.to_string()))
                .collect(),
        );
        metadata.insert("effect.actual_capabilities".into(), actual_caps.clone());
        metadata.insert("effect.stage.actual_capabilities".into(), actual_caps);
        if !required_effects.is_empty() {
            metadata.insert(
                "effect.required_effects".into(),
                Value::Array(
                    required_effects
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
        }
        if let Some(desc) = descriptor {
            metadata.insert(
                "effect.capability_descriptor".into(),
                serde_json::to_value(desc).unwrap_or(Value::Null),
            );
            let provider = &desc.metadata().provider;
            metadata.insert(
                "capability.provider".into(),
                Value::String(format_provider(provider)),
            );
            metadata.insert(
                "capability.provider.kind".into(),
                Value::String(provider_kind(provider).into()),
            );
            if let Some(path) = desc.metadata().manifest_path.as_ref() {
                metadata.insert(
                    "effect.manifest_path".into(),
                    Value::String(path.display().to_string()),
                );
            }
            if let CapabilityProvider::Plugin { package, version } = provider {
                metadata.insert("plugin.package".into(), Value::String(package.clone()));
                if let Some(version) = version {
                    metadata.insert("plugin.version".into(), Value::String(version.clone()));
                }
            }
            if !desc.effect_scope().is_empty() {
                metadata.insert(
                    "effect.actual_effects".into(),
                    Value::Array(
                        desc.effect_scope()
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
        }
        match outcome {
            Ok(()) => {
                metadata.insert("capability.result".into(), Value::String("success".into()));
            }
            Err(error) => {
                metadata.insert("capability.result".into(), Value::String("error".into()));
                metadata.insert(
                    "capability.error.code".into(),
                    Value::String(error.code().into()),
                );
                metadata.insert(
                    "capability.error.message".into(),
                    Value::String(error.detail().into()),
                );
                if let CapabilityError::EffectScopeMismatch {
                    missing_effects, ..
                } = error
                {
                    if !missing_effects.is_empty() {
                        metadata.insert(
                            "effect.missing_effects".into(),
                            Value::Array(
                                missing_effects.iter().cloned().map(Value::String).collect(),
                            ),
                        );
                    }
                }
                if let CapabilityError::ContractViolation {
                    manifest_path,
                    source_span,
                    ..
                } = error
                {
                    if let Some(path) = manifest_path {
                        metadata.insert(
                            "config.manifest.path".into(),
                            Value::String(path.display().to_string()),
                        );
                    }
                    if let Some(span) = source_span {
                        metadata.insert(
                            "config.manifest.span.start".into(),
                            Value::Number(Number::from(span.start)),
                        );
                        metadata.insert(
                            "config.manifest.span.end".into(),
                            Value::Number(Number::from(span.end)),
                        );
                    }
                }
            }
        }
        let timestamp = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some(capability.to_string()));
        self.record_capability_audit_event(AuditEvent::new(timestamp, envelope));
    }

    /// Updates the capability metadata with its most recent verification time.
    fn update_last_verified_at(&self, capability: &str) {
        let mut entries = self.entries.write().unwrap();
        if let Some(entry) = entries.entries.get_mut(capability) {
            entry.descriptor.metadata_mut().last_verified_at = Some(now_capability_timestamp());
        }
    }
}
