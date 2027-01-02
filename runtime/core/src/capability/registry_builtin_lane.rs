//! Registration, description, and enumeration for `CapabilityRegistry`.

use std::path::Path;

use super::*;

impl CapabilityRegistry {
    /// Returns the registry singleton.
    pub fn registry() -> &'static Self {
        let _test_guard = REGISTRY_TEST_LOCK.read().unwrap();
        Self::registry_without_test_lock()
    }

    /// Returns the singleton to a caller that already holds `REGISTRY_TEST_LOCK`.
    pub(super) fn registry_without_test_lock() -> &'static Self {
        if let Some(instance) = Self::try_get_cached(REGISTRY.read().unwrap()) {
            return instance;
        }
        let mut guard = REGISTRY.write().unwrap();
        if let Some(instance) = *guard {
            return instance;
        }
        let leaked: &'static CapabilityRegistry = Box::leak(Box::new(Self::new()));
        leaked.bootstrap_default_capabilities();
        *guard = Some(leaked);
        leaked
    }

    /// Retrieves a reference to the cached instance under the shared lock.
    fn try_get_cached(
        guard: RwLockReadGuard<'_, Option<&'static CapabilityRegistry>>,
    ) -> Option<&'static Self> {
        *guard
    }

    /// Creates an empty registry.
    pub(super) fn new() -> Self {
        Self {
            entries: RwLock::new(CapabilityEntries::default()),
            audit_history: RwLock::new(AuditHistory::default()),
        }
    }

    /// Registers the initial built-in capabilities.
    fn bootstrap_default_capabilities(&self) {
        for handle in builtin_capabilities() {
            let _ = self.register(handle);
        }
        self.bootstrap_plugin_manifests_from_env();
    }

    fn bootstrap_plugin_manifests_from_env(&self) {
        let Ok(paths) = std::env::var("REML_PLUGIN_MANIFEST_PATHS") else {
            return;
        };
        for path in std::env::split_paths(&paths) {
            let Ok(manifest) = load_manifest(&path) else {
                continue;
            };
            if !matches!(manifest.project.kind, ProjectKind::Plugin) {
                continue;
            }
            let Ok(capabilities) = ManifestCapabilities::from_manifest(&manifest) else {
                continue;
            };
            let capability_ids = capabilities.ids();
            let package = manifest.project.name.0.clone();
            let version = manifest.project.version.0.clone();
            let metadata =
                PluginCapabilityMetadata::new(package, Some(version), capability_ids.clone());
            for capability_id in capability_ids {
                let Some(record) = capabilities.get(&capability_id) else {
                    continue;
                };
                let stage = match record.stage {
                    StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => stage,
                };
                let effects = record
                    .declared_effects
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                let _ = self.register_plugin_capability(
                    &capability_id,
                    stage,
                    &effects,
                    metadata.clone(),
                    manifest.manifest_path().cloned().or(Some(path.clone())),
                );
            }
        }
    }

    /// Registers a capability.
    pub fn register(&self, handle: CapabilityHandle) -> Result<(), CapabilityError> {
        let descriptor = handle.descriptor().clone();
        let capability_id = descriptor.id.clone();
        let mut entries = self.entries.write().unwrap();
        if entries.entries.contains_key(&capability_id) {
            return Err(CapabilityError::already_registered(capability_id));
        }
        entries.ordered_keys.push(capability_id.clone());
        entries
            .entries
            .insert(capability_id, CapabilityEntry { descriptor, handle });
        Ok(())
    }

    /// 権限と定義を同じ書き込みロックで一括公開する。
    pub fn register_plugin_batch(
        &self,
        handles: Vec<CapabilityHandle>,
        definitions: Vec<PluginDefinition>,
    ) -> Result<(), CapabilityError> {
        let mut entries = self.entries.write().unwrap();
        let mut names = std::collections::BTreeSet::new();
        for handle in &handles {
            let id = &handle.descriptor().id;
            if entries.entries.contains_key(id) || !names.insert(id) {
                return Err(CapabilityError::already_registered(id.clone()));
            }
        }
        let mut definition_names = std::collections::HashSet::new();
        for definition in &definitions {
            let key = (
                definition.project_root.clone(),
                definition.kind,
                definition.name.clone(),
            );
            if entries.plugin_definitions.contains_key(&key) || !definition_names.insert(key) {
                return Err(CapabilityError::already_registered(format!(
                    "{}:{}",
                    definition.kind.as_str(),
                    definition.name,
                )));
            }
        }
        for handle in handles {
            let descriptor = handle.descriptor().clone();
            let id = descriptor.id.clone();
            entries.ordered_keys.push(id.clone());
            entries
                .entries
                .insert(id, CapabilityEntry { descriptor, handle });
        }
        for definition in definitions {
            entries.plugin_definitions.insert(
                (
                    definition.project_root.clone(),
                    definition.kind,
                    definition.name.clone(),
                ),
                definition,
            );
        }
        Ok(())
    }

    /// 公開済みの定義を取得する。
    pub fn plugin_definition(
        &self,
        project_root: &Path,
        kind: PluginDefinitionKind,
        name: &str,
    ) -> Option<PluginDefinition> {
        self.entries
            .read()
            .unwrap()
            .plugin_definitions
            .get(&(project_root.to_owned(), kind, name.to_owned()))
            .cloned()
    }

    /// Unregisters a capability.
    pub fn unregister(&self, capability: &str) -> Result<(), CapabilityError> {
        let mut entries = self.entries.write().unwrap();
        let capability_id = capability.to_string();
        if entries.entries.remove(&capability_id).is_none() {
            return Err(CapabilityError::not_registered(capability));
        }
        entries.ordered_keys.retain(|id| id != &capability_id);
        Ok(())
    }

    /// Registers a plugin capability.
    pub fn register_plugin_capability(
        &self,
        id: &str,
        stage: StageId,
        effects: &[&str],
        metadata: PluginCapabilityMetadata,
        manifest_path: Option<PathBuf>,
    ) -> Result<(), CapabilityError> {
        self.register(Self::prepare_plugin_capability(
            id,
            stage,
            effects,
            metadata,
            manifest_path,
        ))
    }

    /// 登録前に権限ハンドルを作る。公開は `register_plugin_batch` で実行する。
    pub fn prepare_plugin_capability(
        id: &str,
        stage: StageId,
        effects: &[&str],
        metadata: PluginCapabilityMetadata,
        manifest_path: Option<PathBuf>,
    ) -> CapabilityHandle {
        let provider = CapabilityProvider::Plugin {
            package: metadata.package.clone(),
            version: metadata.version.clone(),
        };
        let mut descriptor =
            CapabilityDescriptor::new(id, stage, effects.iter().copied(), provider);
        if let Some(path) = manifest_path {
            descriptor = descriptor.with_manifest_path(path);
        }
        CapabilityHandle::Plugin(PluginCapability::new(descriptor, metadata))
    }

    /// Retrieves a capability handle.
    pub fn get(&self, capability: &str) -> Result<CapabilityHandle, CapabilityError> {
        let entries = self.entries.read().unwrap();
        entries
            .entries
            .get(capability)
            .map(|entry| entry.handle.clone())
            .ok_or_else(|| CapabilityError::not_registered(capability))
    }

    /// Returns the capability descriptor.
    pub fn describe(&self, capability: &str) -> Result<CapabilityDescriptor, CapabilityError> {
        let entries = self.entries.read().unwrap();
        entries
            .entries
            .get(capability)
            .map(|entry| entry.descriptor.clone())
            .ok_or_else(|| CapabilityError::not_registered(capability))
    }

    /// Returns every capability descriptor in registration order.
    pub fn describe_all(&self) -> CapabilityDescriptorList {
        let entries = self.entries.read().unwrap();
        let descriptors = entries
            .ordered_keys
            .iter()
            .filter_map(|id| entries.entries.get(id))
            .map(|entry| entry.descriptor.clone())
            .collect();
        CapabilityDescriptorList::new(descriptors)
    }

    /// Returns every capability handle in registration order.
    pub fn handles_all(&self) -> Vec<CapabilityHandle> {
        let entries = self.entries.read().unwrap();
        entries
            .ordered_keys
            .iter()
            .filter_map(|id| entries.entries.get(id))
            .map(|entry| entry.handle.clone())
            .collect()
    }
}
