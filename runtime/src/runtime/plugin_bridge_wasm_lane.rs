use crate::config::manifest::ManifestCapabilities;
use crate::runtime::bridge::{BridgeMetadata, RuntimeBridgeRegistry};
use crate::runtime::plugin::{PluginError, PluginInvokeErrorCode};

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use wasmtime::{
    Config, Engine, ExternType, Instance, Module, Store, StoreLimits, StoreLimitsBuilder, Trap,
};

use super::plugin_bridge_base_lane::{
    stage_from_requirement, PluginExecutionBridge, PluginInstance, PluginInvokeRequest,
    PluginInvokeResponse, PluginLoadRequest,
};

/// Bridge for Wasm execution.
///
/// Loads and invokes Wasm modules and keeps their metadata.
pub struct PluginWasmBridge {
    registry: &'static RuntimeBridgeRegistry,
    engine: Result<Engine, String>,
    modules: Mutex<HashMap<String, WasmModuleRecord>>,
}

const PLUGIN_BYTES_ABI: &str = "reml.bytes.v1";
const PLUGIN_BYTES_ABI_VERSION: i32 = 1;
const PLUGIN_BYTES_ABI_VERSION_EXPORT: &str = "reml_plugin_abi_version";
const MAX_WASM_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;
const MAX_WASM_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_WASM_MEMORY_BYTES: usize = 64 * 1024 * 1024;
const MAX_WASM_MEMORY_BYTES: usize = 256 * 1024 * 1024;
const DEFAULT_CPU_LIMIT_MILLIS: u64 = 1_000;
const MAX_CPU_LIMIT_MILLIS: u64 = 60_000;
const FUEL_PER_MILLISECOND: u64 = 100_000;

