//! Runs code generation and verification for validated MIR and assembles the snapshot.
use super::{
    BackendDiffSnapshot, BackendFunctionRecord, MirModuleSpec, MirSnapshotError,
    SnapshotRunConfigOptions,
};
use crate::codegen::{
    CodegenContext, LoggingWitnesses, MirExprKind, MirFunction, ModuleBindingInfo, ModuleIr,
};
use crate::debug_metadata::{apply_debug_metadata_to_snapshot, DebugSnapshotInput};
use crate::diagnostics::LoweringDiagnostic;
use crate::ffi_lowering::FfiCallSignature;
use crate::target_diagnostics::RunConfigTarget;
use crate::target_machine::{
    CodeModel, DataLayoutSpec, OptimizationLevel, RelocModel, TargetMachine, TargetMachineBuilder,
    Triple, WindowsToolchainConfig,
};
use crate::type_mapping::RemlType;
use crate::verify::{VerificationResult, Verifier};
use reml_mir::c_scalar::{CIntegerDataModel, CIntegerType};
use reml_mir::{
    MirDebugInfo as SharedDebugInfo, MirExternBinding as SharedExternBinding,
    MirModuleBinding as MirModuleBindingJson, MirSumType,
};
use serde_json::Value;
use std::collections::HashMap;

/// フロントエンドが選んだ変換メソッドを、ログのABI loweringで参照できるようにする。
fn collect_logging_witnesses(spec: &MirModuleSpec) -> LoggingWitnesses {
    spec.dict_refs
        .iter()
        .filter_map(|reference| {
            let witness = reference.witness.as_ref()?;
            if witness.trait_definition_package != "stdlib" {
                return None;
            }
            let (symbol, method) = match witness.trait_declaration_id.as_str() {
                "std.observability::LogValue" => {
                    ("reml_std_observability_log_field_v1", "to_log_value")
                }
                "std.errors::IntoDiagnostic" => {
                    ("reml_std_observability_log_error_v1", "into_diagnostic")
                }
                _ => return None,
            };
            let slot = witness
                .method_slots
                .iter()
                .find(|slot| slot.name == method)?;
            let ty = reference.ty.as_ref()?;
            Some(((symbol, ty.clone()), slot.implementation.clone()))
        })
        .collect()
}
/// Collects and registers JSON definitions for module bindings.
fn collect_module_bindings(
    bindings: &[MirModuleBindingJson],
) -> HashMap<String, ModuleBindingInfo> {
    let mut map = HashMap::new();
    for binding in bindings {
        let ty = binding.ty.clone();
        let function = binding.function.clone();
        map.insert(
            binding.name.clone(),
            ModuleBindingInfo {
                function,
                ty,
                assigned: false,
            },
        );
    }
    map
}

/// Extracts target information from run configuration extensions.
fn extract_run_config_target(run_config: &Value) -> Option<RunConfigTarget> {
    let run_config_map = run_config.as_object()?;
    let extensions = run_config_map.get("extensions")?.as_object()?;
    let target = extensions.get("target")?.as_object()?;
    let requested = target.get("requested")?.as_object()?;
    let os = requested.get("os")?.as_str()?.to_string();
    let family = requested.get("family")?.as_str()?.to_string();
    let arch = requested.get("arch")?.as_str()?.to_string();
    let abi = requested
        .get("abi")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let vendor = requested
        .get("vendor")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let env = requested
        .get("env")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let profile_id = target
        .get("profile_id")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let triple = target
        .get("triple")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let stdlib_version = target
        .get("stdlib_version")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let runtime_revision = target
        .get("runtime_revision")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let features = string_array(requested.get("features"));
    let capabilities = string_array(requested.get("capabilities"));
    let diagnostics = requested
        .get("diagnostics")
        .and_then(Value::as_bool)
        .or_else(|| target.get("diagnostics").and_then(Value::as_bool))
        .unwrap_or(true);
    let extra = target
        .get("extra")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| value.as_str().map(|val| (key.clone(), val.to_string())))
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default();
    Some(RunConfigTarget {
        os,
        family,
        arch,
        abi,
        vendor,
        env,
        profile_id,
        triple,
        features,
        feature_requirements: Vec::new(),
        capabilities,
        stdlib_version,
        runtime_revision,
        diagnostics,
        extra,
    })
}

