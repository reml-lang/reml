use crate::config::manifest::ManifestCapabilities;
use crate::runtime::bridge::RuntimeBridgeRegistry;
use crate::runtime::plugin::{PluginError, PluginInvokeErrorCode};

use super::plugin_bridge_base_lane::{
    stage_from_requirement, PluginExecutionBridge, PluginInstance, PluginInvokeRequest,
    PluginInvokeResponse, PluginLoadRequest,
};

#[cfg(reml_native_plugin_host)]
#[path = "plugin_native_runtime.rs"]
mod plugin_native_runtime;
#[cfg(reml_native_plugin_host)]
use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex},
};

/// Non-executing bridge for registering capability metadata during install and verify actions.
///
/// It never loads a dynamic library, so invocation always fails closed.
pub struct PluginMetadataBridge {
    registry: &'static RuntimeBridgeRegistry,
}

impl PluginMetadataBridge {
    pub fn new() -> Self {
        Self {
            registry: RuntimeBridgeRegistry::global(),
        }
    }
}

impl Default for PluginMetadataBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginExecutionBridge for PluginMetadataBridge {
    fn load(&self, request: PluginLoadRequest) -> Result<PluginInstance, PluginError> {
        request
            .sandbox_constraint
            .validate_for_plugin(&request.manifest.project.name.0)?;
        record_capability_probes(self.registry, request.manifest)?;
        Ok(PluginInstance {
            plugin_id: request.manifest.project.name.0.clone(),
        })
    }

    fn invoke(
        &self,
        _instance: &PluginInstance,
        _request: PluginInvokeRequest,
    ) -> Result<PluginInvokeResponse, PluginError> {
        Err(native_unsupported(
            "metadata bridge does not execute native plugin code",
        ))
    }

    fn unload(&self, _instance: PluginInstance) -> Result<(), PluginError> {
        Ok(())
    }
}

/// 呼び出し元が承認と発行元署名を検証した成果物の実行経路。
pub struct NativePluginExecutionBridge {
    #[cfg(reml_native_plugin_host)]
    instances: Mutex<HashMap<String, Arc<NativeSlot>>>,
}

#[cfg(reml_native_plugin_host)]
struct NativeSlot {
    state: Mutex<NativeSlotState>,
    drained: Condvar,
}

#[cfg(reml_native_plugin_host)]
struct NativeSlotState {
    instance: Option<Arc<plugin_native_runtime::Instance>>,
    active: usize,
}

#[cfg(reml_native_plugin_host)]
struct NativeCall<'a> {
    slot: &'a NativeSlot,
    instance: Option<Arc<plugin_native_runtime::Instance>>,
}

#[cfg(reml_native_plugin_host)]
impl NativeSlot {
    fn new(instance: plugin_native_runtime::Instance) -> Self {
        Self {
            state: Mutex::new(NativeSlotState {
                instance: Some(Arc::new(instance)),
                active: 0,
            }),
            drained: Condvar::new(),
        }
    }

    fn call(&self, plugin_id: &str) -> Result<NativeCall<'_>, PluginError> {
        let mut state = self.state.lock().map_err(|_| native_state_error())?;
        let instance = state
            .instance
            .clone()
            .ok_or_else(|| native_not_loaded(plugin_id))?;
        state.active += 1;
        Ok(NativeCall {
            slot: self,
            instance: Some(instance),
        })
    }

    fn close(&self, plugin_id: &str) -> Result<(), PluginError> {
        let mut state = self.state.lock().map_err(|_| native_state_error())?;
        let instance = state
            .instance
            .take()
            .ok_or_else(|| native_not_loaded(plugin_id))?;
        // 新規の呼び出しを拒否した上で、実行中のコールバックからの再入もロックで妨げない。
        while state.active != 0 {
            state = self.drained.wait(state).map_err(|_| native_state_error())?;
        }
        drop(state);
        Arc::try_unwrap(instance)
            .map_err(|_| native_state_error())?
            .close()
    }
}

#[cfg(reml_native_plugin_host)]
impl NativeCall<'_> {
    fn instance(&self) -> &plugin_native_runtime::Instance {
        self.instance.as_deref().expect("呼び出し中のインスタンス")
    }
}