impl PluginWasmBridge {
    /// Creates a new bridge.
    pub fn new() -> Self {
        let mut config = Config::new();
        config.consume_fuel(true);
        Self {
            registry: RuntimeBridgeRegistry::global(),
            engine: Engine::new(&config).map_err(|error| error.to_string()),
            modules: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for PluginWasmBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginExecutionBridge for PluginWasmBridge {
    fn load(&self, request: PluginLoadRequest) -> Result<PluginInstance, PluginError> {
        request
            .sandbox_constraint
            .validate_for_plugin(&request.manifest.project.name.0)?;
        let module_path = request
            .module_path
            .ok_or_else(|| PluginError::VerificationFailed {
                message: "wasm module path is missing".to_string(),
            })?;

        let module_bytes = fs::read(module_path).map_err(|err| PluginError::Io {
            message: err.to_string(),
        })?;
        let module_hash = compute_module_hash(&module_bytes);
        verify_expected_module_digest(request.expected_module_digest, &module_hash)?;
        let engine = self.engine.as_ref().map_err(|message| {
            invoke_error(
                PluginInvokeErrorCode::InternalState,
                format!("wasm engine initialization failed: {message}"),
            )
        })?;
        let module =
            Module::new(engine, &module_bytes).map_err(|err| PluginError::VerificationFailed {
                message: err.to_string(),
            })?;

        let allowed_entrypoints = request
            .manifest
            .plugin
            .entrypoints
            .iter()
            .cloned()
            .collect::<HashSet<_>>();
        if !allowed_entrypoints.is_empty()
            && request.manifest.plugin.abi_version.as_deref() != Some(PLUGIN_BYTES_ABI)
        {
            return Err(invoke_error(
                PluginInvokeErrorCode::AbiMismatch,
                format!(
                    "manifest plugin.abi_version must be `{PLUGIN_BYTES_ABI}` when entrypoints are declared"
                ),
            ));
        }
        validate_declared_exports(&module, &allowed_entrypoints)?;

        let memory_limit_bytes = resolve_memory_limit(request.sandbox_constraint.memory_limit_mb)?;
        let fuel_limit = resolve_fuel_limit(request.sandbox_constraint.cpu_limit_millis)?;

        let capabilities =
            ManifestCapabilities::from_manifest(request.manifest).map_err(|err| {
                PluginError::VerificationFailed {
                    message: err.to_string(),
                }
            })?;
        let bundle_hash = request.bundle_hash.map(str::to_string);
        for (capability_id, record) in capabilities.iter() {
            let actual = stage_from_requirement(record.stage);
            self.registry.record_stage_probe_with_metadata(
                capability_id.as_str(),
                record.stage,
                actual,
                BridgeMetadata::wasm(bundle_hash.clone(), Some(module_hash.clone())),
            );
        }

        let plugin_id = request.manifest.project.name.0.clone();
        let mut guard = self.modules.lock().map_err(|_| {
            invoke_error(
                PluginInvokeErrorCode::InternalState,
                "plugin module registry lock is poisoned",
            )
        })?;
        guard.insert(
            plugin_id.clone(),
            WasmModuleRecord {
                module,
                module_path: module_path.to_path_buf(),
                module_hash,
                bundle_hash,
                allowed_entrypoints,
                memory_limit_bytes,
                fuel_limit,
            },
        );

        Ok(PluginInstance { plugin_id })
    }

    fn invoke(
        &self,
        instance: &PluginInstance,
        request: PluginInvokeRequest,
    ) -> Result<PluginInvokeResponse, PluginError> {
        let module = {
            let guard = self.modules.lock().map_err(|_| {
                invoke_error(
                    PluginInvokeErrorCode::InternalState,
                    "plugin module registry lock is poisoned",
                )
            })?;
            guard
                .get(&instance.plugin_id)
                .cloned()
                .ok_or_else(|| PluginError::NotLoaded {
                    plugin_id: instance.plugin_id.clone(),
                })?
        };

        if !module.allowed_entrypoints.contains(&request.entrypoint) {
            return Err(invoke_error(
                PluginInvokeErrorCode::EntrypointNotAllowed,
                format!(
                    "entrypoint `{}` is not declared in plugin.entrypoints",
                    request.entrypoint
                ),
            ));
        }
        if request.payload.len() > MAX_WASM_PAYLOAD_BYTES {
            return Err(invoke_error(
                PluginInvokeErrorCode::PayloadTooLarge,
                format!(
                    "payload is {} bytes; maximum is {MAX_WASM_PAYLOAD_BYTES}",
                    request.payload.len()
                ),
            ));
        }
        let payload_len = i32::try_from(request.payload.len()).map_err(|_| {
            invoke_error(
                PluginInvokeErrorCode::PayloadTooLarge,
                "payload length cannot be represented by the byte ABI",
            )
        })?;

        let limits = StoreLimitsBuilder::new()
            .memory_size(module.memory_limit_bytes)
            .instances(1)
            .memories(1)
            .tables(1)
            .build();
        let mut store = Store::new(module.module.engine(), WasmStoreState { limits });
        store.limiter(|state| &mut state.limits);
        store.add_fuel(module.fuel_limit).map_err(|err| {
            invoke_error(
                PluginInvokeErrorCode::InternalState,
                format!("failed to configure wasm fuel: {err}"),
            )
        })?;
        let instance = Instance::new(&mut store, &module.module, &[]).map_err(|err| {
            invoke_error(
                PluginInvokeErrorCode::ResourceExhausted,
                format!("wasm instantiation failed under resource limits: {err}"),
            )
        })?;
        let memory = instance.get_memory(&mut store, "memory").ok_or_else(|| {
            invoke_error(
                PluginInvokeErrorCode::MissingExport,
                "wasm memory export not found",
            )
        })?;

        memory
            .write(&mut store, 0, &request.payload)
            .map_err(|err| {
                invoke_error(
                    PluginInvokeErrorCode::MemoryOutOfBounds,
                    format!("payload write is outside guest memory: {err}"),
                )
            })?;

        let abi_version = instance
            .get_typed_func::<(), i32>(&mut store, PLUGIN_BYTES_ABI_VERSION_EXPORT)
            .map_err(|err| {
                invoke_error(
                    PluginInvokeErrorCode::AbiMismatch,
                    format!("missing or invalid `{PLUGIN_BYTES_ABI_VERSION_EXPORT}` export: {err}"),
                )
            })?
            .call(&mut store, ())
            .map_err(|err| {
                let code = if err.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
                    PluginInvokeErrorCode::ResourceExhausted
                } else {
                    PluginInvokeErrorCode::Trap
                };
                invoke_error(code, format!("{err:#}"))
            })?;
        if abi_version != PLUGIN_BYTES_ABI_VERSION {
            return Err(invoke_error(
                PluginInvokeErrorCode::AbiMismatch,
                format!(
                    "guest ABI version is {abi_version}; host requires {PLUGIN_BYTES_ABI_VERSION}"
                ),
            ));
        }

        let func = instance
            .get_func(&mut store, request.entrypoint.as_str())
            .ok_or_else(|| {
                invoke_error(
                    PluginInvokeErrorCode::MissingExport,
                    format!(
                        "declared entrypoint export is missing: {}",
                        request.entrypoint
                    ),
                )
            })?;
        let typed = func.typed::<(i32, i32), i32>(&store).map_err(|err| {
            invoke_error(
                PluginInvokeErrorCode::SignatureMismatch,
                format!("entrypoint must have signature (i32, i32) -> i32: {err}"),
            )
        })?;
        let response_len = typed.call(&mut store, (0, payload_len)).map_err(|err| {
            let code = if err.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
                PluginInvokeErrorCode::ResourceExhausted
            } else {
                PluginInvokeErrorCode::Trap
            };
            invoke_error(code, format!("{err:#}"))
        })?;

        let response_len = usize::try_from(response_len).map_err(|_| {
            invoke_error(
                PluginInvokeErrorCode::InvalidResponseLength,
                format!("guest returned negative response length: {response_len}"),
            )
        })?;
        if response_len > MAX_WASM_RESPONSE_BYTES {
            return Err(invoke_error(
                PluginInvokeErrorCode::ResponseTooLarge,
                format!("response is {response_len} bytes; maximum is {MAX_WASM_RESPONSE_BYTES}"),
            ));
        }

        let mut response = vec![0u8; response_len];
        memory.read(&mut store, 0, &mut response).map_err(|err| {
            invoke_error(
                PluginInvokeErrorCode::MemoryOutOfBounds,
                format!("response read is outside guest memory: {err}"),
            )
        })?;

        Ok(PluginInvokeResponse { payload: response })
    }

    fn unload(&self, instance: PluginInstance) -> Result<(), PluginError> {
        let mut guard = self.modules.lock().map_err(|_| {
            invoke_error(
                PluginInvokeErrorCode::InternalState,
                "plugin module registry lock is poisoned",
            )
        })?;
        guard.remove(&instance.plugin_id);
        Ok(())
    }
}

#[derive(Clone)]
struct WasmModuleRecord {
    module: Module,
    #[allow(dead_code)]
    module_path: PathBuf,
    #[allow(dead_code)]
    module_hash: String,
    #[allow(dead_code)]
    bundle_hash: Option<String>,
    allowed_entrypoints: HashSet<String>,
    memory_limit_bytes: usize,
    fuel_limit: u64,
}

struct WasmStoreState {
    limits: StoreLimits,
}

fn validate_declared_exports(
    module: &Module,
    allowed_entrypoints: &HashSet<String>,
) -> Result<(), PluginError> {
    let function_exports = module
        .exports()
        .filter_map(|export| {
            matches!(export.ty(), ExternType::Func(_)).then(|| export.name().to_string())
        })
        .collect::<HashSet<_>>();
    for entrypoint in allowed_entrypoints {
        if !function_exports.contains(entrypoint) {
            return Err(invoke_error(
                PluginInvokeErrorCode::MissingExport,
                format!("manifest-declared entrypoint export is missing: {entrypoint}"),
            ));
        }
    }
    if !allowed_entrypoints.is_empty()
        && !function_exports.contains(PLUGIN_BYTES_ABI_VERSION_EXPORT)
    {
        return Err(invoke_error(
            PluginInvokeErrorCode::AbiMismatch,
            format!("required ABI version export is missing: {PLUGIN_BYTES_ABI_VERSION_EXPORT}"),
        ));
    }
    Ok(())
}

fn resolve_memory_limit(limit_mb: Option<u64>) -> Result<usize, PluginError> {
    let limit_mb = limit_mb.unwrap_or((DEFAULT_WASM_MEMORY_BYTES / (1024 * 1024)) as u64);
    let bytes = limit_mb
        .checked_mul(1024 * 1024)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| {
            invoke_error(
                PluginInvokeErrorCode::ResourceExhausted,
                "wasm memory limit cannot be represented on this host",
            )
        })?;
    if bytes == 0 || bytes > MAX_WASM_MEMORY_BYTES {
        return Err(invoke_error(
            PluginInvokeErrorCode::ResourceExhausted,
            format!("wasm memory limit must be between 1 byte and {MAX_WASM_MEMORY_BYTES} bytes"),
        ));
    }
    Ok(bytes)
}