pub(super) fn generate_snapshot_with_run_config(
    module_name: impl Into<String>,
    target_machine: TargetMachine,
    runtime_symbols: Vec<String>,
    metadata: Vec<String>,
    mut functions: Vec<MirFunction>,
    mut options: SnapshotRunConfigOptions,
) -> BackendDiffSnapshot {
    let module_name = module_name.into();
    let sum_types = std::mem::take(&mut options.sum_types);
    let sync_owner_types = std::mem::take(&mut options.sync_owner_types);
    let source_map = options.source_map.clone();
    let mut codegen = initialize_codegen(&target_machine, runtime_symbols, options);
    codegen.register_declared_sums(&sum_types);
    codegen.pass_unboxed_values(&mut functions);
    codegen.own_storage_temporaries(&mut functions);
    emit_registered_functions(
        &mut codegen,
        &functions,
        &sum_types,
        sync_owner_types,
        metadata,
    );
    let module = codegen.finish_module(module_name.clone());
    let verification = Verifier::new().verify_module(&module);
    snapshot_from_verified_module(module_name, module, verification, source_map.as_ref())
}

pub(super) fn generate_snapshot_from_spec(
    mut spec: MirModuleSpec,
    target_machine: TargetMachine,
    runtime_symbols: Vec<String>,
    metadata: Vec<String>,
    module_default: String,
) -> Result<BackendDiffSnapshot, MirSnapshotError> {
    let mut target_externs = spec.externs.clone();
    project_extern_c_integers(&mut target_externs, &target_machine);
    let mut todo_diagnostics = spec.collect_target_todo_diagnostics(&target_externs);
    spec.externs = target_externs;
    append_extern_target_diagnostics(&spec, target_machine.triple, &mut todo_diagnostics);
    adapt_wasm_extern_diagnostics(&spec.externs, &target_machine, &mut todo_diagnostics);
    if target_machine.is_wasm() && spec.takes_function_address() {
        todo_diagnostics.push(
            "target.wasm.function_address_unsupported: Reml の関数を C の関数ポインタにできるのは、ネイティブの対象だけです"
                .into(),
        );
    }
    if target_machine.is_wasm() && !spec.c_structs.is_empty() {
        todo_diagnostics.push("target.wasm.c_struct_unsupported: C 構造体を生成できません".into());
    }
    let mut mapping = crate::TypeMappingContext::for_target(&target_machine);
    let c_abi_source = if mapping.register_c_structs(&spec.c_structs).is_ok() {
        match super::aggregate_ffi::source(&spec, &mapping) {
            Ok(source) => source,
            Err(error) => {
                todo_diagnostics.push(format!("backend.mir.extern.struct_by_value_invalid: {error}"));
                None
            }
        }
    } else {
        None
    };
    let todo_lowering_diagnostics = todo_diagnostics
        .iter()
        .cloned()
        .map(LoweringDiagnostic::from_legacy_todo)
        .collect::<Vec<_>>();
    let run_config_target = spec.run_config.as_ref().and_then(extract_run_config_target);
    let module_name = spec
        .module
        .clone()
        .unwrap_or_else(|| module_default.clone());
    let mut runtime_symbols = runtime_symbols;
    runtime_symbols.extend(spec.runtime_symbols.iter().cloned());
    let mut metadata = metadata;
    metadata.extend(spec.metadata.iter().cloned());
    let mut module_bindings = collect_module_bindings(&spec.module_bindings);
    let module_init_name = if module_bindings.is_empty() {
        None
    } else {
        Some("__reml_module_init".to_string())
    };
    let plugin_bootstrap = spec.plugin_bootstrap.clone();
    let debug = spec.debug.clone();
    let sum_types = spec.sum_types.clone();
    let c_structs = spec.c_structs.clone();
    let sync_owner_types = spec.sync_owner_types.clone();
    let logging_witnesses = collect_logging_witnesses(&spec);
    let native_test_harness = !target_machine.is_wasm()
        && spec.test_descriptors.len() == 1
        && spec.test_descriptors[0].harness_symbol == "main";
    let graphics_provider_mask =
        spec.graphics_profiles
            .iter()
            .fold(0, |mask, (package, provider)| {
                mask | reml_contracts::stdlib::v3::graphics_provider_mask(package, *provider)
            });
    let mut functions = spec.into_functions()?;
    crate::codegen::omit_unused_factory_layouts(&mut functions);
    crate::codegen::module_binding::mark_assigned(&mut module_bindings, &functions);
    let mut snapshot = generate_snapshot_with_run_config(
        module_name,
        target_machine,
        runtime_symbols,
        metadata,
        functions.clone(),
        SnapshotRunConfigOptions {
            module_bindings,
            module_init_name,
            run_config: run_config_target,
            plugin_bootstrap,
            sum_types,
            c_structs,
            sync_owner_types,
            source_map: debug.clone(),
            logging_witnesses,
            native_test_harness,
            graphics_provider_mask,
        },
    );
    snapshot.c_abi_source = c_abi_source;
    apply_snapshot_diagnostics(
        &mut snapshot,
        debug.as_ref(),
        &functions,
        todo_diagnostics,
        todo_lowering_diagnostics,
    );
    Ok(snapshot)
}

