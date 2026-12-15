//! Internal engine that turns a Core module into a component using authoritative WIT metadata.

use super::core_wasm::{
    compile_library_component_core_module, public_component_export_names, sha256_bytes,
    write_wasm_artifact_manifest, CoreWasmToolchain, WasmRunFailure,
};
use crate::compile_run::CompileRunOptions;
use reml_contracts::execution::{
    native_launch_capabilities, ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic,
    ExecutionEngineId, ExecutionEntryModel, ExecutionHostProfile, ExecutionOutcome,
    ExecutionTargetContract, ExecutionTerminationKind,
};
use reml_contracts::wasm_artifact::WasmArtifactManifest;
pub use reml_wasm_codegen::componentize;
use reml_wasm_codegen::componentize_with_exports;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use wasmtime::{Config, Engine, Store};

const PREPARE_LAUNCH_GRANTS: &str = "prepare-launch-grants";

fn wit_source_digest(wit_directory: &Path) -> Result<String, String> {
    let mut paths = fs::read_dir(wit_directory)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("wit"))
        .collect::<Vec<_>>();
    paths.sort();
    let mut digest = Sha256::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| "WIT source has a non-UTF-8 file name".to_string())?;
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update(fs::read(path).map_err(|error| error.to_string())?);
        digest.update([0]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

/// Lifts a pure Reml program into a WIT library world and invokes it with typed Wasmtime calls.
///
/// The first Phase 3 path reuses validated Core reactor generation.
/// Command worlds that require WASI imports remain separate until they have a dedicated linker.
pub fn compile_and_run_library_component(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_library_component_impl(options, toolchain, true)
}

pub fn compile_library_component(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_library_component_impl(options, toolchain, false)
}

fn compile_library_component_impl(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
    execute: bool,
) -> ExecutionOutcome {
    let contract = ExecutionTargetContract::wasm32_wasip2(
        ExecutionEntryModel::Reactor,
        if execute {
            ExecutionHostProfile::Wasmtime
        } else {
            ExecutionHostProfile::None
        },
    );
    if options.target != contract.canonical_target {
        let mut outcome = core_failure_for_component(options);
        outcome.diagnostics.push(ExecutionDiagnostic {
            code: "execution.target.mismatch".into(),
            message: "component lane requires wasm32-wasip2".into(),
            stage: Some("policy".into()),
            details: Default::default(),
        });
        return outcome;
    }
    if let Err(code) = contract.validate() {
        let mut outcome = core_failure_for_component(options);
        outcome.diagnostics.push(ExecutionDiagnostic {
            code: code.into(),
            message: "invalid component target contract".into(),
            stage: Some("policy".into()),
            details: Default::default(),
        });
        return outcome;
    }

    let temporary;
    let artifact_directory = if let Some(path) = &options.keep_artifacts {
        path.clone()
    } else {
        temporary = match tempfile::Builder::new().prefix("reml-component-").tempdir() {
            Ok(value) => value,
            Err(error) => {
                let mut outcome = core_failure_for_component(options);
                outcome.diagnostics.push(ExecutionDiagnostic {
                    code: "execution.aot.artifact_directory_invalid".into(),
                    message: error.to_string(),
                    stage: Some("prepare".into()),
                    details: Default::default(),
                });
                return outcome;
            }
        };
        temporary.path().to_path_buf()
    };

    let mut core_options = options.clone();
    core_options.target = "wasm32-unknown-unknown".into();
    core_options.keep_artifacts = Some(artifact_directory.clone());
    let mut outcome = compile_library_component_core_module(&core_options, toolchain);
    outcome.target = options.target.clone();
    outcome.artifact_directory = options
        .keep_artifacts
        .as_ref()
        .map(|path| path.to_string_lossy().into_owned());
    if outcome.termination != ExecutionTerminationKind::Exited {
        return outcome;
    }

    let public_exports =
        match public_component_export_names(&artifact_directory.join("module.mir.json")) {
            Ok(exports) => exports,
            Err(diagnostic) => {
                outcome.termination = ExecutionTerminationKind::Rejected;
                outcome.exit_status = None;
                outcome.diagnostics.push(diagnostic);
                return outcome;
            }
        };
    let result = (|| -> Result<(Vec<u8>, Result<i32, WasmRunFailure>, String, String, &'static str), String> {
        let core =
            fs::read(artifact_directory.join("module.wasm")).map_err(|error| error.to_string())?;
        let manifest_path = artifact_directory.join("manifest.json");
        let mut manifest: WasmArtifactManifest =
            serde_json::from_slice(&fs::read(&manifest_path).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        let launch_capabilities = !manifest.launch_capability_requirements.is_empty();
        let world = if launch_capabilities {
            "library-with-launch-grants"
        } else {
            "library"
        };
        let public_exports = public_exports
            .into_iter()
            .map(|name| {
                let wit_name = reml_contracts::wasm_component::reml_name_to_wit(&name)
                    .map_err(|error| format!("{}: {}", error.code, error.message))?;
                let core_export = if launch_capabilities {
                    format!("reml_component_guarded_{name}")
                } else {
                    match name.as_str() {
                        "echo_string" => "reml_component_echo_string".into(),
                        "echo_list" => "reml_component_echo_list".into(),
                        "echo_record" => "reml_component_echo_record".into(),
                        "echo_variant" => "reml_component_echo_variant".into(),
                        "echo_option" => "reml_component_echo_option".into(),
                        "echo_result" => "reml_component_echo_result".into(),
                        _ => name,
                    }
                };
                Ok((core_export, wit_name))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let wit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| "repository root is unavailable".to_string())?
            .join("runtime/abi/wit/reml-program");
        let wit_digest = wit_source_digest(&wit)?;
        let core_digest = sha256_bytes(&core);
        let component = componentize_with_exports(core, &wit, world, &public_exports)?;
        let component_digest = sha256_bytes(&component);
        fs::write(artifact_directory.join("module.component.wasm"), &component)
            .map_err(|error| error.to_string())?;
        manifest.target_contract = contract.clone();
        manifest.artifact_kind = "component".into();
        manifest.entry_model = "reactor".into();
        manifest
            .toolchain
            .insert("wasmtime".into(), "47.0.3".into());
        manifest
            .toolchain
            .insert("wit_component".into(), "0.255.0".into());
        manifest.digests.insert("core_module".into(), core_digest);
        manifest
            .digests
            .insert("component".into(), component_digest.clone());
        manifest.digests.insert("wit".into(), wit_digest.clone());
        manifest.exports = std::iter::once("run".into())
            .chain(public_exports.values().cloned())
            .collect();
        if launch_capabilities {
            manifest.exports.push(PREPARE_LAUNCH_GRANTS.into());
        }
        manifest.exports.sort();
        manifest.exports.dedup();
        manifest.imports.clear();
        manifest.capabilities.clear();
        manifest.size_bytes = u64::try_from(component.len()).unwrap_or(u64::MAX);
        manifest.limits = BTreeMap::from([("fuel".into(), 10_000_000)]);
        if let Some(bytes) = options.wasm_memory_bytes {
            manifest.limits.insert("memory_bytes".into(), bytes as u64);
        }
        write_wasm_artifact_manifest(&artifact_directory, &manifest)?;

        if !execute {
            return Ok((component, Ok(0), wit_digest, component_digest, world));
        }

        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|error| error.to_string())?;
        let component_module = wasmtime::component::Component::new(&engine, &component)
            .map_err(|error| error.to_string())?;
        let linker = wasmtime::component::Linker::<wasmtime::StoreLimits>::new(&engine);
        let mut limits = wasmtime::StoreLimitsBuilder::new();
        if let Some(bytes) = options.wasm_memory_bytes {
            limits = limits.memory_size(bytes);
        }
        let mut store = Store::new(&engine, limits.build());
        store.limiter(|limits| limits);
        store
            .set_fuel(10_000_000)
            .map_err(|error| error.to_string())?;
        let instance = linker
            .instantiate(&mut store, &component_module)
            .map_err(|error| {
                let code = super::core_wasm::wasm_execution_diagnostic_code(&error);
                if code == "execution.wasm.resource_limit" {
                    format!("{code}: {error}")
                } else {
                    error.to_string()
                }
            })?;
        if launch_capabilities {
            let grants = native_launch_capabilities(&options.capabilities);
            if !grants.is_empty() {
                let prepare = instance
                    .get_typed_func::<(&str,), (bool,)>(&mut store, PREPARE_LAUNCH_GRANTS)
                    .map_err(|error| error.to_string())?;
                let (accepted,) = prepare
                    .call(&mut store, (grants.as_str(),))
                    .map_err(|error| error.to_string())?;
                if !accepted {
                    return Err("execution.wasm.launch_grants_unavailable".into());
                }
            }
        }
        let run = instance
            .get_typed_func::<(), (Result<i32, WasmRunFailure>,)>(&mut store, "run")
            .map_err(|error| error.to_string())?;
        let (status,) = run
            .call(&mut store, ())
            .map_err(|error| error.to_string())?;
        if launch_capabilities {
            return Ok((component, status, wit_digest, component_digest, world));
        }
        let echo_int = instance
            .get_typed_func::<(i64,), (i64,)>(&mut store, "echo-int")
            .map_err(|error| error.to_string())?;
        let (echoed,) = echo_int
            .call(&mut store, (41,))
            .map_err(|error| error.to_string())?;
        if echoed != 41 {
            return Err(format!(
                "component echo-int mismatch: expected 41, found {echoed}"
            ));
        }
        let echo_string = instance
            .get_typed_func::<(String,), (String,)>(&mut store, "echo-string")
            .map_err(|error| error.to_string())?;
        let sample = "Reml Component 🦀".to_string();
        let (echoed,) = echo_string
            .call(&mut store, (sample.clone(),))
            .map_err(|error| error.to_string())?;
        if echoed != sample {
            return Err("component echo-string mismatch".into());
        }
        let echo_list = instance
            .get_typed_func::<(Vec<i64>,), (Vec<i64>,)>(&mut store, "echo-list")
            .map_err(|error| error.to_string())?;
        let sample = vec![1, -2, 3, 5, 8];
        let (echoed,) = echo_list
            .call(&mut store, (sample.clone(),))
            .map_err(|error| error.to_string())?;
        if echoed != sample {
            return Err("component echo-list mismatch".into());
        }
        let echo_record = instance
            .get_func(&mut store, "echo-record")
            .ok_or_else(|| "component echo-record export is missing".to_string())?;
        let sample = wasmtime::component::Val::Record(vec![
            ("x".into(), wasmtime::component::Val::S64(13)),
            ("y".into(), wasmtime::component::Val::S64(21)),
        ]);
        let mut echoed = [sample.clone()];
        echo_record
            .call(&mut store, std::slice::from_ref(&sample), &mut echoed)
            .map_err(|error| error.to_string())?;
        if echoed[0] != sample {
            return Err("component echo-record mismatch".into());
        }
        for (name, sample) in [
            (
                "echo-variant",
                wasmtime::component::Val::Variant(
                    "integer".into(),
                    Some(Box::new(wasmtime::component::Val::S64(34))),
                ),
            ),
            (
                "echo-option",
                wasmtime::component::Val::Option(Some(Box::new(wasmtime::component::Val::S64(55)))),
            ),
            (
                "echo-result",
                wasmtime::component::Val::Result(Err(Some(Box::new(
                    wasmtime::component::Val::S64(89),
                )))),
            ),
        ] {
            let function = instance
                .get_func(&mut store, name)
                .ok_or_else(|| format!("component {name} export is missing"))?;
            let mut echoed = [sample.clone()];
            function
                .call(&mut store, std::slice::from_ref(&sample), &mut echoed)
                .map_err(|error| error.to_string())?;
            if echoed[0] != sample {
                return Err(format!("component {name} mismatch"));
            }
        }
        Ok((component, status, wit_digest, component_digest, world))
    })();

    match result {
        Ok((component, result, wit_digest, component_digest, world)) => {
            outcome.exit_status = Some(match result {
                Ok(status) => status,
                Err(failure) => {
                    outcome.diagnostics.push(failure.diagnostic());
                    1
                }
            });
            outcome.audit.push(json!({
                "event": "execution.component.validated",
                "bytes": component.len(),
                "wit_package": "reml:program@0.1.0",
                "world": world,
                "export": "run",
                "wit_sha256": wit_digest,
                "component_sha256": component_digest,
                "target_contract": contract,
            }));
            outcome.audit.push(json!({
                "event": if execute {
                    "execution.completed"
                } else {
                    "execution.artifact_built"
                },
                "engine": if execute { "wasmtime-component" } else { "aot" },
                "artifact_kind": "component",
                "entry_model": "reactor"
            }));
        }
        Err(error) => {
            outcome.termination = ExecutionTerminationKind::Rejected;
            outcome.exit_status = None;
            let code = if error.starts_with("execution.wasm.resource_limit:") {
                "execution.wasm.resource_limit".into()
            } else if error.starts_with("execution.wasm.") {
                error.clone()
            } else {
                "execution.component.failed".into()
            };
            outcome.diagnostics.push(ExecutionDiagnostic {
                code,
                message: error,
                stage: Some("component".into()),
                details: Default::default(),
            });
        }
    }
    outcome
}

fn core_failure_for_component(options: &CompileRunOptions) -> ExecutionOutcome {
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
        diagnostics: Vec::new(),
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wit_parser::{ManglingAndAbi, Resolve, WorldItem, WorldKey};

    #[test]
    fn library_world_exports_typed_run_result() {
        let core = wat::parse_str(
            "(module
               (global $next (mut i32) (i32.const 0))
               (func (export \"reml_component_run\") (result i32) global.get $next)
               (func (export \"reml_component_run_post_return\") (param i32)
                 i32.const 40
                 global.set $next)
               (memory (export \"memory\") 1)
               (data (i32.const 0) \"\\01\")
               (data (i32.const 8) \"\\01\")
               (data (i32.const 12) \"\\50\\00\\00\\00\\08\")
               (data (i32.const 24) \"\\40\\00\\00\\00\\01\")
               (data (i32.const 44) \"\\07\")
               (data (i32.const 68) \"\\58\\00\\00\\00\\04\")
               (data (i32.const 80) \"originallast\")
               (func (export \"echo_int\") (param i64) (result i64) local.get 0)
               (func (export \"reml_component_realloc\") (param i32 i32 i32 i32) (result i32) unreachable)
               (func (export \"reml_component_echo_string\") (param i32 i32) (result i32) unreachable)
               (func (export \"reml_component_echo_list\") (param i32 i32) (result i32) unreachable)
               (func (export \"reml_component_echo_record\") (param i64 i64) (result i32) unreachable)
               (func (export \"reml_component_echo_variant\") (param i32 i64) (result i32) unreachable)
               (func (export \"reml_component_echo_option\") (param i32 i64) (result i32) unreachable)
               (func (export \"reml_component_echo_result\") (param i32 i64) (result i32) unreachable))",
        )
        .unwrap();
        let wit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("runtime/abi/wit/reml-program");
        let component = componentize_with_exports(
            core,
            &wit,
            "library",
            &BTreeMap::from([
                ("echo_int".into(), "echo-int".into()),
                ("reml_component_echo_string".into(), "echo-string".into()),
                ("reml_component_echo_list".into(), "echo-list".into()),
                ("reml_component_echo_record".into(), "echo-record".into()),
                ("reml_component_echo_variant".into(), "echo-variant".into()),
                ("reml_component_echo_option".into(), "echo-option".into()),
                ("reml_component_echo_result".into(), "echo-result".into()),
            ]),
        )
        .unwrap();
        assert!(component.starts_with(b"\0asm"));
        let engine = wasmtime::Engine::default();
        let component = wasmtime::component::Component::new(&engine, &component).unwrap();
        let linker = wasmtime::component::Linker::<()>::new(&engine);
        let mut store = Store::new(&engine, ());
        let instance = linker.instantiate(&mut store, &component).unwrap();
        let run = instance
            .get_typed_func::<(), (Result<i32, WasmRunFailure>,)>(&mut store, "run")
            .unwrap();
        let Ok((Err(failure),)) = run.call(&mut store, ()) else {
            panic!("最初の呼び出しは失敗を返す");
        };
        let diagnostic = failure.diagnostic();
        assert_eq!(diagnostic.message, "Err(original)");
        assert_eq!(diagnostic.details["failure_origin"], "body");
        assert_eq!(diagnostic.details["cleanup_failures"][0]["message"], "last");
        assert!(matches!(run.call(&mut store, ()), Ok((Ok(7),))));
    }

    #[test]
    fn conformance_wit_has_expected_canonical_abi_signatures() {
        let wit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("runtime/abi/wit/reml-component-conformance");
        let mut resolve = Resolve::default();
        let (package, _) = resolve.push_dir(wit).unwrap();
        let world = resolve
            .select_world(&[package], Some("conformance"))
            .unwrap();
        let mut signatures = BTreeMap::new();
        for (key, item) in &resolve.worlds[world].exports {
            let (WorldKey::Name(name), WorldItem::Function(function)) = (key, item) else {
                continue;
            };
            let signature =
                resolve.wasm_signature(ManglingAndAbi::Standard32.export_variant(), function);
            signatures.insert(
                name.clone(),
                format!("{:?}->{:?}", signature.params, signature.results),
            );
        }
        assert_eq!(
            signatures,
            BTreeMap::from([
                ("echo-enum".into(), "[I32]->[I32]".into()),
                ("echo-flags".into(), "[I32]->[I32]".into()),
                ("echo-list".into(), "[Pointer, Length]->[Pointer]".into()),
                ("echo-option".into(), "[I32, I64]->[Pointer]".into()),
                ("echo-record".into(), "[I64, I64]->[Pointer]".into()),
                (
                    "echo-result".into(),
                    "[I32, PointerOrI64, Length]->[Pointer]".into(),
                ),
                ("echo-string".into(), "[Pointer, Length]->[Pointer]".into()),
                ("echo-variant".into(), "[I32, I64]->[Pointer]".into()),
            ])
        );
    }

    #[test]
    fn aggregate_canonical_abi_round_trips_through_component() {
        use wasmtime::component::Val;

        let toolchain = CoreWasmToolchain::discover();
        let wasm_target_available = std::process::Command::new(&toolchain.clang)
            .arg("--print-targets")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .is_some_and(|output| String::from_utf8_lossy(&output.stdout).contains("wasm32"));
        if !wasm_target_available {
            eprintln!("skipping component ABI test: clang has no WebAssembly target");
            return;
        }
        let workspace = tempfile::tempdir().unwrap();
        let object = workspace.path().join("component_conformance.o");
        let module = workspace.path().join("component_conformance.wasm");
        let source = toolchain
            .portable_runtime_source
            .parent()
            .unwrap()
            .join("component_conformance.c");
        let compile = std::process::Command::new(&toolchain.clang)
            .args([
                "--target=wasm32-unknown-unknown",
                "-Oz",
                "-ffreestanding",
                "-fno-builtin",
                "-nostdlib",
                "-c",
            ])
            .arg(source)
            .arg("-o")
            .arg(&object)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let exported = [
            "reml_component_realloc",
            "reml_component_initialize",
            "echo_string",
            "echo_list",
            "echo_record",
            "echo_variant",
            "echo_enum",
            "echo_flags",
            "echo_option",
            "echo_result",
        ];
        let mut link = std::process::Command::new(&toolchain.wasm_ld);
        link.args(["--no-entry", "--export-memory"]);
        for export in exported {
            link.arg(format!("--export={export}"));
        }
        let link = link.arg(&object).arg("-o").arg(&module).output().unwrap();
        assert!(
            link.status.success(),
            "{}",
            String::from_utf8_lossy(&link.stderr)
        );
        let wit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("runtime/abi/wit/reml-component-conformance");
        let public_exports = BTreeMap::from([
            ("echo_string".into(), "echo-string".into()),
            ("echo_list".into(), "echo-list".into()),
            ("echo_record".into(), "echo-record".into()),
            ("echo_variant".into(), "echo-variant".into()),
            ("echo_enum".into(), "echo-enum".into()),
            ("echo_flags".into(), "echo-flags".into()),
            ("echo_option".into(), "echo-option".into()),
            ("echo_result".into(), "echo-result".into()),
        ]);
        let component = componentize_with_exports(
            fs::read(module).unwrap(),
            &wit,
            "conformance",
            &public_exports,
        )
        .unwrap();
        let engine = Engine::default();
        let component = wasmtime::component::Component::new(&engine, component).unwrap();
        let linker = wasmtime::component::Linker::<()>::new(&engine);
        let mut store = Store::new(&engine, ());
        let instance = linker.instantiate(&mut store, &component).unwrap();

        let cases = [
            ("echo-string", Val::String("Reml 🦀".into())),
            (
                "echo-list",
                Val::List(vec![Val::S64(1), Val::S64(-2), Val::S64(3)]),
            ),
            (
                "echo-record",
                Val::Record(vec![("x".into(), Val::S64(4)), ("y".into(), Val::S64(9))]),
            ),
            (
                "echo-variant",
                Val::Variant("integer".into(), Some(Box::new(Val::S64(42)))),
            ),
            ("echo-enum", Val::Enum("green".into())),
            (
                "echo-flags",
                Val::Flags(vec!["read".into(), "write".into()]),
            ),
            ("echo-option", Val::Option(Some(Box::new(Val::S64(55))))),
            (
                "echo-result",
                Val::Result(Err(Some(Box::new(Val::String("invalid".into()))))),
            ),
        ];
        for (name, input) in cases {
            let function = instance.get_func(&mut store, name).unwrap();
            let mut result = [input.clone()];
            function
                .call(&mut store, std::slice::from_ref(&input), &mut result)
                .unwrap();
            assert_eq!(result[0], input, "round-trip mismatch for {name}");
        }
    }
}
