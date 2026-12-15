//! Internal Reml WASI 0.2 component engine that exports `wasi:cli/command`.

use super::core_wasm::{wasi_panic_diagnostic, wasm_execution_diagnostic_code};
use crate::compile_run::CompileRunOptions;
use crate::core_wasm::{
    compile_wasi_command_core_module, sha256_bytes, write_wasm_artifact_manifest, CoreWasmToolchain,
};
use reml_contracts::execution::{
    ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic, ExecutionEngineId,
    ExecutionEntryModel, ExecutionHostProfile, ExecutionOutcome, ExecutionTargetContract,
    ExecutionTerminationKind, NATIVE_LAUNCH_CAPABILITIES_ENV,
};
use reml_contracts::wasi_capability::{
    required_wasi_capabilities, validate_wasi_capability_profile_v2, WasiCapabilityManifest,
    WasiCapabilityProfileV2, WasiEffectiveGrant, WASI_CAPABILITY_MANIFEST_SCHEMA,
    WASI_CAPABILITY_PROFILE_V2_SCHEMA, WASI_EFFECTIVE_GRANT_SCHEMA,
};
use reml_contracts::wasm_artifact::WasmArtifactManifest;
use reml_wasm_codegen::{
    component_surface, componentize_command, COMMAND_WIT, WASI_SNAPSHOT_PREVIEW1_ADAPTER_NAME,
    WASI_SNAPSHOT_PREVIEW1_REACTOR_ADAPTER,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap, WasmBacktrace};
use wasmtime_wasi::p2::bindings::sync::Command;
use wasmtime_wasi::p2::pipe::{MemoryInputPipe, MemoryOutputPipe};
use wasmtime_wasi::{DirPerms, FilePerms, I32Exit, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
#[derive(Clone, Debug)]
pub struct WasiCommandRunOptions {
    pub preopen_host: Option<PathBuf>,
    pub preopen_guest: String,
    pub stdin: Vec<u8>,
    pub stdout_limit: usize,
}

struct WasiCommandState {
    ctx: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
}

impl WasiView for WasiCommandState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}