fn resolve_fuel_limit(limit_millis: Option<u64>) -> Result<u64, PluginError> {
    let millis = limit_millis.unwrap_or(DEFAULT_CPU_LIMIT_MILLIS);
    if millis == 0 || millis > MAX_CPU_LIMIT_MILLIS {
        return Err(invoke_error(
            PluginInvokeErrorCode::ResourceExhausted,
            format!("wasm cpu limit must be between 1 and {MAX_CPU_LIMIT_MILLIS} milliseconds"),
        ));
    }
    millis.checked_mul(FUEL_PER_MILLISECOND).ok_or_else(|| {
        invoke_error(
            PluginInvokeErrorCode::ResourceExhausted,
            "wasm fuel budget overflow",
        )
    })
}

fn invoke_error(code: PluginInvokeErrorCode, message: impl Into<String>) -> PluginError {
    PluginError::InvocationFailed {
        code,
        message: message.into(),
    }
}

fn compute_module_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    format!("sha256:{}", bytes_to_hex(digest.as_slice()))
}

fn verify_expected_module_digest(
    expected_digest: Option<&str>,
    actual_hash: &str,
) -> Result<(), PluginError> {
    let Some(expected) = expected_digest else {
        return Ok(());
    };

    if !expected.starts_with("sha256:") {
        return Err(PluginError::VerificationFailed {
            message: format!("unsupported digest algorithm: {expected}"),
        });
    }
    if expected != actual_hash {
        return Err(PluginError::VerificationFailed {
            message: format!("artifact digest mismatch: expected={expected}, actual={actual_hash}"),
        });
    }
    Ok(())
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for value in bytes {
        out.push(hex_nibble(value >> 4));
        out.push(hex_nibble(value & 0x0f));
    }
    out
}

fn hex_nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'a' + (value - 10)) as char,
        _ => '0',
    }
}