fn project_extern_c_integers(externs: &mut [SharedExternBinding], target: &TargetMachine) {
    if !matches!(
        target.triple,
        Triple::AppleDarwinArm64 | Triple::LinuxGNU | Triple::WindowsMSVC
    ) {
        return;
    }
    let Some(model) = CIntegerDataModel::for_target(target.triple.as_str()) else {
        return;
    };
    if target.data_layout.pointer_size_bits(0) != u32::from(model.pointer_bits) {
        return;
    }
    for binding in externs
        .iter_mut()
        .filter(|binding| binding.abi == reml_mir::MirExternAbi::C)
    {
        let parameters = binding.params.iter_mut().map(|parameter| &mut parameter.ty);
        for token in parameters.chain(binding.return_type.iter_mut()) {
            if let Some(ty) = CIntegerType::from_mir_token(token) {
                *token = model.integer(ty).label();
            }
        }
    }
}

fn initialize_codegen(
    target_machine: &TargetMachine,
    runtime_symbols: Vec<String>,
    options: SnapshotRunConfigOptions,
) -> CodegenContext {
    let SnapshotRunConfigOptions {
        module_bindings,
        module_init_name,
        run_config,
        plugin_bootstrap,
        c_structs,
        source_map,
        logging_witnesses,
        native_test_harness,
        graphics_provider_mask,
        ..
    } = options;
    let mut codegen = CodegenContext::new(target_machine.clone(), runtime_symbols);
    codegen.register_c_structs(&c_structs);
    codegen.set_source_map(source_map);
    codegen.set_logging_witnesses(logging_witnesses);
    codegen.set_native_test_harness(native_test_harness);
    codegen.set_graphics_provider_mask(graphics_provider_mask);
    if let Some(run_config) = run_config {
        let context = codegen.target_context().clone().with_run_config(run_config);
        codegen.set_target_context(context);
    }
    if !module_bindings.is_empty() {
        codegen.set_module_bindings(module_bindings);
    }
    codegen.set_module_init_name(module_init_name);
    let plugin_bootstrap_json = plugin_bootstrap
        .into_iter()
        .map(|value| serde_json::to_string(&value).expect("validated plugin bootstrap serializes"))
        .collect::<Vec<_>>();
    codegen.set_plugin_bootstrap_json(plugin_bootstrap_json);
    codegen
}

fn emit_registered_functions(
    codegen: &mut CodegenContext,
    functions: &[MirFunction],
    sum_types: &[MirSumType],
    sync_owner_types: Vec<String>,
    metadata: Vec<String>,
) {
    let captures_c_borrow_grant =
        functions
            .iter()
            .flat_map(|function| &function.exprs)
            .any(|expr| match &expr.kind {
                MirExprKind::ExternCallee {
                    pointer_arguments, ..
                } => pointer_arguments
                    .iter()
                    .any(|(_, parameter)| parameter.is_borrowed()),
                _ => false,
            });
    codegen.set_capture_c_borrow_grant(captures_c_borrow_grant);
    codegen.preload_declared_ctor_registry(functions, sum_types);
    codegen.register_sync_owner_types(sync_owner_types);
    codegen.preload_function_names(functions);
    codegen.preload_function_signatures(functions);
    codegen.preload_record_layouts(functions);
    codegen.preload_function_return_types(functions);
    codegen.register_generic_templates(functions);
    metadata
        .into_iter()
        .for_each(|entry| codegen.with_metadata(entry));
    for function in functions {
        codegen.emit_function(function);
    }
    codegen.emit_generic_instances();
}

