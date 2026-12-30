//! Coordinate preparation, one engine request, source cleanup, then output.
mod aot;
mod artifact;
mod cranelift_jit;
mod jit;
mod mir;
mod output;
pub(super) mod resources;
mod settings;
mod source;
mod target;

use super::run_build_arguments::RunBuildArguments;
use super::{register_inline_temporary, reject_unavailable_or_unknown};
use reml_contracts::execution::{
    ExecutionEngineId, ExecutionSelection, ExecutionSelectionSource, SelectedExecutionValue,
};

pub(super) fn run(args: &[String]) {
    run_with_profile(args, None);
}

pub(super) fn run_with_profile(
    args: &[String],
    profiling: Option<super::profile_command::ProfileRequest>,
) {
    let build_only = args.first().map(String::as_str) == Some("build");
    if !build_only && args.first().map(String::as_str) != Some("run") {
        reject_unavailable_or_unknown(&args[0]);
    }
    let Some(RunBuildArguments {
        mut source,
        mut execution,
        jit,
        mut artifact,
        target,
        output,
        resources,
        mut mir_resource,
        mir_debug,
    }) = RunBuildArguments::parse(args, build_only)
    else {
        return;
    };
    {
        use reml_runtime_core::snapshot_review::{CAPTURE_NAME, MIR_CAPTURE, NATIVE_CAPTURE};
        for key in [CAPTURE_NAME, MIR_CAPTURE, NATIVE_CAPTURE] {
            execution.environment.remove(key);
        }
    }
    let engine = reml_driver::select_engine(execution.engine.as_deref())
        .unwrap_or_else(|error| super::fail(error));
    if profiling.is_some() && engine.value != ExecutionEngineId::Mir {
        super::fail("reml profile はMIR実行エンジンを使用します".into());
    }
    output::check_metadata(&output, build_only);
    let reject_target = |problem| -> ! {
        output::reject_selection(
            &output,
            engine.value,
            execution
                .execution_profile
                .unwrap_or(reml_contracts::execution::ExecutionProfileId::Normal),
            target.target_option.as_deref().unwrap_or("native"),
            problem,
            None,
        )
    };
    if std::env::var_os("CI").is_some()
        && execution
            .environment
            .contains_key(reml_runtime_core::snapshot_review::OFFICIAL_CANDIDATE)
    {
        reject_target(reml_driver::problem(
            "snapshot.update_ci_denied",
            "CIではスナップショットの候補を作成できません",
            &[],
        ));
    }
    let cli_target = target::cli_selector(&target)
        .unwrap_or_else(|error| reject_target(error.diagnostic("preflight", None)));
    let project =
        source::project(&mut source, build_only).unwrap_or_else(|error| reject_target(error.0));
    let resolved = target::resolve(cli_target, &project, &mut execution.capabilities)
        .unwrap_or_else(|problem| reject_target(problem));
    let settings::PreparedSettings {
        build_profile,
        mut settings,
        profile_source,
    } = settings::prepare(execution, &mut artifact, build_only);
    let profile = settings.profile;
    let event_engine = engine.value;
    let reject = |problem| -> ! {
        output::reject_selection(
            &output,
            event_engine,
            profile,
            &resolved.requested_target,
            problem,
            Some(&resolved.resolution),
        )
    };
    if artifact.native_aot_explicit
        && (event_engine != ExecutionEngineId::Aot || resolved.requested_target != "native")
    {
        reject(reml_driver::problem(
            "execution.target.combination_unsupported",
            "--backend、--linker、--llvm-route、--mlir-passes はネイティブ AOT で使えます",
            &[
                "--backend",
                "--linker",
                "--llvm-route",
                "--mlir-passes",
                "--target",
                "--engine",
            ],
        ));
    }
    if artifact.mlir.is_some()
        && artifact.native_aot.backend != reml_execution::native_aot::NativeBackend::Llvm
    {
        reject(reml_driver::problem(
            "execution.target.combination_unsupported",
            "--llvm-route は --backend llvm で使えます",
            &["--backend", "--llvm-route"],
        ));
    }
    if artifact.mlir == Some(true) {
        artifact.native_aot.llvm_route = reml_execution::native_aot::LlvmRoute::Mlir {
            optimize: artifact.mlir_optimize.unwrap_or(false),
        };
    } else if artifact.mlir_optimize.is_some() {
        reject(reml_driver::problem(
            "execution.target.combination_unsupported",
            "--mlir-passes には --llvm-route mlir が必要です",
            &["--llvm-route", "--mlir-passes"],
        ));
    }
    reml_driver::check_target(
        resolved.canonical_target,
        event_engine,
        &reml_driver::ExecutionOptions {
            build_only,
            host_explicit: target.host_explicit,
            program_environment: settings.inherit_environment || !settings.environment.is_empty(),
            wasi_preopen: target.wasi_preopen.is_some(),
            jit_symbols: !jit.allowed_jit_symbols.is_empty(),
        },
    )
    .unwrap_or_else(|problem| reject(problem));
    let entry = reml_driver::select_entry(
        resolved.canonical_target,
        target.entry_model,
        project
            .context
            .as_ref()
            .and_then(|project| project.execution_entry),
    )
    .unwrap_or_else(|problem| reject(problem));
    let (target_name, target_contract) =
        reml_driver::target_contract(&resolved.requested_target, entry.value, build_only)
            .unwrap_or_else(|code| super::fail(code.into()));
    let selection = ExecutionSelection {
        target: SelectedExecutionValue::new(resolved.canonical_target, resolved.source),
        engine,
        profile: SelectedExecutionValue::new(profile, profile_source),
        entry,
        host: SelectedExecutionValue::new(
            target_contract.host_profile,
            if target.host_explicit {
                ExecutionSelectionSource::Cli
            } else if build_only {
                ExecutionSelectionSource::Default
            } else {
                ExecutionSelectionSource::Target
            },
        ),
    };
    let has_resource_limits = resources.memory.is_some() || resources.cpu.is_some();
    let is_wasm = matches!(
        target_name.as_str(),
        "wasm32-unknown-unknown" | "wasm32-wasip2"
    );
    let native_parallel = !build_only
        && event_engine == ExecutionEngineId::Aot
        && resolved.requested_target == "native"
        && artifact.native_aot.backend == reml_execution::native_aot::NativeBackend::Llvm;
    let supports_resource_limits = !build_only
        && (event_engine == ExecutionEngineId::Mir
            || (is_wasm && event_engine == ExecutionEngineId::Aot));
    if has_resource_limits
        && !(supports_resource_limits || (native_parallel && resources.memory.is_none()))
    {
        reject(reml_driver::problem(
            "execution.resources.unsupported",
            "MIR と Wasmtime は資源制限を受け付けます。ネイティブ LLVM AOT は並列処理用の --cpu-quota を受け付けます",
            &["--memory-limit", "--cpu-quota"],
        ));
    }
    let baselines = if build_only {
        Default::default()
    } else {
        reml_runtime_core::resource_limits::host_baselines()
    };
    let limits =
        resources::resolve(&resources, baselines).unwrap_or_else(|problem| reject(problem));
    if let Some(cpu) = limits.cpu.as_ref().filter(|_| native_parallel) {
        settings.environment.insert(
            "REML_PARALLEL_CPU_SLOTS".into(),
            cpu.scheduler_slots.to_string(),
        );
    }
    let memory_bytes = limits.memory.as_ref().map(|memory| memory.hard_bytes);
    let wasm_memory_bytes = if is_wasm {
        memory_bytes.map(|bytes| {
            usize::try_from(bytes).unwrap_or_else(|_| {
                reject(reml_driver::problem(
                    "execution.resources.invalid_limit",
                    "指定したメモリ容量を実行ホストで表現できません",
                    &["--memory-limit"],
                ))
            })
        })
    } else {
        None
    };
    if event_engine == ExecutionEngineId::Mir {
        if let Some(bytes) = memory_bytes {
            mir_resource.mir_max_allocation_bytes = if mir_resource.explicit_allocation_budget {
                mir_resource.mir_max_allocation_bytes.min(bytes)
            } else {
                bytes
            };
        }
    }
    let applied_mir_bytes = mir_resource.mir_max_allocation_bytes;
    let source::PreparedSource {
        mut input,
        guard,
        identity,
    } = source::prepare(source, &project, &resolved.workspace, build_only);
    if let Some(profile) = &resolved.resolution.profile {
        input.frontend_arguments.extend([
            "--resolved-target-profile".into(),
            serde_json::to_string(profile).expect("target profile serialization"),
        ]);
    }
    if let Some(directory) = &artifact.cache_directory {
        input.frontend_arguments.extend([
            "--comptime-cache-dir".into(),
            directory.join("comptime").to_string_lossy().into_owned(),
            "--comptime-target".into(),
            target_name.clone(),
        ]);
        if event_engine == ExecutionEngineId::Mir {
            // The other engines pass the directory along with their own artifacts.
            input.frontend_arguments.extend([
                "--incremental-cache-dir".into(),
                reml_contracts::cache_root::checked_modules(directory.clone())
                    .to_string_lossy()
                    .into_owned(),
            ]);
        }
    }
    output::start_events(&output, selection);
    let request_identity = output::request_identity(
        event_engine,
        &settings,
        &target_contract,
        &resolved.resolution,
        &identity,
        has_resource_limits.then_some(&resources),
    );
    artifact::check_traits(&artifact);
    let profile_identity = output::profile_identity(&settings);
    let build = artifact::build_policy(
        &mut artifact,
        &input.source,
        &resolved,
        build_profile,
        build_only,
        entry.value,
    );
    let mut project_inputs = if build.only {
        project
            .context
            .as_ref()
            .map(reml_execution::project::capture_build_inputs)
            .transpose()
            .unwrap_or_else(|error| super::command_failed(error))
    } else {
        None
    };
    if let Some(inputs) = &mut project_inputs {
        let dependencies = artifact.dependencies.as_slice();
        let (linked_dependencies, build_dependencies) = if build.artifact_kind
            == Some(reml_contracts::build::BuildArtifactKind::WasiCommandComponent)
        {
            (dependencies, &[][..])
        } else {
            (&[][..], dependencies)
        };
        let linked = linked_dependencies
            .iter()
            .chain(&artifact.trait_code_artifacts);
        let metadata = build_dependencies
            .iter()
            .chain(&artifact.trait_lock)
            .chain(&artifact.trait_artifacts);
        reml_execution::project::add_external_files(
            inputs,
            "linked",
            linked.map(std::path::PathBuf::as_path),
        )
        .and_then(|()| {
            reml_execution::project::add_external_files(
                inputs,
                "external",
                metadata.map(std::path::PathBuf::as_path),
            )
        })
        .unwrap_or_else(|error| super::command_failed(error));
    }
    let optimization = artifact.optimization.clone();
    let locale_inputs = project
        .context
        .as_ref()
        .and_then(|context| context.official_locale.as_ref())
        .map(|locale| {
            locale
                .prepare_trait_inputs(&mut artifact.trait_lock, &mut artifact.trait_artifacts)
                .unwrap_or_else(|error| super::command_failed(error))
        });
    if let Some(inputs) = &locale_inputs {
        register_inline_temporary(Some(inputs.path()));
    }
    let engine_target =
        target::EngineTarget::new(target, resolved.requested_target, target_name, entry.value);
    let mut outcome = match event_engine {
        ExecutionEngineId::Aot => aot::run(
            input,
            settings,
            artifact,
            engine_target,
            &build,
            &resolved.stdlib_revision,
            locale_inputs.as_ref().map(tempfile::TempDir::path),
            wasm_memory_bytes,
        ),
        ExecutionEngineId::LlvmJit => jit::run(input, settings, artifact, engine_target, jit),
        ExecutionEngineId::CraneliftJit => {
            cranelift_jit::run(input, settings, artifact, engine_target)
        }
        ExecutionEngineId::Mir => mir::run(
            input,
            settings,
            artifact,
            engine_target,
            &jit,
            mir::MirConfiguration {
                resource: mir_resource,
                debug: mir_debug,
                baselines,
                profiling,
            },
        ),
    };
    if has_resource_limits {
        let mut audit = limits.audit();
        audit["consumer"] = serde_json::json!(if native_parallel {
            "native_parallel"
        } else if is_wasm {
            "wasmtime"
        } else {
            "mir"
        });
        if let Some(bytes) = wasm_memory_bytes {
            audit["memory_limit_bytes"] = serde_json::json!(bytes);
        } else if memory_bytes.is_some() {
            audit["allocation_limit_bytes"] = serde_json::json!(applied_mir_bytes);
        }
        if let Some(cpu) = &limits.cpu {
            audit["applied_scheduler_slots"] = serde_json::json!(if native_parallel {
                cpu.scheduler_slots
            } else {
                1
            });
        }
        for diagnostic in &mut outcome.diagnostics {
            if diagnostic.code == "execution.wasm.resource_limit"
                || diagnostic.code == "execution.mir.budget_exhausted"
            {
                diagnostic
                    .details
                    .insert("resource_limits".into(), audit.clone());
            }
        }
        outcome.audit.push(audit);
    }
    drop(guard);
    drop(locale_inputs);
    register_inline_temporary(None);
    output::finish(
        outcome,
        output,
        output::Provenance {
            selection,
            target_contract,
            target_resolution: resolved.resolution,
            source_identity: identity,
            request_identity,
            profile_identity,
        },
        output::BuildMetadata {
            policy: build,
            project_context: project.context,
            stdlib_revision: resolved.stdlib_revision,
            optimization,
            project_inputs,
        },
        event_engine,
        profile,
    );
}