#[cfg(reml_native_plugin_host)]
impl Drop for NativeCall<'_> {
    fn drop(&mut self) {
        drop(self.instance.take());
        let mut state = self
            .slot
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active -= 1;
        if state.active == 0 {
            self.slot.drained.notify_all();
        }
    }
}

impl NativePluginExecutionBridge {
    pub fn new() -> Self {
        Self {
            #[cfg(reml_native_plugin_host)]
            instances: Mutex::new(HashMap::new()),
        }
    }

    #[cfg(reml_native_plugin_host)]
    fn instance(&self, plugin_id: &str) -> Result<Arc<NativeSlot>, PluginError> {
        self.instances
            .lock()
            .map_err(|_| native_state_error())?
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| native_not_loaded(plugin_id))
    }

    #[cfg(reml_native_plugin_host)]
    pub(crate) fn with_timer_api<T>(
        &self,
        call: impl FnOnce(reml_contracts::realtime_plugin::TimerApiV1, *mut std::ffi::c_void) -> T,
    ) -> Result<T, PluginError> {
        let id = reml_contracts::realtime_plugin::PLUGIN_ID;
        let slot = self.instance(id)?;
        let native = slot.call(id)?;
        native.instance().with_timer_api(call)
    }

    #[cfg(reml_native_plugin_host)]
    pub(crate) fn with_scheduler_api<T>(
        &self,
        call: impl FnOnce(reml_contracts::realtime_plugin::SchedulerApiV1) -> T,
    ) -> Result<T, PluginError> {
        let id = reml_contracts::realtime_plugin::PLUGIN_ID;
        let slot = self.instance(id)?;
        let native = slot.call(id)?;
        Ok(call(native.instance().scheduler()?))
    }

    #[cfg(reml_native_plugin_host)]
    pub(crate) fn with_process_pipes<T>(
        &self,
        call: impl FnOnce(reml_contracts::resource_plugin::ProcessPipeApiV1) -> T,
    ) -> Result<T, PluginError> {
        let id = reml_contracts::resource_plugin::PROCESS_ID;
        let slot = self.instance(id)?;
        let native = slot.call(id)?;
        Ok(call(native.instance().process_pipes()?))
    }

    #[cfg(reml_native_plugin_host)]
    pub(crate) fn with_memory_mapping<T>(
        &self,
        call: impl FnOnce(reml_contracts::resource_plugin::MemoryMappingApiV1) -> T,
    ) -> Result<T, PluginError> {
        let id = reml_contracts::resource_plugin::MEMORY_ID;
        let slot = self.instance(id)?;
        let native = slot.call(id)?;
        Ok(call(native.instance().memory_mapping()?))
    }
}

impl Default for NativePluginExecutionBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginExecutionBridge for NativePluginExecutionBridge {
    fn load(&self, request: PluginLoadRequest) -> Result<PluginInstance, PluginError> {
        #[cfg(reml_native_plugin_host)]
        {
            use crate::capability::PluginCapabilityClass;
            use reml_contracts::native_plugin::ABI_VERSION;
            let plugin_id = &request.manifest.project.name.0;
            if request.manifest.plugin.abi_version.as_deref() != Some(ABI_VERSION) {
                return Err(native_unsupported("reml.native.v1 の宣言が必要です。"));
            }
            if request.sandbox_constraint.capability_class == PluginCapabilityClass::Safe
                || !request.sandbox_constraint.approval_token_present
                || !request.sandbox_constraint.audit_required_satisfied
            {
                return Err(PluginError::PolicyViolation {
                    message: "ネイティブ実行には明示の承認と監査情報が必要です。".into(),
                });
            }
            request.sandbox_constraint.validate_for_plugin(plugin_id)?;
            let path = request
                .module_path
                .ok_or_else(|| native_unsupported("ネイティブ成果物がありません。"))?;
            let digest = request
                .expected_module_digest
                .ok_or_else(|| native_unsupported("ネイティブ成果物のSHA-256がありません。"))?;
            let mut instances = self.instances.lock().map_err(|_| native_state_error())?;
            if instances.contains_key(plugin_id) {
                return Err(PluginError::AlreadyLoaded {
                    plugin_id: plugin_id.clone(),
                });
            }
            let instance = plugin_native_runtime::Instance::load(
                plugin_id,
                path,
                digest,
                &request.manifest.plugin.entrypoints,
            )?;
            instances.insert(plugin_id.clone(), Arc::new(NativeSlot::new(instance)));
            Ok(PluginInstance {
                plugin_id: plugin_id.clone(),
            })
        }
        #[cfg(not(reml_native_plugin_host))]
        {
            let _ = request;
            Err(native_unsupported(
                "この対象環境ではネイティブプラグインを実行できません。",
            ))
        }
    }