fn snapshot_from_verified_module(
    module_name: String,
    module: ModuleIr,
    verification: VerificationResult,
    source_map: Option<&SharedDebugInfo>,
) -> BackendDiffSnapshot {
    BackendDiffSnapshot {
        module_name,
        target_triple: module.target.triple.to_string(),
        backend_abi: module.target.backend_abi().to_string(),
        data_layout: module.target.data_layout.description.clone(),
        windows_toolchain: module
            .windows_toolchain
            .as_ref()
            .map(|cfg| cfg.toolchain_name.clone()),
        llvm_decls: module.llvm_decls.clone(),
        llvm_globals: module.llvm_globals.clone(),
        functions: module
            .functions
            .iter()
            .map(BackendFunctionRecord::from_generated)
            .collect(),
        diagnostics: verification
            .diagnostics
            .into_iter()
            .map(|diag| {
                let location = source_map.and_then(|map| {
                    let function = diag.extensions.get("mir.function")?;
                    let expr = diag.extensions.get("mir.expr_id")?.parse().ok()?;
                    crate::debug_metadata::mir_expr_source_location(map, function, expr)
                });
                if let Some((path, line, column)) = location {
                    format!(
                        "{}.{}: {path}:{line}:{column}: {}",
                        diag.domain, diag.code, diag.message
                    )
                } else {
                    format!("{}.{}: {}", diag.domain, diag.code, diag.message)
                }
            })
            .collect(),
        lowering_diagnostics: module.lowering_diagnostics.clone(),
        audit_entries: verification
            .audit_log
            .entries
            .into_iter()
            .map(|entry| format!("{}={}", entry.key, entry.value))
            .collect(),
        c_abi_source: None,
        bridge_metadata: module.bridge_metadata.snapshot_entries(),
        passed: verification.passed,
    }
}

pub(super) fn append_extern_target_diagnostics(
    spec: &MirModuleSpec,
    triple: Triple,
    todo_diagnostics: &mut Vec<String>,
) {
    for extern_decl in &spec.externs {
        if extern_decl.varargs && triple != Triple::AppleDarwinArm64 {
            todo_diagnostics.push(format!(
                "backend.mir.extern.varargs_target_unsupported: name={} target={}",
                extern_decl.name, triple.as_str()
            ));
        }
        if triple != Triple::AppleDarwinArm64 && extern_decl.ownership_contracts.iter().any(|contract|
            contract.lifetime.as_deref() == Some(reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME))
        {
            todo_diagnostics.push(format!(
                "backend.mir.extern.retained_callback_target_unsupported: name={} target={}",
                extern_decl.name, triple.as_str()
            ));
        }
        if super::aggregate_ffi::AggregateCall::describe(extern_decl, &spec.c_structs).is_some()
            && !matches!(triple, Triple::AppleDarwinArm64 | Triple::LinuxGNU | Triple::WindowsMSVC)
        {
            todo_diagnostics.push(format!(
                "backend.mir.extern.struct_by_value_target_unsupported: name={} target={}",
                extern_decl.name,
                triple.as_str()
            ));
        }
        if triple != Triple::AppleDarwinArm64
            && extern_decl.params.iter().enumerate().any(|(index, _)| {
                matches!(
                    super::extern_parameter(extern_decl, index, &spec.c_structs),
                    Some(
                        reml_mir::c_scalar::CParameterType::BorrowedStruct(_)
                            | reml_mir::c_scalar::CParameterType::BorrowedStructValue(_)
                    )
                )
            })
        {
            todo_diagnostics.push(format!(
                "backend.mir.extern.struct_borrow_target_unsupported: name={} target={}",
                extern_decl.name,
                triple.as_str()
            ));
        }
        if triple != Triple::AppleDarwinArm64
            && extern_decl.ownership_contracts.iter().any(|contract| contract.buffer.is_some())
        {
            todo_diagnostics.push(format!(
                "backend.mir.extern.buffer_target_unsupported: name={} target={}",
                extern_decl.name,
                triple.as_str()
            ));
        }
        if let Some(target) = extern_decl.target.as_deref() {
            if target != triple.as_str() {
                todo_diagnostics.push(format!(
                    "backend.mir.extern.target_mismatch: name={} expected={} actual={}",
                    extern_decl.name,
                    target,
                    triple.as_str()
                ));
            }
        }
        if let Some(callconv) = extern_decl.calling_convention.as_deref() {
            let compatible = match callconv {
                "c" | "system" => true,
                "aapcs64" => matches!(triple, Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64),
                "win64" => matches!(triple, Triple::WindowsMSVC),
                _ => false,
            };
            if !compatible {
                todo_diagnostics.push(format!(
                    "backend.mir.extern.callconv_target_mismatch: name={} callconv={} target={}",
                    extern_decl.name,
                    callconv,
                    triple.as_str()
                ));
            }
        }
    }
    if !matches!(
        triple,
        Triple::AppleDarwin | Triple::AppleDarwinArm64 | Triple::LinuxGNU | Triple::LinuxGNUArm64
    ) && spec.uses_callback_api()
    {
        todo_diagnostics.push(format!(
            "backend.mir.extern.callback_target_unsupported: target={}",
            triple.as_str()
        ));
    }
}