fn failure(
    options: &CompileRunOptions,
    code: &str,
    stage: &str,
    message: impl Into<String>,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::Aot,
        profile: options.profile,
        target: options.target.clone(),
        termination: ExecutionTerminationKind::Rejected,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics: vec![ExecutionDiagnostic {
            code: code.into(),
            message: message.into(),
            stage: Some(stage.into()),
            details: Default::default(),
        }],
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: options
            .keep_artifacts
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

pub fn compile_and_run_wasi_command_component(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
    wasi: &WasiCommandRunOptions,
) -> ExecutionOutcome {
    compile_wasi_command_component_impl(options, toolchain, wasi, true)
}

pub fn compile_wasi_command_component(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
    wasi: &WasiCommandRunOptions,
) -> ExecutionOutcome {
    compile_wasi_command_component_impl(options, toolchain, wasi, false)
}

fn compile_wasi_command_component_impl(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
    wasi: &WasiCommandRunOptions,
    execute: bool,
) -> ExecutionOutcome {
    let host_profile = if execute {
        ExecutionHostProfile::Wasmtime
    } else {
        ExecutionHostProfile::None
    };
    let contract =
        ExecutionTargetContract::wasm32_wasip2(ExecutionEntryModel::Command, host_profile);
    if options.target != contract.canonical_target {
        return failure(
            options,
            "execution.target.mismatch",
            "policy",
            "WASI command lane requires wasm32-wasip2",
        );
    }
    if let Err(code) = contract.validate() {
        return failure(
            options,
            code,
            "policy",
            "invalid WASI command target contract",
        );
    }
    if options.inherit_environment {
        return failure(
            options,
            "execution.wasi.ambient_environment_denied",
            "policy",
            "WASI command does not permit --inherit-env; use explicit --env KEY=VALUE",
        );
    }
    if execute
        && wasi
            .preopen_host
            .as_ref()
            .is_some_and(|path| !path.is_dir())
    {
        return failure(
            options,
            "execution.wasi.preopen_invalid",
            "policy",
            format!(
                "preopen host directory does not exist: {:?}",
                wasi.preopen_host
            ),
        );
    }

    let temporary;
    let artifact_directory = if let Some(path) = &options.keep_artifacts {
        path.clone()
    } else {
        temporary = match tempfile::Builder::new()
            .prefix("reml-wasi-command-")
            .tempdir()
        {
            Ok(value) => value,
            Err(error) => {
                return failure(
                    options,
                    "execution.aot.artifact_directory_invalid",
                    "prepare",
                    error.to_string(),
                )
            }
        };
        temporary.path().to_path_buf()
    };

    let mut core_options = options.clone();
    core_options.target = "wasm32-unknown-unknown".into();
    core_options.keep_artifacts = Some(artifact_directory.clone());
    let mut outcome = compile_wasi_command_core_module(&core_options, toolchain);
    outcome.target = options.target.clone();
    if let Some(started) = outcome.audit.first_mut() {
        started["target_contract"] = serde_json::to_value(&contract).unwrap_or_default();
    }
    outcome.artifact_directory = options
        .keep_artifacts
        .as_ref()
        .map(|path| path.to_string_lossy().into_owned());
    if outcome.termination != ExecutionTerminationKind::Exited {
        return outcome;
    }

    let memory_limit = options.wasm_memory_bytes.unwrap_or(64 * 1024 * 1024);
    let result = (|| -> Result<(Option<i32>, String, String), String> {
        let manifest_path = artifact_directory.join("manifest.json");
        let mut artifact_manifest: WasmArtifactManifest =
            serde_json::from_slice(&fs::read(&manifest_path).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        let launch_requirements = &artifact_manifest.launch_capability_requirements;
        let launch_ids: BTreeSet<&str> = launch_requirements
            .iter()
            .map(|requirement| requirement.id.as_str())
            .collect();
        let core =
            fs::read(artifact_directory.join("module.wasm")).map_err(|error| error.to_string())?;
        let core_digest = sha256_bytes(&core);
        let uses_preview1 = artifact_manifest
            .imports
            .iter()
            .any(|import| import.starts_with("wasi_snapshot_preview1::"));
        let component = componentize_command(core, uses_preview1)?;
        let (imports, exports) = component_surface(&component)?;
        let resource_ceilings = BTreeMap::from([
            ("fuel".into(), 20_000_000),
            ("memory_bytes".into(), memory_limit as u64),
            (
                "stdout_bytes".into(),
                u64::try_from(wasi.stdout_limit).unwrap_or(u64::MAX),
            ),
            ("timeout_ms".into(), options.timeout_ms.unwrap_or(30_000)),
        ]);
        let required = required_wasi_capabilities(&imports)?;
        if exports != BTreeSet::from(["wasi:cli/run@0.2.12".to_owned()]) {
            return Err(format!("unexpected WASI command exports: {exports:?}"));
        }
        let expected = WasiCapabilityManifest {
            schema: WASI_CAPABILITY_MANIFEST_SCHEMA.into(),
            canonical_target: contract.canonical_target.clone(),
            entry_model: "command".into(),
            declared: required.clone(),
            actual_imports: imports.clone(),
        };
        let capabilities_path = artifact_directory.join("module.capabilities.json");
        fs::write(artifact_directory.join("module.component.wasm"), &component)
            .map_err(|error| error.to_string())?;
        fs::write(
            &capabilities_path,
            serde_json::to_vec_pretty(&expected).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        artifact_manifest.target_contract = contract.clone();
        artifact_manifest.artifact_kind = "component".into();
        artifact_manifest.entry_model = "command".into();
        artifact_manifest
            .toolchain
            .insert("wasmtime".into(), "47.0.3".into());
        artifact_manifest
            .toolchain
            .insert("wit_component".into(), "0.255.0".into());
        if uses_preview1 {
            artifact_manifest
                .toolchain
                .insert("wasi_preview1_component_adapter".into(), "47.0.3".into());
        }
        artifact_manifest
            .digests
            .insert("core_module".into(), core_digest);
        artifact_manifest
            .digests
            .insert("component".into(), sha256_bytes(&component));
        if uses_preview1 {
            artifact_manifest.digests.insert(
                "wasi_preview1_component_adapter".into(),
                sha256_bytes(WASI_SNAPSHOT_PREVIEW1_REACTOR_ADAPTER),
            );
        }
        artifact_manifest.imports = imports.iter().cloned().collect();
        artifact_manifest.exports = exports.into_iter().collect();
        artifact_manifest.capabilities = required.iter().cloned().collect();
        artifact_manifest.size_bytes = u64::try_from(component.len()).unwrap_or(u64::MAX);
        artifact_manifest.limits = resource_ceilings.clone();
        artifact_manifest
            .toolchain
            .insert("reml_wasi_command_shim".into(), "1".into());
        artifact_manifest.digests.insert(
            "wasi_command_wit".into(),
            sha256_bytes(COMMAND_WIT.as_bytes()),
        );
        write_wasm_artifact_manifest(&artifact_directory, &artifact_manifest)?;

        outcome.audit.push(json!({
            "event": if execute { "execution.wasi.component_linked" } else { "execution.artifact_built" },
            "artifact_kind": "component",
            "entry_model": "command",
            "bytes": component.len(),
            "imports": imports,
            "required_capabilities": required,
            "adapter": uses_preview1.then(|| json!({
                "name": WASI_SNAPSHOT_PREVIEW1_ADAPTER_NAME,
                "variant": "reactor",
                "version": "47.0.3",
                "sha256": artifact_manifest.digests["wasi_preview1_component_adapter"],
            })),
        }));
        if !execute {
            return Ok((Some(0), String::new(), String::new()));
        }

        let granted: BTreeSet<String> = required
            .iter()
            .filter(|id| match id.as_str() {
                "wasi.exit" | "wasi.args" | "wasi.environment" => true,
                "wasi.filesystem.preopen" => wasi.preopen_host.is_some(),
                _ => options.capabilities.contains(id),
            })
            .cloned()
            .collect();
        let missing: Vec<_> = required.difference(&granted).collect();
        if !missing.is_empty() {
            outcome.termination = ExecutionTerminationKind::Rejected;
            outcome.exit_status = None;
            let missing_options = missing
                .iter()
                .map(|id| {
                    if id.as_str() == "wasi.filesystem.preopen" {
                        "--wasi-preopen HOST::GUEST".into()
                    } else {
                        format!("--capability {id}")
                    }
                })
                .collect::<Vec<String>>();
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.wasi.grant_insufficient".into(),
                message: format!("WASI command requires {}", missing_options.join(", ")),
                stage: Some("policy".into()),
                details: BTreeMap::from([
                    ("required_capabilities".into(), json!(required)),
                    ("granted_capabilities".into(), json!(granted)),
                    ("missing_capabilities".into(), json!(missing)),
                    ("options".into(), json!(missing_options)),
                ]),
            });
            return Ok((None, String::new(), String::new()));
        }

        let mut environment = if granted.contains("wasi.environment") {
            options.environment.clone()
        } else {
            BTreeMap::new()
        };
        let mut launch_grants = BTreeMap::new();
        if !launch_ids.is_empty() {
            environment.retain(|key, _| !key.eq_ignore_ascii_case(NATIVE_LAUNCH_CAPABILITIES_ENV));
            for id in options
                .capabilities
                .iter()
                .filter(|id| launch_ids.contains(id.as_str()))
            {
                launch_grants.insert(id.clone(), "stable".to_owned());
            }
            let encoded = launch_grants
                .iter()
                .map(|(id, stage)| format!("{id}@{stage}"))
                .collect::<Vec<_>>()
                .join(",");
            environment.insert(NATIVE_LAUNCH_CAPABILITIES_ENV.into(), encoded);
        }
        let preopen = wasi
            .preopen_host
            .as_ref()
            .filter(|_| granted.contains("wasi.filesystem.preopen"));
        let stdio_directions = [
            ("wasi:cli/stdin@", "stdin"),
            ("wasi:cli/stdout@", "stdout"),
            ("wasi:cli/stderr@", "stderr"),
        ]
        .into_iter()
        .filter(|(prefix, _)| imports.iter().any(|import| import.starts_with(prefix)))
        .map(|(_, direction)| direction.to_owned())
        .collect::<BTreeSet<_>>();
        let effective_grant = WasiEffectiveGrant {
            schema: WASI_EFFECTIVE_GRANT_SCHEMA.into(),
            capabilities: granted.clone(),
            launch_capability_grants: launch_grants,
            preopen_guest_paths: preopen.iter().map(|_| wasi.preopen_guest.clone()).collect(),
            environment_keys: environment.keys().cloned().collect(),
            stdio_directions,
            clock_policy: if granted.contains("wasi.clock.wall")
                || granted.contains("wasi.clock.monotonic")
            {
                "host"
            } else {
                "denied"
            }
            .into(),
            random_policy: if granted.contains("wasi.random") {
                "host"
            } else {
                "denied"
            }
            .into(),
            resource_ceilings,
        };
        let effective_grant_sha256 = sha256_bytes(
            &effective_grant
                .canonical_bytes()
                .map_err(|error| error.to_string())?,
        );
        let capability_profile = WasiCapabilityProfileV2 {
            schema: WASI_CAPABILITY_PROFILE_V2_SCHEMA.into(),
            canonical_target: contract.canonical_target.clone(),
            entry_model: "command".into(),
            declared: required.clone(),
            actual_imports: imports.clone(),
            launch_capability_requirements: artifact_manifest
                .launch_capability_requirements
                .clone(),
            effective_grant,
            effective_grant_sha256: effective_grant_sha256.clone(),
        };
        validate_wasi_capability_profile_v2(&capability_profile)?;
        fs::write(
            &capabilities_path,
            serde_json::to_vec_pretty(&capability_profile).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        artifact_manifest
            .digests
            .insert("effective_grant".into(), effective_grant_sha256.clone());
        write_wasm_artifact_manifest(&artifact_directory, &artifact_manifest)?;

        outcome.audit.push(json!({
            "event": "execution.wasi.component_validated",
            "artifact_kind": "component",
            "entry_model": "command",
            "host_profile": "wasmtime",
            "bytes": component.len(),
            "imports": imports,
            "required_capabilities": required,
            "declared_capabilities": required,
            "effective_grant": capability_profile.effective_grant,
            "effective_grant_sha256": effective_grant_sha256,
            "preopen_guest": preopen.map(|_| &wasi.preopen_guest),
            "environment_allowlist": environment.keys().collect::<Vec<_>>(),
            "fuel": 20_000_000_u64,
            "memory_limit_bytes": memory_limit,
            "timeout_ms": options.timeout_ms.unwrap_or(30_000),
            "stdout_limit": wasi.stdout_limit,
        }));

        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        config.epoch_interruption(true);
        let engine = Engine::new(&config).map_err(|error| error.to_string())?;
        let component_module =
            Component::new(&engine, &component).map_err(|error| error.to_string())?;
        let mut linker = Linker::<WasiCommandState>::new(&engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(|error| error.to_string())?;

        let stdout = MemoryOutputPipe::new(wasi.stdout_limit);
        let stderr = MemoryOutputPipe::new(wasi.stdout_limit);
        let mut builder = WasiCtxBuilder::new();
        let directions = &capability_profile.effective_grant.stdio_directions;
        if directions.contains("stdin") {
            builder.stdin(MemoryInputPipe::new(wasi.stdin.clone()));
        }
        if directions.contains("stdout") {
            builder.stdout(stdout.clone());
        }
        if directions.contains("stderr") {
            builder.stderr(stderr.clone());
        }
        if granted.contains("wasi.args") {
            builder.arg("reml-command").args(&options.program_args);
        }
        for (key, value) in &environment {
            builder.env(key, value);
        }
        if let Some(host) = preopen {
            builder
                .preopened_dir(host, &wasi.preopen_guest, DirPerms::all(), FilePerms::all())
                .map_err(|error| error.to_string())?;
        }
        let mut store = Store::new(
            &engine,
            WasiCommandState {
                ctx: builder.build(),
                table: ResourceTable::new(),
                limits: StoreLimitsBuilder::new().memory_size(memory_limit).build(),
            },
        );
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(20_000_000)
            .map_err(|error| error.to_string())?;
        store.set_epoch_deadline(1);
        let command =
            Command::instantiate(&mut store, &component_module, &linker).map_err(|error| {
                let code = super::core_wasm::wasm_execution_diagnostic_code(&error);
                if code == "execution.wasm.resource_limit" {
                    format!("{code}: {error}")
                } else {
                    error.to_string()
                }
            })?;
        let (cancel_timeout, wait_timeout) = std::sync::mpsc::channel();
        let deadline_engine = engine.clone();
        let timeout = std::time::Duration::from_millis(options.timeout_ms.unwrap_or(30_000));
        let deadline = std::thread::spawn(move || {
            if wait_timeout.recv_timeout(timeout).is_err() {
                deadline_engine.increment_epoch();
            }
        });
        let run_result = command.wasi_cli_run().call_run(&mut store);
        let _ = cancel_timeout.send(());
        let _ = deadline.join();
        let mut stderr = String::from_utf8_lossy(&stderr.contents()).into_owned();
        let status = match run_result {
            Ok(result) => Some(i32::from(result.is_err())),
            Err(error) => {
                if let Some(I32Exit(status)) = error.downcast_ref::<I32Exit>() {
                    Some(*status)
                } else if matches!(
                    error.downcast_ref::<Trap>(),
                    Some(Trap::UnreachableCodeReached)
                ) && error
                    .downcast_ref::<WasmBacktrace>()
                    .and_then(|trace| trace.frames().first())
                    .and_then(|frame| frame.func_name())
                    == Some("reml_wasi_reported_panic")
                {
                    outcome
                        .diagnostics
                        .push(wasi_panic_diagnostic(&mut stderr).unwrap_or_else(|| {
                            ExecutionDiagnostic {
                                code: "execution.program.panic".into(),
                                message: "Reml runtime reported a program panic".into(),
                                stage: Some("execute".into()),
                                details: Default::default(),
                            }
                        }));
                    Some(1)
                } else {
                    let message = format!("{error:#}");
                    let code =
                        if message.contains("reml_wasi_command_failed") || !error.is::<Trap>() {
                            "execution.wasi.command_failed"
                        } else {
                            wasm_execution_diagnostic_code(&error)
                        };
                    outcome.termination = ExecutionTerminationKind::Rejected;
                    outcome.diagnostics.push(ExecutionDiagnostic {
                        code: code.into(),
                        message,
                        stage: Some("execute".into()),
                        details: Default::default(),
                    });
                    None
                }
            }
        };
        let stdout = String::from_utf8_lossy(&stdout.contents()).into_owned();
        Ok((status, stdout, stderr))
    })();

    match result {
        Ok((status, stdout, stderr)) => {
            outcome.exit_status = status;
            outcome.stdout = stdout;
            outcome.stderr = stderr;
            if status.is_some() {
                outcome.audit.push(json!({
                    "event": "execution.output_capture",
                    "policy": "truncate_and_report",
                    "stdout": {
                        "limit_bytes": wasi.stdout_limit,
                        "captured_bytes": outcome.stdout.len(),
                        "discarded_bytes": 0,
                        "complete": true,
                    },
                    "stderr": {
                        "limit_bytes": wasi.stdout_limit,
                        "captured_bytes": outcome.stderr.len(),
                        "discarded_bytes": 0,
                        "complete": true,
                    },
                }));
            }
            outcome
        }
        Err(message) => {
            outcome.termination = ExecutionTerminationKind::Rejected;
            outcome.exit_status = None;
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: if message.contains("execution.wasm.resource_limit")
                    || message.contains("epoch deadline")
                    || message.contains("fuel")
                {
                    "execution.wasm.resource_limit".into()
                } else if message.contains("requires capabilities")
                    || message.contains("undeclared WASI interface")
                    || message.contains("lacks an associated host interface")
                {
                    "execution.wasi.capability_mismatch".into()
                } else if message.starts_with("execution.wasm.") {
                    message.clone()
                } else {
                    "execution.wasi.command_failed".into()
                },
                message,
                stage: Some("component".into()),
                details: Default::default(),
            });
            outcome
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_capability_mapping_is_fail_closed() {
        assert_eq!(
            reml_contracts::wasi_capability::import_capability_alternatives(
                "wasi:random/random@0.2.6"
            ),
            &["wasi.random"]
        );
        assert!(
            reml_contracts::wasi_capability::import_capability_alternatives(
                "example:ambient/network"
            )
            .is_empty()
        );
    }

    #[test]
    fn reconciliation_rejects_missing_capability() {
        let imports = BTreeSet::from(["wasi:filesystem/types@0.2.6".to_string()]);
        let manifest = reml_contracts::wasi_capability::WasiCapabilityManifest {
            schema: reml_contracts::wasi_capability::WASI_CAPABILITY_MANIFEST_SCHEMA.into(),
            canonical_target: "wasm32-wasip2".into(),
            entry_model: "command".into(),
            declared: BTreeSet::new(),
            actual_imports: imports,
        };
        assert!(
            reml_contracts::wasi_capability::validate_wasi_capability_manifest(&manifest).is_err()
        );
    }
}