    fn invoke(
        &self,
        instance: &PluginInstance,
        request: PluginInvokeRequest,
    ) -> Result<PluginInvokeResponse, PluginError> {
        #[cfg(reml_native_plugin_host)]
        {
            let slot = self.instance(&instance.plugin_id)?;
            let native = slot.call(&instance.plugin_id)?;
            Ok(PluginInvokeResponse {
                payload: native.instance().invoke(request)?,
            })
        }
        #[cfg(not(reml_native_plugin_host))]
        {
            let _ = (instance, request);
            Err(native_unsupported(
                "この対象環境ではネイティブプラグインを実行できません。",
            ))
        }
    }

    fn unload(&self, instance: PluginInstance) -> Result<(), PluginError> {
        #[cfg(reml_native_plugin_host)]
        {
            // 同じIDの古いハンドルを別の状態に再接続しない。再起動は新しいbridgeで行う。
            self.instance(&instance.plugin_id)?
                .close(&instance.plugin_id)
        }
        #[cfg(not(reml_native_plugin_host))]
        {
            let _ = instance;
            Err(native_unsupported(
                "この対象環境ではネイティブプラグインを実行できません。",
            ))
        }
    }
}

#[cfg(reml_native_plugin_host)]
fn native_not_loaded(plugin_id: &str) -> PluginError {
    PluginError::NotLoaded {
        plugin_id: plugin_id.to_owned(),
    }
}

#[cfg(reml_native_plugin_host)]
fn native_state_error() -> PluginError {
    PluginError::InvocationFailed {
        code: PluginInvokeErrorCode::InternalState,
        message: "ネイティブプラグインの状態を読み取れません。".into(),
    }
}

/// Test double for compatibility tests of the legacy fixed dispatcher.
///
/// Reserved for tests. Production actions and public source routes must never use it.
#[doc(hidden)]
pub struct NativePluginTestBridge {
    metadata: PluginMetadataBridge,
}

impl NativePluginTestBridge {
    pub fn new() -> Self {
        Self {
            metadata: PluginMetadataBridge::new(),
        }
    }
}

impl Default for NativePluginTestBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginExecutionBridge for NativePluginTestBridge {
    fn load(&self, request: PluginLoadRequest) -> Result<PluginInstance, PluginError> {
        self.metadata.load(request)
    }

    fn invoke(
        &self,
        _instance: &PluginInstance,
        request: PluginInvokeRequest,
    ) -> Result<PluginInvokeResponse, PluginError> {
        match request.entrypoint.as_str() {
            "plugin.echo" => Ok(PluginInvokeResponse {
                payload: request.payload,
            }),
            "plugin.noop" => Ok(PluginInvokeResponse {
                payload: Vec::new(),
            }),
            "plugin.io_error" => Err(PluginError::Io {
                message: std::io::Error::other("native test bridge io error").to_string(),
            }),
            "plugin.fail" => Err(PluginError::VerificationFailed {
                message: "native test bridge verify failure".to_string(),
            }),
            other => Err(PluginError::InvocationFailed {
                code: PluginInvokeErrorCode::EntrypointNotAllowed,
                message: format!("unknown test entrypoint: {other}"),
            }),
        }
    }

    fn unload(&self, _instance: PluginInstance) -> Result<(), PluginError> {
        Ok(())
    }
}

fn record_capability_probes(
    registry: &RuntimeBridgeRegistry,
    manifest: &crate::config::manifest::Manifest,
) -> Result<(), PluginError> {
    let capabilities = ManifestCapabilities::from_manifest(manifest).map_err(|error| {
        PluginError::VerificationFailed {
            message: error.to_string(),
        }
    })?;
    for (capability_id, record) in capabilities.iter() {
        let actual = stage_from_requirement(record.stage);
        registry.record_stage_probe(capability_id.as_str(), record.stage, actual);
    }
    Ok(())
}

fn native_unsupported(message: impl Into<String>) -> PluginError {
    PluginError::InvocationFailed {
        code: PluginInvokeErrorCode::NativeUnsupported,
        message: message.into(),
    }
}