fn adapt_wasm_extern_diagnostics(
    externs: &[SharedExternBinding],
    target_machine: &TargetMachine,
    todo_diagnostics: &mut Vec<String>,
) {
    if target_machine.is_wasm() && !externs.is_empty() {
        todo_diagnostics.retain(|diagnostic| {
            !diagnostic.starts_with("backend.mir.extern.signature_contract_missing:")
        });
        todo_diagnostics.extend(externs.iter().map(|extern_decl| {
            format!(
                "target.wasm.native_ffi_unsupported: name={} symbol={} abi={:?}",
                extern_decl.name, extern_decl.symbol, extern_decl.abi
            )
        }));
    }
}

fn apply_snapshot_diagnostics(
    snapshot: &mut BackendDiffSnapshot,
    debug: Option<&SharedDebugInfo>,
    functions: &[MirFunction],
    todo_diagnostics: Vec<String>,
    todo_lowering_diagnostics: Vec<LoweringDiagnostic>,
) {
    apply_debug_metadata_to_snapshot(snapshot, DebugSnapshotInput { debug, functions });
    snapshot.diagnostics.extend(todo_diagnostics);
    snapshot
        .lowering_diagnostics
        .extend(todo_lowering_diagnostics);
    snapshot.passed = snapshot.passed
        && !snapshot
            .lowering_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.publish_blocking);
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

pub(super) fn generate_w3_snapshot() -> BackendDiffSnapshot {
    generate_w3_snapshot_with_platform(crate::target_diagnostics::PlatformInfo::detect())
}

pub(super) fn generate_w3_snapshot_with_platform(
    platform_info: crate::target_diagnostics::PlatformInfo,
) -> BackendDiffSnapshot {
    let target_machine = w3_target_machine();
    let mut codegen = CodegenContext::new(
        target_machine.clone(),
        vec![
            "mem_alloc".into(),
            "inc_ref".into(),
            "dec_ref".into(),
            "panic".into(),
        ],
    );
    codegen.with_metadata("phase=W3");
    codegen.with_metadata("runtime=llvm");

    let entry = w3_entry_function();
    let _ = codegen.emit_function(&entry);
    let mut module = codegen.finish_module("reml_backend_module");
    module.target_context.platform_info = platform_info;
    let verification = Verifier::new().verify_module(&module);

    snapshot_from_verified_module(module.name.clone(), module, verification, None)
}

fn w3_target_machine() -> TargetMachine {
    let windows_toolchain = WindowsToolchainConfig {
        toolchain_name: "msvc-llvm-19.1.1".into(),
        llc_path: "C:\\llvm-19.1.1\\bin\\llc.exe".into(),
        opt_path: "C:\\llvm-19.1.1\\bin\\opt.exe".into(),
    };
    TargetMachineBuilder::new()
        .with_triple(Triple::WindowsMSVC)
        .with_cpu("x86-64")
        .with_features("+sse4.2,+popcnt")
        .with_relocation_model(RelocModel::Static)
        .with_code_model(CodeModel::Large)
        .with_optimization_level(OptimizationLevel::O2)
        .with_data_layout(DataLayoutSpec::new(
            "e-m:w-p:64:64-f64:64:64-v128:128:128-a:0:64",
        ))
        .with_windows_toolchain(windows_toolchain.clone())
        .build()
}

fn w3_entry_function() -> MirFunction {
    MirFunction::new("@k__main", "ccc")
        .with_param(RemlType::Pointer)
        .with_param(RemlType::I64)
        .with_return(RemlType::I32)
        .with_attribute("nounwind")
        .with_attribute("uwtable")
        .with_ffi_call(FfiCallSignature {
            name: "mem_alloc".into(),
            calling_conv: "ccc".into(),
            args: vec![RemlType::I64],
            ret: Some(RemlType::Pointer),
            variadic: false,
            ownership_contracts: Vec::new(),
        })
        .with_ffi_call(FfiCallSignature {
            name: "panic".into(),
            calling_conv: "ccc".into(),
            args: vec![RemlType::String],
            ret: None,
            variadic: false,
            ownership_contracts: Vec::new(),
        })
}
