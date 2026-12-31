//! Uses Cranelift to emit native objects directly for the host.

use super::{
    callback, cleanup_marker_symbol, CParameterType, CReturnType, CScalarType, Comparison,
    FloatArithmetic, FloatCast, Operation, Program, ScalarType, SourceMetadataKind, StringRuntime,
    Terminator, FIXED_ARRAY_WRITE,
};
use crate::native_aot::NativeAotTarget;
use cranelift_codegen::ir::{
    condcodes::{FloatCC, IntCC},
    immediates::{Ieee32, Ieee64},
    types, AbiParam, Inst, InstBuilder, MemFlagsData, StackSlot, StackSlotData, StackSlotKind,
    Type, Value,
};
use cranelift_codegen::{
    isa,
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{default_libcall_names, DataDescription, DataId, FuncId, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::{collections::BTreeMap, error::Error};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_aot::scalar::FixedIntegerType;
    use cranelift_codegen::ir::ArgumentExtension;

    #[test]
    fn windows_x64_uses_the_msvc_c_abi_for_narrow_types() {
        let target = NativeAotTarget::WindowsX64;
        for signed in [false, true] {
            for bits in [8, 16] {
                let ty = CScalarType::Integer(FixedIntegerType { bits, signed });
                assert_eq!(extern_param(ty, target).extension, ArgumentExtension::None);
            }
        }
        assert_eq!(
            extern_param(CScalarType::Bool, target).extension,
            ArgumentExtension::Uext
        );
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn windows_x64_emits_coff() {
        use crate::native_aot::scalar::{Function, INT64};
        let mut main = Function::new(Vec::new(), ScalarType::Int(INT64));
        let result = main.value(ScalarType::Int(INT64));
        main.blocks[0]
            .operations
            .push(Operation::Constant(result, 42));
        main.blocks[0].terminator = Some(Terminator::Return(result));
        let program = Program {
            functions: vec![main],
            externs: Vec::new(),
            c_function_pointers: Vec::new(),
            main: 0,
            strings: Vec::new(),
            pattern_tables: Vec::new(),
            globals: Vec::new(),
            launch_capabilities_slot: None,
            has_panic: false,
        };
        let object = emit(&program, NativeAotTarget::WindowsX64, "2").unwrap();
        assert_eq!(&object[..2], &0x8664u16.to_le_bytes());
    }

    #[cfg(feature = "cranelift-jit")]
    #[test]
    fn jit_executes_scalar_main_and_600_func_chain() {
        use crate::native_aot::scalar::{Function, INT64};
        use std::time::Instant;

        let target = NativeAotTarget::host().expect("supported host target");

        // 1. Minimal constant main -> 42
        let mut main = Function::new(Vec::new(), ScalarType::Int(INT64));
        let result = main.value(ScalarType::Int(INT64));
        main.blocks[0]
            .operations
            .push(Operation::Constant(result, 42));
        main.blocks[0].terminator = Some(Terminator::Return(result));
        let minimal = Program {
            functions: vec![main],
            externs: Vec::new(),
            c_function_pointers: Vec::new(),
            main: 0,
            strings: Vec::new(),
            pattern_tables: Vec::new(),
            globals: Vec::new(),
            launch_capabilities_slot: None,
            has_panic: false,
        };
        assert_eq!(run_jit(&minimal, target, "0").unwrap(), 42);

        // 2. 600-function chain (matches synth_30m_20f function count)
        let mut functions = Vec::with_capacity(601);
        for i in 0..600usize {
            let mut f = Function::new(vec![ScalarType::Int(INT64)], ScalarType::Int(INT64));
            let arg = 0;
            let res = if i == 0 {
                let c = f.value(ScalarType::Int(INT64));
                f.blocks[0].operations.push(Operation::Constant(c, 42));
                c
            } else {
                let prev = f.value(ScalarType::Int(INT64));
                f.blocks[0]
                    .operations
                    .push(Operation::Call(prev, i - 1, vec![arg]));
                prev
            };
            f.blocks[0].terminator = Some(Terminator::Return(res));
            functions.push(f);
        }
        let mut entry = Function::new(Vec::new(), ScalarType::Int(INT64));
        let x = entry.value(ScalarType::Int(INT64));
        entry.blocks[0].operations.push(Operation::Constant(x, 41));
        let ret = entry.value(ScalarType::Int(INT64));
        entry.blocks[0]
            .operations
            .push(Operation::Call(ret, 599, vec![x]));
        entry.blocks[0].terminator = Some(Terminator::Return(ret));
        functions.push(entry);

        let chain = Program {
            functions,
            externs: Vec::new(),
            c_function_pointers: Vec::new(),
            main: 600,
            strings: Vec::new(),
            pattern_tables: Vec::new(),
            globals: Vec::new(),
            launch_capabilities_slot: None,
            has_panic: false,
        };
        for opt in ["0", "2"] {
            let t0 = Instant::now();
            let obj = emit(&chain, target, opt).unwrap();
            let emit_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let t1 = Instant::now();
            let code = run_jit(&chain, target, opt).unwrap();
            let jit_ms = t1.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(code, 42);
            eprintln!(
                "[CRANELIFT-JIT-BENCH] opt=O{opt} funcs=601 obj_bytes={} object_emit_ms={emit_ms:.2} jit_compile_and_run_ms={jit_ms:.2}",
                obj.len()
            );
        }
    }

    #[cfg(feature = "cranelift-jit")]
    #[test]
    fn validate_jit_symbols_rejects_disallowed_imports() {
        assert!(validate_jit_symbols(
            &["reml_effect_stack_set_stack_base".to_string()],
            &["reml_effect_stack_set_stack_base"],
        )
        .is_ok());
        let err = validate_jit_symbols(
            &["reml_effect_stack_set_stack_base".to_string(), "system".to_string()],
            &["reml_effect_stack_set_stack_base"],
        )
        .unwrap_err();
        assert_eq!(err, vec!["system".to_string()]);
    }

    #[cfg(feature = "cranelift-jit")]
    #[test]
    #[ignore]
    fn survey_execution_examples_through_cranelift_jit() {
        use std::path::Path;
        use std::process::Command;

        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
        let frontend = repo_root.join("compiler/frontend/target/release/reml_frontend");
        let examples_dir = repo_root.join("tests/examples/execution");
        let temp = tempfile::tempdir().unwrap();

        let mut files: Vec<_> = std::fs::read_dir(&examples_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("reml"))
            .collect();
        files.sort();

        let mut passed = 0usize;
        let mut failed = 0usize;
        for file in files {
            let stem = file.file_stem().unwrap().to_string_lossy();
            let mir = temp.path().join(format!("{stem}.mir.json"));
            let status = Command::new(&frontend)
                .args(["--emit-mir"])
                .arg(&mir)
                .arg(&file)
                .output()
                .unwrap();
            if !status.status.success() {
                eprintln!("[FE-FAIL] {stem}");
                failed += 1;
                continue;
            }
            if stem == "mlir_loop_panic_defer" {
                let reml_bin = repo_root.join("tools/reml/target/debug/reml");
                if reml_bin.is_file() {
                    let res = crate::native_aot::run_cranelift_jit_isolated(
                        &reml_bin,
                        &mir,
                        "0",
                        Some(5000),
                    )
                    .unwrap();
                    let stderr = String::from_utf8_lossy(&res.stderr);
                    if res.status.code() == Some(1)
                        && stderr.contains("REML_PANIC_DIAGNOSTIC_V1")
                    {
                        eprintln!("[PASS-ISOLATED-PANIC] {stem} rc=1");
                        passed += 1;
                    } else {
                        eprintln!(
                            "[FAIL] {stem}: unexpected isolated exit {:?} stderr={}",
                            res.status.code(),
                            stderr.trim()
                        );
                        failed += 1;
                    }
                } else {
                    eprintln!("[SKIP-PROCESS-EXIT] {stem}");
                }
                continue;
            }
            match crate::native_aot::run_cranelift_jit(&mir, "0") {
                Ok(code) => {
                    eprintln!("[PASS] {stem} rc={code}");
                    passed += 1;
                }
                Err(err) => {
                    let msg = match err {
                        crate::native_aot::CodegenError::Unsupported(m) => {
                            format!("Unsupported: {m}")
                        }
                        crate::native_aot::CodegenError::Failed(m) => format!("Failed: {m}"),
                    };
                    eprintln!("[FAIL] {stem}: {msg}");
                    failed += 1;
                }
            }
        }
        eprintln!("[SURVEY-TOTAL] passed={passed} failed={failed}");
    }
}

pub(super) fn emit(
    program: &Program,
    target: NativeAotTarget,
    optimization: &str,
) -> Result<Vec<u8>, String> {
    generate(program, target, optimization)
        .map_err(|error| format!("Cranelift のオブジェクト生成: {error}"))
}

#[cfg(feature = "cranelift-jit")]
pub(super) fn run_jit(
    program: &Program,
    target: NativeAotTarget,
    optimization: &str,
) -> Result<i32, String> {
    run_jit_inner(program, target, optimization)
        .map_err(|error| format!("Cranelift JIT 実行: {error}"))
}

fn scalar_type(ty: ScalarType) -> Type {
    match ty {
        ScalarType::Float32 => types::F32,
        ScalarType::Float64 => types::F64,
        _ => types::I64,
    }
}

fn extern_type(ty: CScalarType) -> Type {
    match ty {
        CScalarType::Integer(integer) if integer.bits == 8 => types::I8,
        CScalarType::Integer(integer) if integer.bits == 16 => types::I16,
        CScalarType::Integer(integer) if integer.bits == 32 => types::I32,
        CScalarType::Integer(_) => types::I64,
        CScalarType::Bool => types::I8,
        CScalarType::Float32 => types::F32,
        CScalarType::Float64 => types::F64,
    }
}

fn extern_param(ty: CScalarType, target: NativeAotTarget) -> AbiParam {
    let param = AbiParam::new(extern_type(ty));
    if target == NativeAotTarget::LinuxArm64 {
        return param;
    }
    match ty {
        CScalarType::Integer(i) if i.bits < 32 && target != NativeAotTarget::WindowsX64 => {
            if i.signed {
                param.sext()
            } else {
                param.uext()
            }
        }
        CScalarType::Bool => param.uext(),
        _ => param,
    }
}

fn extern_argument(builder: &mut FunctionBuilder<'_>, ty: CScalarType, operand: Value) -> Value {
    let abi = extern_type(ty);
    if abi.is_int() && abi != types::I64 {
        builder.ins().ireduce(abi, operand)
    } else {
        operand
    }
}

fn extern_result(
    builder: &mut FunctionBuilder<'_>,
    ty: CScalarType,
    call: cranelift_codegen::ir::Inst,
) -> Value {
    let raw = builder.inst_results(call)[0];
    match ty {
        CScalarType::Integer(i) if i.bits < 64 && i.signed => {
            builder.ins().sextend(types::I64, raw)
        }
        CScalarType::Integer(i) if i.bits < 64 => builder.ins().uextend(types::I64, raw),
        CScalarType::Bool => builder.ins().uextend(types::I64, raw),
        _ => raw,
    }
}

fn callback_descriptor_operands<M: Module>(
    builder: &mut FunctionBuilder<'_>,
    module: &M,
    strings: &[DataId],
    descriptor: callback::Descriptor,
) -> [Value; 3] {
    let data = module.declare_data_in_func(strings[descriptor.data], builder.func);
    [
        builder
            .ins()
            .symbol_value(module.isa().pointer_type(), data),
        builder.ins().iconst(types::I64, descriptor.arity as i64),
        builder
            .ins()
            .iconst(types::I8, i64::from(descriptor.result)),
    ]
}

fn internal_types(ty: ScalarType) -> impl Iterator<Item = Type> {
    std::iter::once(scalar_type(ty)).chain((ty == ScalarType::Str).then_some(types::I64))
}

#[derive(Clone, Copy)]
struct RuntimeStringAbi {
    pointer: Type,
    indirect: bool,
}

impl RuntimeStringAbi {
    fn parameter_types(self) -> Vec<Type> {
        let mut params = vec![self.pointer];
        if !self.indirect {
            params.push(types::I64);
        }
        params
    }

    fn slot(self, builder: &mut FunctionBuilder<'_>) -> StackSlot {
        builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            16,
            if self.indirect { 4 } else { 3 },
        ))
    }

    fn address(self, builder: &mut FunctionBuilder<'_>, data: Value, length: Value) -> Value {
        let slot = self.slot(builder);
        builder.ins().stack_store(self.pointer, data, slot, 0);
        builder.ins().stack_store(types::I64, length, slot, 8);
        builder.ins().stack_addr(self.pointer, slot, 0)
    }

    fn push_argument(
        self,
        builder: &mut FunctionBuilder<'_>,
        operands: &mut Vec<Value>,
        data: Value,
        length: Value,
    ) {
        if self.indirect {
            operands.push(self.address(builder, data, length));
        } else {
            operands.extend([data, length]);
        }
    }

    fn return_slot(
        self,
        builder: &mut FunctionBuilder<'_>,
        operands: &mut Vec<Value>,
    ) -> Option<StackSlot> {
        self.indirect.then(|| {
            let slot = self.slot(builder);
            operands.insert(0, builder.ins().stack_addr(self.pointer, slot, 0));
            slot
        })
    }

    fn read_return(
        self,
        builder: &mut FunctionBuilder<'_>,
        call: Inst,
        slot: Option<StackSlot>,
    ) -> (Value, Value) {
        if let Some(slot) = slot {
            (
                builder
                    .ins()
                    .stack_load(self.pointer, self.pointer, slot, 0),
                builder.ins().stack_load(self.pointer, types::I64, slot, 8),
            )
        } else {
            let results = builder.inst_results(call);
            (results[0], results[1])
        }
    }
}

fn string_runtime_returns_string(runtime: StringRuntime) -> bool {
    matches!(
        runtime,
        StringRuntime::Concat | StringRuntime::JsonStringify | StringRuntime::FormatFloat
    )
}

fn boxing_types(ty: ScalarType, string: RuntimeStringAbi) -> Vec<Type> {
    match ty {
        ScalarType::Float32 | ScalarType::Float64 => vec![types::F64],
        ScalarType::Bool => vec![types::I8],
        ScalarType::Char => vec![types::I32],
        ScalarType::Str => string.parameter_types(),
        _ => vec![types::I64],
    }
}

fn declare<M: Module>(
    module: &mut M,
    name: &str,
    linkage: Linkage,
    params: &[Type],
    returns: &[Type],
) -> Result<FuncId, Box<dyn Error>> {
    let mut signature = module.make_signature();
    signature
        .params
        .extend(params.iter().copied().map(AbiParam::new));
    signature
        .returns
        .extend(returns.iter().copied().map(AbiParam::new));
    Ok(module.declare_function(name, linkage, &signature)?)
}

fn build_isa(
    target: NativeAotTarget,
    optimization: &str,
    is_pic: bool,
) -> Result<std::sync::Arc<dyn isa::TargetIsa>, Box<dyn Error>> {
    let mut flags = settings::builder();
    flags.set("is_pic", if is_pic { "true" } else { "false" })?;
    flags.set(
        "opt_level",
        match optimization {
            "0" => "none",
            "1" | "2" | "3" => "speed",
            "s" | "z" => "speed_and_size",
            _ => return Err("未対応の最適化レベルです".into()),
        },
    )?;
    let triple = target
        .triple()
        .parse()
        .map_err(|error| format!("{error}"))?;
    Ok(isa::lookup(triple)?.finish(settings::Flags::new(flags))?)
}

fn generate(
    program: &Program,
    target: NativeAotTarget,
    optimization: &str,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let isa = build_isa(target, optimization, true)?;
    let mut module = ObjectModule::new(ObjectBuilder::new(isa, "reml", default_libcall_names())?);
    let _main = compile_into_module(&mut module, program, target)?;
    Ok(module.finish().emit()?)
}

#[cfg(feature = "cranelift-jit")]
pub(super) fn validate_jit_symbols(
    imports: &[String],
    extra_allowed: &[&str],
) -> Result<(), Vec<String>> {
    use std::collections::BTreeSet;
    let allowed: BTreeSet<String> = reml_contracts::execution::jit_runtime_symbols()
        .map(str::to_owned)
        .chain(extra_allowed.iter().map(|s| (*s).to_owned()))
        .collect();
    let rejected: Vec<String> = imports
        .iter()
        .filter(|sym| !allowed.contains(sym.as_str()))
        .cloned()
        .collect();
    if rejected.is_empty() {
        Ok(())
    } else {
        Err(rejected)
    }
}

#[cfg(feature = "cranelift-jit")]
fn register_runtime_symbols(builder: &mut cranelift_jit::JITBuilder) -> Vec<&'static str> {
    extern "C" {
        fn dec_ref();
        fn inc_ref();
        fn reml_adt_new();
        fn reml_adt_payload();
        fn reml_array_from();
        fn reml_array_get();
        fn reml_array_get_propagating();
        fn reml_array_length();
        fn reml_array_slice();
        fn reml_box_bool();
        fn reml_box_i64();
        fn reml_box_string();
        fn reml_effect_stack_set_stack_base();
        fn reml_fixed_array_write_checked_v1();
        fn reml_fixed_int_propagating();
        fn reml_int_sub_checked();
        fn reml_is_ctor_tag();
        fn reml_list_from_values_v1();
        fn reml_list_index_v1();
        fn reml_list_slice_v1();
        fn reml_panic_cleanup_enter();
        fn reml_panic_cleanup_leave();
        fn reml_panic_finish();
        fn reml_panic_generation();
        fn reml_panic_keep_returned_error_v1();
        fn reml_panic_raise();
        fn reml_record_from();
        fn reml_record_get();
        fn reml_source_metadata_register_record();
        fn reml_source_metadata_register_variant();
        fn reml_std_collections_list_len();
        fn reml_std_io_println();
        fn reml_stdio_exit_status();
        fn reml_string_release();
        fn reml_string_retain();
        fn reml_tuple_from();
        fn reml_tuple_get();
        fn reml_unbox_bool();
        fn reml_unbox_i64();
        fn std_u002Ecollections_u002Elist_u002Epop_front();
    }
    let table: &[(&str, *const u8)] = &[
        ("dec_ref", dec_ref as *const u8),
        ("inc_ref", inc_ref as *const u8),
        ("reml_adt_new", reml_adt_new as *const u8),
        ("reml_adt_payload", reml_adt_payload as *const u8),
        ("reml_array_from", reml_array_from as *const u8),
        ("reml_array_get", reml_array_get as *const u8),
        ("reml_array_get_propagating", reml_array_get_propagating as *const u8),
        ("reml_array_length", reml_array_length as *const u8),
        ("reml_array_slice", reml_array_slice as *const u8),
        ("reml_box_bool", reml_box_bool as *const u8),
        ("reml_box_i64", reml_box_i64 as *const u8),
        ("reml_box_string", reml_box_string as *const u8),
        ("reml_effect_stack_set_stack_base", reml_effect_stack_set_stack_base as *const u8),
        ("reml_fixed_array_write_checked_v1", reml_fixed_array_write_checked_v1 as *const u8),
        ("reml_fixed_int_propagating", reml_fixed_int_propagating as *const u8),
        ("reml_int_sub_checked", reml_int_sub_checked as *const u8),
        ("reml_is_ctor_tag", reml_is_ctor_tag as *const u8),
        ("reml_list_from_values_v1", reml_list_from_values_v1 as *const u8),
        ("reml_list_index_v1", reml_list_index_v1 as *const u8),
        ("reml_list_slice_v1", reml_list_slice_v1 as *const u8),
        ("reml_panic_cleanup_enter", reml_panic_cleanup_enter as *const u8),
        ("reml_panic_cleanup_leave", reml_panic_cleanup_leave as *const u8),
        ("reml_panic_finish", reml_panic_finish as *const u8),
        ("reml_panic_generation", reml_panic_generation as *const u8),
        ("reml_panic_keep_returned_error_v1", reml_panic_keep_returned_error_v1 as *const u8),
        ("reml_panic_raise", reml_panic_raise as *const u8),
        ("reml_record_from", reml_record_from as *const u8),
        ("reml_record_get", reml_record_get as *const u8),
        ("reml_source_metadata_register_record", reml_source_metadata_register_record as *const u8),
        ("reml_source_metadata_register_variant", reml_source_metadata_register_variant as *const u8),
        ("reml_std_collections_list_len", reml_std_collections_list_len as *const u8),
        ("reml_std_io_println", reml_std_io_println as *const u8),
        ("reml_stdio_exit_status", reml_stdio_exit_status as *const u8),
        ("reml_string_release", reml_string_release as *const u8),
        ("reml_string_retain", reml_string_retain as *const u8),
        ("reml_tuple_from", reml_tuple_from as *const u8),
        ("reml_tuple_get", reml_tuple_get as *const u8),
        ("reml_unbox_bool", reml_unbox_bool as *const u8),
        ("reml_unbox_i64", reml_unbox_i64 as *const u8),
        ("std_u002Ecollections_u002Elist_u002Epop_front", std_u002Ecollections_u002Elist_u002Epop_front as *const u8),
    ];
    let mut names = Vec::with_capacity(table.len());
    for &(name, ptr) in table {
        builder.symbol(name, ptr);
        names.push(name);
    }
    names
}

#[cfg(feature = "cranelift-jit")]
fn run_jit_inner(
    program: &Program,
    target: NativeAotTarget,
    optimization: &str,
) -> Result<i32, Box<dyn Error>> {
    use cranelift_jit::{JITBuilder, JITModule};

    let isa = build_isa(target, optimization, false)?;
    let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
    let registered = register_runtime_symbols(&mut builder);
    let mut module = JITModule::new(builder);
    let main_id = compile_into_module(&mut module, program, target)?;

    // Fail closed before finalizing if any imported symbol is outside the shared allowlist.
    let imports: Vec<String> = module
        .declarations()
        .get_functions()
        .filter(|(_, decl)| decl.linkage == Linkage::Import)
        .filter_map(|(_, decl)| decl.name.clone())
        .collect();
    if let Err(rejected) = validate_jit_symbols(
        &imports,
        &[
            "reml_effect_stack_set_stack_base",
            "reml_fixed_array_write_checked_v1",
            "reml_record_get",
        ],
    ) {
        return Err(format!(
            "execution.jit.symbol_denied: non-allowlisted symbols: {}",
            rejected.join(", ")
        )
        .into());
    }

    let mut unresolved: Vec<String> = imports
        .iter()
        .filter(|sym| !registered.contains(&sym.as_str()))
        .cloned()
        .collect();
    if !unresolved.is_empty() {
        unresolved.sort();
        unresolved.dedup();
        return Err(format!(
            "execution.jit.symbol_unresolved: missing runtime bindings: {}",
            unresolved.join(", ")
        )
        .into());
    }

    module.finalize_definitions()?;
    let main_ptr = module.get_finalized_function(main_id);
    // Safety: `compile_into_module` always defines `main` with signature `(i32, *const u8) -> i32`.
    let main_fn: extern "C" fn(i32, *const u8) -> i32 = unsafe { std::mem::transmute(main_ptr) };
    Ok(reml_runtime::with_native_launch_capabilities(
        String::new(),
        || main_fn(0, std::ptr::null()),
    ))
}

fn compile_into_module<M: Module>(
    mut module: &mut M,
    program: &Program,
    target: NativeAotTarget,
) -> Result<FuncId, Box<dyn Error>> {
    let c_parameter = |ty| extern_param(ty, target);
    let pointer = module.isa().pointer_type();
    // Microsoft x64 passes the C `reml_string_t` as the address of temporary storage.
    let string = RuntimeStringAbi {
        pointer,
        indirect: target == NativeAotTarget::WindowsX64,
    };
    let frontend_config = module.target_config();
    let int = types::I64;
    let closure_call = if program.has_panic {
        "reml_call_propagating"
    } else {
        "reml_call"
    };

    let mut functions = Vec::new();
    let mut scalar_runtime = BTreeMap::new();
    let mut string_runtime = BTreeMap::new();
    let mut aggregate_runtime = BTreeMap::new();
    let mut extern_functions = BTreeMap::new();
    let mut extern_destructors = BTreeMap::new();
    for (index, function) in program.functions.iter().enumerate() {
        functions.push(declare(
            &mut module,
            &format!("reml_pilot_f{index}"),
            Linkage::Local,
            &function
                .params
                .iter()
                .copied()
                .flat_map(internal_types)
                .collect::<Vec<_>>(),
            &internal_types(function.result).collect::<Vec<_>>(),
        )?);
        for block in &function.blocks {
            for op in &block.operations {
                let referenced_extern = match op {
                    Operation::ExternAddress(_, index) => Some((index, None)),
                    Operation::ExternCall(_, index, _, scope) => Some((index, *scope)),
                    _ => None,
                };
                if let Some((index, scope)) = referenced_extern {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        extern_functions.entry(*index)
                    {
                        let external = &program.externs[*index];
                        let mut signature = module.make_signature();
                        signature
                            .params
                            .extend(external.params.iter().map(|parameter| match parameter {
                                CParameterType::Scalar(ty) => c_parameter(*ty),
                                CParameterType::Address(_)
                                | CParameterType::FunctionPointer(_) | CParameterType::NullableFunctionPointer(_)
                                | CParameterType::BorrowedCallback(_)
                                | CParameterType::RetainedCallback
                                | CParameterType::Borrowed(_)
                                | CParameterType::BorrowedRegion { .. }
                                | CParameterType::BorrowedString
                                | CParameterType::BorrowedStruct(_)
                                | CParameterType::BorrowedStructValue(_)
                                | CParameterType::BorrowedForeign(_)
                                | CParameterType::BorrowedOpaque { .. }
                                | CParameterType::Transferred(_) => AbiParam::new(pointer),
                            }));
                        match &external.result {
                            CReturnType::Scalar(ty) => signature.returns.push(c_parameter(*ty)),
                            CReturnType::Address(_)
                            | CReturnType::FunctionPointer(_) | CReturnType::NullableFunctionPointer(_)
                            | CReturnType::OwnedForeign(_) => {
                                signature.returns.push(AbiParam::new(pointer))
                            }
                            CReturnType::Void => {}
                        }
                        entry.insert(module.declare_function(
                            &external.symbol,
                            Linkage::Import,
                            &signature,
                        )?);
                    }
                    if scope.is_some()
                        && !aggregate_runtime.contains_key("reml_extern_pointer_call_finish_v1")
                    {
                        let name = "reml_extern_pointer_call_finish_v1";
                        aggregate_runtime.insert(
                            name,
                            declare(&mut module, name, Linkage::Import, &[pointer], &[])?,
                        );
                    }
                }
                let callback_abi = match op {
                    Operation::ForeignCallAddCallback(..) => Some((
                        callback::BORROW_SYMBOL,
                        vec![pointer, pointer, pointer, int, types::I8],
                        None,
                    )),
                    Operation::ForeignCallbackFinish(..) => Some((
                        callback::FINISH_SYMBOL,
                        vec![pointer, pointer, pointer],
                        Some(pointer),
                    )),
                    Operation::CallbackRuntime(_, call, _) => {
                        let args = match call {
                            callback::RuntimeCall::Bind(_) => {
                                vec![pointer, pointer, pointer, pointer, int, types::I8]
                            }
                            callback::RuntimeCall::Free => vec![pointer],
                            callback::RuntimeCall::Signature => vec![pointer, pointer, types::I8],
                            callback::RuntimeCall::Double
                            | callback::RuntimeCall::Int
                            | callback::RuntimeCall::Void => Vec::new(),
                        };
                        Some((call.symbol(), args, Some(pointer)))
                    }
                    _ => None,
                };
                if let Some((name, params, result)) = callback_abi {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        aggregate_runtime.entry(name)
                    {
                        let mut signature = module.make_signature();
                        signature.params.extend(params.into_iter().map(|ty| {
                            if ty == types::I8 {
                                AbiParam::new(ty).uext()
                            } else {
                                AbiParam::new(ty)
                            }
                        }));
                        signature.returns.extend(result.map(AbiParam::new));
                        entry.insert(module.declare_function(name, Linkage::Import, &signature)?);
                    }
                }
                let destructor = match op {
                    Operation::AdoptForeignPointer(_, _, index, _) => {
                        let CReturnType::OwnedForeign(owner) = &program.externs[*index].result
                        else {
                            unreachable!("所有戻り値の契約");
                        };
                        Some(owner.destructor.as_str())
                    }
                    Operation::ForeignCallAdd(_, _, _, Some(transfer)) => {
                        Some(transfer.contract(&program.externs).destructor.as_str())
                    }
                    _ => None,
                };
                if let Some(destructor) = destructor {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        extern_destructors.entry(destructor)
                    {
                        entry.insert(declare(
                            &mut module,
                            destructor,
                            Linkage::Import,
                            &[pointer],
                            &[],
                        )?);
                    }
                }
                let aggregate_call = match op {
                    Operation::CheckLaunchCapability { .. } => Some((
                        "reml_check_launch_capability_v1",
                        vec![int, pointer, pointer],
                        vec![types::I8],
                    )),
                    Operation::PanicGeneration(_) => {
                        Some(("reml_panic_generation", vec![], vec![int]))
                    }
                    Operation::CleanupMarker(enter) => {
                        Some((cleanup_marker_symbol(*enter), vec![], vec![]))
                    }
                    Operation::KeepReturnedError(..) => Some((
                        "reml_panic_keep_returned_error_v1",
                        vec![pointer, int],
                        vec![],
                    )),
                    Operation::PanicRaise(_) => {
                        Some(("reml_panic_raise", vec![pointer, int], vec![]))
                    }
                    Operation::Refcount(_, retain) => Some((
                        if *retain { "inc_ref" } else { "dec_ref" },
                        vec![pointer],
                        vec![],
                    )),
                    Operation::RawAddress(..) => Some((
                        "reml_raw_memory_register_call_borrow_v1",
                        vec![int, int, pointer],
                        vec![pointer],
                    )),
                    Operation::BorrowAddress(..) => Some((
                        "reml_raw_memory_borrow_read_handle_v1",
                        vec![pointer, int, int],
                        vec![pointer],
                    )),
                    Operation::ReleaseRawBorrows(..) => Some((
                        "reml_raw_memory_release_call_borrows_v1",
                        vec![pointer],
                        vec![],
                    )),
                    Operation::AdoptForeignPointer(..) => Some((
                        "reml_extern_owned_pointer_adopt_v2",
                        vec![pointer, pointer, int, pointer, int, int],
                        vec![pointer],
                    )),
                    Operation::ForeignCallNew(..) => {
                        Some(("reml_extern_pointer_call_new_v1", vec![], vec![pointer]))
                    }
                    Operation::CheckExternFunctionPointer(..) => Some((
                        "reml_extern_function_pointer_check_v1",
                        vec![pointer],
                        vec![],
                    )),
                    Operation::ForeignCallAdd(..) => Some((
                        "reml_extern_pointer_call_add_v1",
                        vec![pointer, pointer, int, pointer, pointer, int, int],
                        vec![],
                    )),
                    Operation::ForeignCallPrepare(..) => Some((
                        "reml_extern_pointer_call_prepare_v1",
                        vec![pointer],
                        vec![pointer],
                    )),
                    Operation::ForeignCallAddress(..) => Some((
                        "reml_extern_pointer_call_address_v1",
                        vec![pointer, int],
                        vec![pointer],
                    )),
                    Operation::ClosureNew(..) => {
                        Some(("reml_closure_new", vec![pointer, pointer], vec![pointer]))
                    }
                    Operation::ClosureCall(..) => {
                        Some((closure_call, vec![pointer, int, pointer], vec![pointer]))
                    }
                    Operation::Box(_, value) => {
                        let ty = function.values[*value];
                        Some((
                            ty.boxing_symbols().0,
                            boxing_types(ty, string),
                            vec![pointer],
                        ))
                    }
                    Operation::Unbox(value, _) => {
                        let ty = function.values[*value];
                        let (params, returns) = if ty == ScalarType::Str && string.indirect {
                            (vec![pointer, pointer], vec![])
                        } else {
                            (vec![pointer], boxing_types(ty, string))
                        };
                        Some((ty.boxing_symbols().1, params, returns))
                    }
                    Operation::Aggregate(_, kind, _) => {
                        Some((kind.constructor(), vec![int, pointer], vec![pointer]))
                    }
                    Operation::AggregateGet(_, kind, _, _) => {
                        Some((kind.getter(), vec![pointer, int], vec![pointer]))
                    }
                    Operation::SequenceLength(_, _, layout) => {
                        Some((layout.length_symbol(), vec![pointer], vec![int]))
                    }
                    Operation::ArrayGet(_, _, _, access) => {
                        Some((access.symbol(), vec![pointer, int], vec![pointer]))
                    }
                    Operation::FixedArrayWrite(..) => {
                        Some((FIXED_ARRAY_WRITE, vec![pointer, int, pointer], vec![]))
                    }
                    Operation::SequenceSlice(_, _, _, _, layout) => Some((
                        layout.slice_symbol(),
                        vec![pointer, int, int],
                        vec![pointer],
                    )),
                    Operation::RegisterSourceMetadata(_, kind, _) => {
                        let mut args = vec![pointer, pointer, int];
                        if matches!(kind, SourceMetadataKind::Variant(_)) {
                            args.push(int);
                        }
                        Some((kind.symbol(), args, vec![]))
                    }
                    Operation::AdtNew(..) => {
                        Some(("reml_adt_new", vec![types::I32, pointer], vec![pointer]))
                    }
                    Operation::AdtTest(..) => Some((
                        "reml_is_ctor_tag",
                        vec![pointer, types::I32],
                        vec![types::I8],
                    )),
                    Operation::AdtPayload(..) => {
                        Some(("reml_adt_payload", vec![pointer], vec![pointer]))
                    }
                    Operation::OptionCall(_, runtime, _) => {
                        Some((runtime.symbol(), vec![pointer], vec![pointer]))
                    }
                    Operation::IoCall(_, runtime, arguments) => Some((
                        runtime.symbol(),
                        arguments
                            .iter()
                            .flat_map(|argument| {
                                let ty = function.values[*argument];
                                std::iter::once(scalar_type(ty)).chain(
                                    (ty == ScalarType::Str && !string.indirect).then_some(int),
                                )
                            })
                            .collect(),
                        vec![pointer],
                    )),
                    Operation::SequenceCall(_, runtime, arguments, layout) => {
                        let mut symbol = runtime.symbol();
                        let mut params: Vec<_> = arguments
                            .iter()
                            .map(|arg| scalar_type(function.values[*arg]))
                            .collect();
                        if layout.is_some() {
                            symbol = reml_mir::collection_key::typed_collection_symbol(symbol)
                                .expect("型付きコレクション ABI");
                            params.extend([pointer, int]);
                        }
                        Some((
                            symbol,
                            params,
                            vec![if runtime.returns_bool() {
                                types::I8
                            } else {
                                pointer
                            }],
                        ))
                    }
                    Operation::RegexMatch(..) => {
                        let params = vec![pointer, int, pointer];
                        Some(("reml_pattern_table_match", params, vec![types::I8]))
                    }
                    _ => None,
                };
                if let Some((symbol, params, returns)) = aggregate_call {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        aggregate_runtime.entry(symbol)
                    {
                        entry.insert(declare(
                            &mut module,
                            symbol,
                            Linkage::Import,
                            &params,
                            &returns,
                        )?);
                    }
                }
                if let Operation::ScalarRuntimeCall(value, runtime, arguments, flags) = op {
                    let symbol = runtime.symbol();
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        scalar_runtime.entry(symbol)
                    {
                        let params = arguments
                            .iter()
                            .map(|argument| scalar_type(function.values[*argument]))
                            .chain(flags.iter().map(|_| types::I32))
                            .collect::<Vec<_>>();
                        entry.insert(declare(
                            &mut module,
                            symbol,
                            Linkage::Import,
                            &params,
                            &[scalar_type(function.values[*value])],
                        )?);
                    }
                }
                if let Operation::StringCall(_, runtime, _) = op {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        string_runtime.entry(*runtime)
                    {
                        let (mut params, mut returns) = match runtime {
                            StringRuntime::Concat => {
                                let params = string.parameter_types();
                                (params.repeat(2), vec![pointer, int])
                            }
                            StringRuntime::Compare | StringRuntime::RawEqual => {
                                (vec![pointer, pointer], vec![types::I32])
                            }
                            StringRuntime::Retain | StringRuntime::Release => {
                                (string.parameter_types(), vec![])
                            }
                            StringRuntime::JsonStringify => (vec![pointer], vec![pointer, int]),
                            StringRuntime::FormatFloat => (vec![types::F64], vec![pointer, int]),
                            StringRuntime::ParseFloat | StringRuntime::ParseFiniteFloat => {
                                (string.parameter_types(), vec![pointer])
                            }
                        };
                        if string.indirect && string_runtime_returns_string(*runtime) {
                            params.insert(0, pointer);
                            returns.clear();
                        }
                        entry.insert(declare(
                            &mut module,
                            runtime.symbol(),
                            Linkage::Import,
                            &params,
                            &returns,
                        )?);
                    }
                }
            }
        }
    }
    let mut strings = Vec::new();
    for (index, text) in program.strings.iter().enumerate() {
        let symbol = module.declare_data(
            &format!("reml_pilot_text{index}"),
            Linkage::Local,
            false,
            false,
        )?;
        let mut data = DataDescription::new();
        data.define(text.bytes().chain([0]).collect());
        module.define_data(symbol, &data)?;
        strings.push(symbol);
    }
    let mut pattern_tables = Vec::new();
    for (index, table) in program.pattern_tables.iter().enumerate() {
        let symbol = module.declare_data(
            &format!("reml_pilot_table{index}"),
            Linkage::Local,
            false,
            false,
        )?;
        let mut data = DataDescription::new();
        data.define(table.to_vec().into_boxed_slice());
        module.define_data(symbol, &data)?;
        pattern_tables.push(symbol);
    }
    let mut globals = Vec::new();
    for (index, ty) in program.globals.iter().enumerate() {
        let symbol = module.declare_data(
            &format!("reml_pilot_global{index}"),
            Linkage::Local,
            true,
            false,
        )?;
        let mut data = DataDescription::new();
        data.define_zeroinit(if *ty == ScalarType::Str { 16 } else { 8 });
        data.set_align(8);
        module.define_data(symbol, &data)?;
        globals.push(symbol);
    }

    let mut context = module.make_context();
    let initialization_cycle = if program.globals.is_empty() {
        None
    } else {
        Some(declare(
            &mut module,
            "reml_module_initialization_cycle",
            Linkage::Import,
            &[pointer],
            &[],
        )?)
    };
    let mut frontend = FunctionBuilderContext::new();
    for (function, symbol) in program.functions.iter().zip(&functions) {
        context.func.signature = module
            .declarations()
            .get_function_decl(*symbol)
            .signature
            .clone();
        {
            let mut builder = FunctionBuilder::new(&mut context.func, &mut frontend);
            let blocks = function
                .blocks
                .iter()
                .map(|_| builder.create_block())
                .collect::<Vec<_>>();
            let slots = function
                .slots
                .iter()
                .map(|ty| {
                    builder.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        if *ty == ScalarType::Str { 16 } else { 8 },
                        3,
                    ))
                })
                .collect::<Vec<_>>();
            builder.append_block_params_for_function_params(blocks[0]);
            let mut values = vec![None; function.values.len()];
            let mut string_lengths = vec![None; function.values.len()];
            let mut params = builder.block_params(blocks[0]).iter().copied();
            for (index, ty) in function.params.iter().enumerate() {
                values[index] = params.next();
                if *ty == ScalarType::Str {
                    string_lengths[index] = params.next();
                }
            }
            for (block, label) in function.blocks.iter().zip(&blocks) {
                builder.switch_to_block(*label);
                for op in &block.operations {
                    let resolve = |id: usize| values[id].ok_or("MIR 値が定義されていません");
                    match op {
                        Operation::CheckLaunchCapability {
                            allowed,
                            launch,
                            id,
                            stage,
                        } => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_check_launch_capability_v1"],
                                builder.func,
                            );
                            let id = module.declare_data_in_func(strings[*id], builder.func);
                            let stage = module.declare_data_in_func(strings[*stage], builder.func);
                            let id = builder.ins().symbol_value(pointer, id);
                            let stage = builder.ins().symbol_value(pointer, stage);
                            let call = builder.ins().call(target, &[resolve(*launch)?, id, stage]);
                            let granted = builder.inst_results(call)[0];
                            values[*allowed] = Some(builder.ins().uextend(int, granted));
                        }
                        Operation::PanicGeneration(value) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_panic_generation"],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[]);
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::CleanupMarker(enter) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[cleanup_marker_symbol(*enter)],
                                builder.func,
                            );
                            builder.ins().call(target, &[]);
                        }
                        Operation::KeepReturnedError(value, before) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_panic_keep_returned_error_v1"],
                                builder.func,
                            );
                            builder
                                .ins()
                                .call(target, &[resolve(*value)?, resolve(*before)?]);
                        }
                        Operation::PanicRaise(message) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_panic_raise"],
                                builder.func,
                            );
                            let data = resolve(*message)?;
                            let length =
                                string_lengths[*message].ok_or("panic の文字列長がありません")?;
                            builder.ins().call(target, &[data, length]);
                        }
                        Operation::Constant(value, number) => {
                            values[*value] = Some(builder.ins().iconst(int, *number));
                        }
                        Operation::FloatConstant(value, number) => {
                            let number = if function.values[*value] == ScalarType::Float32 {
                                builder
                                    .ins()
                                    .f32const(Ieee32::with_bits((*number as f32).to_bits()))
                            } else {
                                builder.ins().f64const(Ieee64::with_bits(number.to_bits()))
                            };
                            values[*value] = Some(number);
                        }
                        Operation::FloatArithmetic(value, op, left, right) => {
                            let left = resolve(*left)?;
                            let right = resolve(*right)?;
                            let result = match op {
                                FloatArithmetic::Add => builder.ins().fadd(left, right),
                                FloatArithmetic::Subtract => builder.ins().fsub(left, right),
                                FloatArithmetic::Multiply => builder.ins().fmul(left, right),
                                FloatArithmetic::Divide => builder.ins().fdiv(left, right),
                            };
                            values[*value] = Some(result);
                        }
                        Operation::FloatCast(value, cast, operand) => {
                            let source_type = function.values[*operand];
                            let result_type = scalar_type(function.values[*value]);
                            let operand = resolve(*operand)?;
                            let result = match cast {
                                FloatCast::FromInt if source_type.is_unsigned() => {
                                    builder.ins().fcvt_from_uint(result_type, operand)
                                }
                                FloatCast::FromInt => {
                                    builder.ins().fcvt_from_sint(result_type, operand)
                                }
                                FloatCast::Resize if result_type == types::F64 => {
                                    builder.ins().fpromote(result_type, operand)
                                }
                                FloatCast::Resize => builder.ins().fdemote(result_type, operand),
                                FloatCast::ToBool => {
                                    let zero = if source_type == ScalarType::Float32 {
                                        builder.ins().f32const(Ieee32::with_bits(0))
                                    } else {
                                        builder.ins().f64const(Ieee64::with_bits(0))
                                    };
                                    let test = builder.ins().fcmp(FloatCC::NotEqual, operand, zero);
                                    builder.ins().uextend(int, test)
                                }
                            };
                            values[*value] = Some(result);
                        }
                        Operation::Load(value, slot) => {
                            let ty = scalar_type(function.slots[*slot]);
                            values[*value] =
                                Some(builder.ins().stack_load(pointer, ty, slots[*slot], 0));
                            if function.slots[*slot] == ScalarType::Str {
                                string_lengths[*value] =
                                    Some(builder.ins().stack_load(pointer, int, slots[*slot], 8));
                            }
                        }
                        Operation::Store(slot, value) => {
                            builder
                                .ins()
                                .stack_store(pointer, resolve(*value)?, slots[*slot], 0);
                            if let Some(length) = string_lengths[*value] {
                                builder.ins().stack_store(pointer, length, slots[*slot], 8);
                            }
                        }
                        Operation::SlotAddress(value, slot) => {
                            values[*value] =
                                Some(builder.ins().stack_addr(pointer, slots[*slot], 0));
                        }
                        Operation::LoadArrayPlace(value, address) => {
                            values[*value] = Some(builder.ins().load(
                                pointer,
                                MemFlagsData::trusted(),
                                resolve(*address)?,
                                0,
                            ));
                        }
                        Operation::GlobalLoad(value, slot) => {
                            let symbol = module.declare_data_in_func(globals[*slot], builder.func);
                            let address = builder.ins().symbol_value(pointer, symbol);
                            let ty = scalar_type(program.globals[*slot]);
                            let flags = MemFlagsData::trusted();
                            values[*value] = Some(builder.ins().load(ty, flags, address, 0));
                            if program.globals[*slot] == ScalarType::Str {
                                string_lengths[*value] =
                                    Some(builder.ins().load(int, flags, address, 8));
                            }
                        }
                        Operation::GlobalStore(slot, value) => {
                            let symbol = module.declare_data_in_func(globals[*slot], builder.func);
                            let address = builder.ins().symbol_value(pointer, symbol);
                            let flags = MemFlagsData::trusted();
                            builder.ins().store(flags, resolve(*value)?, address, 0);
                            if let Some(length) = string_lengths[*value] {
                                builder.ins().store(flags, length, address, 8);
                            }
                        }
                        Operation::Compare(value, comparison, left, right) => {
                            let category = function.values[*left];
                            let (left, right) = (resolve(*left)?, resolve(*right)?);
                            let test = if category.is_float() {
                                let predicate = match comparison {
                                    Comparison::Eq => FloatCC::Equal,
                                    Comparison::Ne => FloatCC::NotEqual,
                                    Comparison::Lt => FloatCC::LessThan,
                                    Comparison::Le => FloatCC::LessThanOrEqual,
                                    Comparison::Gt => FloatCC::GreaterThan,
                                    Comparison::Ge => FloatCC::GreaterThanOrEqual,
                                };
                                builder.ins().fcmp(predicate, left, right)
                            } else {
                                let predicate = match comparison {
                                    Comparison::Eq => IntCC::Equal,
                                    Comparison::Ne => IntCC::NotEqual,
                                    Comparison::Lt if category.is_unsigned() => {
                                        IntCC::UnsignedLessThan
                                    }
                                    Comparison::Le if category.is_unsigned() => {
                                        IntCC::UnsignedLessThanOrEqual
                                    }
                                    Comparison::Gt if category.is_unsigned() => {
                                        IntCC::UnsignedGreaterThan
                                    }
                                    Comparison::Ge if category.is_unsigned() => {
                                        IntCC::UnsignedGreaterThanOrEqual
                                    }
                                    Comparison::Lt => IntCC::SignedLessThan,
                                    Comparison::Le => IntCC::SignedLessThanOrEqual,
                                    Comparison::Gt => IntCC::SignedGreaterThan,
                                    Comparison::Ge => IntCC::SignedGreaterThanOrEqual,
                                };
                                builder.ins().icmp(predicate, left, right)
                            };
                            values[*value] = Some(builder.ins().uextend(int, test));
                        }
                        Operation::Call(value, target, arguments) => {
                            let target =
                                module.declare_func_in_func(functions[*target], builder.func);
                            let mut operands = Vec::new();
                            for argument in arguments {
                                operands.push(resolve(*argument)?);
                                operands.extend(string_lengths[*argument]);
                            }
                            let call = builder.ins().call(target, &operands);
                            values[*value] = Some(builder.inst_results(call)[0]);
                            if function.values[*value] == ScalarType::Str {
                                string_lengths[*value] = Some(builder.inst_results(call)[1]);
                            }
                        }
                        Operation::ExternAddress(value, index) => {
                            let target =
                                module.declare_func_in_func(extern_functions[index], builder.func);
                            values[*value] = Some(builder.ins().func_addr(pointer, target));
                        }
                        Operation::ExternIndirectCall(value, callee, index, arguments) => {
                            let external = &program.c_function_pointers[*index];
                            let mut signature = module.make_signature();
                            signature
                                .params
                                .extend(external.params.iter().copied().map(c_parameter));
                            signature.returns.extend(external.result.map(c_parameter));
                            let signature = builder.import_signature(signature);
                            let mut operands = Vec::with_capacity(arguments.len());
                            for (&argument, &ty) in arguments.iter().zip(&external.params) {
                                operands.push(extern_argument(
                                    &mut builder,
                                    ty,
                                    resolve(argument)?,
                                ));
                            }
                            let call = builder.ins().call_indirect(
                                signature,
                                resolve(*callee)?,
                                &operands,
                            );
                            let result = match external.result {
                                Some(ty) => extern_result(&mut builder, ty, call),
                                None => builder.ins().iconst(int, 0),
                            };
                            values[*value] = Some(result);
                        }
                        Operation::ExternCall(value, index, arguments, scope) => {
                            let signature = &program.externs[*index];
                            let target =
                                module.declare_func_in_func(extern_functions[index], builder.func);
                            let mut operands = Vec::with_capacity(arguments.len());
                            for (&argument, parameter) in arguments.iter().zip(&signature.params) {
                                let mut operand = resolve(argument)?;
                                if let CParameterType::Scalar(ty) = parameter {
                                    operand = extern_argument(&mut builder, *ty, operand);
                                }
                                operands.push(operand);
                            }
                            let call = builder.ins().call(target, &operands);
                            let result = match &signature.result {
                                CReturnType::Void => builder.ins().iconst(int, 0),
                                CReturnType::Address(_)
                                | CReturnType::FunctionPointer(_) | CReturnType::NullableFunctionPointer(_)
                                | CReturnType::OwnedForeign(_) => builder.inst_results(call)[0],
                                CReturnType::Scalar(ty) => extern_result(&mut builder, *ty, call),
                            };
                            if let Some(scope) = scope {
                                let finish = module.declare_func_in_func(
                                    aggregate_runtime["reml_extern_pointer_call_finish_v1"],
                                    builder.func,
                                );
                                builder.ins().call(finish, &[resolve(*scope)?]);
                            }
                            values[*value] = Some(result);
                        }
                        Operation::CheckExternFunctionPointer(address) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_function_pointer_check_v1"],
                                builder.func,
                            );
                            builder.ins().call(target, &[resolve(*address)?]);
                        }
                        Operation::ForeignCallbackFinish(error, scope, owned) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[callback::FINISH_SYMBOL],
                                builder.func,
                            );
                            let (address, destructor) = if let Some((value, index)) = owned {
                                let CReturnType::OwnedForeign(owner) =
                                    &program.externs[*index].result
                                else {
                                    unreachable!("所有戻り値の契約");
                                };
                                let destructor = module.declare_func_in_func(
                                    extern_destructors[owner.destructor.as_str()],
                                    builder.func,
                                );
                                (
                                    resolve(*value)?,
                                    builder.ins().func_addr(pointer, destructor),
                                )
                            } else {
                                let null = builder.ins().iconst(pointer, 0);
                                (null, null)
                            };
                            let call = builder
                                .ins()
                                .call(target, &[resolve(*scope)?, address, destructor]);
                            values[*error] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::AdoptForeignPointer(value, address, index, domain) => {
                            let CReturnType::OwnedForeign(owner) = &program.externs[*index].result
                            else {
                                unreachable!("所有戻り値の契約");
                            };
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_owned_pointer_adopt_v2"],
                                builder.func,
                            );
                            let destructor = module.declare_func_in_func(
                                extern_destructors[owner.destructor.as_str()],
                                builder.func,
                            );
                            let destructor = builder.ins().func_addr(pointer, destructor);
                            let align = builder.ins().iconst(int, owner.pointee.alignment() as i64);
                            let len = builder
                                .ins()
                                .iconst(int, program.strings[*domain].len() as i64);
                            let data = module.declare_data_in_func(strings[*domain], builder.func);
                            let name = builder.ins().symbol_value(pointer, data);
                            let mutable = builder.ins().iconst(int, i64::from(owner.mutable));
                            let call = builder.ins().call(
                                target,
                                &[resolve(*address)?, destructor, align, name, len, mutable],
                            );
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ForeignCallNew(scope) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_pointer_call_new_v1"],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[]);
                            values[*scope] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ForeignCallAddCallback(scope, owner, descriptor) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[callback::BORROW_SYMBOL],
                                builder.func,
                            );
                            let [params, arity, result] = callback_descriptor_operands(
                                &mut builder,
                                &module,
                                &strings,
                                *descriptor,
                            );
                            builder.ins().call(
                                target,
                                &[resolve(*scope)?, resolve(*owner)?, params, arity, result],
                            );
                        }
                        Operation::CallbackRuntime(value, call, arguments) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[call.symbol()],
                                builder.func,
                            );
                            let mut operands = arguments
                                .iter()
                                .map(|&arg| resolve(arg))
                                .collect::<Result<Vec<_>, _>>()?;
                            match *call {
                                callback::RuntimeCall::Bind(descriptor) => {
                                    operands.extend(callback_descriptor_operands(
                                        &mut builder,
                                        &module,
                                        &strings,
                                        descriptor,
                                    ));
                                }
                                callback::RuntimeCall::Signature => {
                                    operands[2] = builder.ins().ireduce(types::I8, operands[2]);
                                }
                                _ => {}
                            }
                            let instruction = builder.ins().call(target, &operands);
                            values[*value] = Some(builder.inst_results(instruction)[0]);
                        }
                        Operation::ForeignCallAdd(scope, owner, align, transfer) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_pointer_call_add_v1"],
                                builder.func,
                            );
                            let align = builder.ins().iconst(int, *align as i64);
                            let (release, domain, len, mutable) = if let Some(transfer) = transfer {
                                let contract = transfer.contract(&program.externs);
                                let release = module.declare_func_in_func(
                                    extern_destructors[contract.destructor.as_str()],
                                    builder.func,
                                );
                                let data = module
                                    .declare_data_in_func(strings[transfer.domain], builder.func);
                                (
                                    builder.ins().func_addr(pointer, release),
                                    builder.ins().symbol_value(pointer, data),
                                    builder
                                        .ins()
                                        .iconst(int, program.strings[transfer.domain].len() as i64),
                                    builder.ins().iconst(int, i64::from(contract.mutable)),
                                )
                            } else {
                                let zero = builder.ins().iconst(int, 0);
                                (zero, zero, zero, zero)
                            };
                            builder.ins().call(
                                target,
                                &[
                                    resolve(*scope)?,
                                    resolve(*owner)?,
                                    align,
                                    release,
                                    domain,
                                    len,
                                    mutable,
                                ],
                            );
                        }
                        Operation::ForeignCallPrepare(prepared, scope) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_pointer_call_prepare_v1"],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*scope)?]);
                            values[*prepared] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ForeignCallAddress(address, scope, index) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_extern_pointer_call_address_v1"],
                                builder.func,
                            );
                            let index = builder.ins().iconst(int, *index as i64);
                            let call = builder.ins().call(target, &[resolve(*scope)?, index]);
                            values[*address] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::RawAddress(handle, slot, size, scope) => {
                            let name = "reml_raw_memory_register_call_borrow_v1";
                            let target =
                                module.declare_func_in_func(aggregate_runtime[name], builder.func);
                            let scope = builder.ins().stack_addr(pointer, slots[*scope], 0);
                            let base = builder.ins().stack_addr(pointer, slots[*slot], 0);
                            let size = builder.ins().iconst(int, *size as i64);
                            let call = builder.ins().call(target, &[base, size, scope]);
                            values[*handle] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::BorrowAddress(address, handle, size) => {
                            let name = "reml_raw_memory_borrow_read_handle_v1";
                            let target =
                                module.declare_func_in_func(aggregate_runtime[name], builder.func);
                            let size = builder.ins().iconst(int, *size as i64);
                            let call = builder.ins().call(target, &[resolve(*handle)?, size, size]);
                            values[*address] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ReleaseRawBorrows(scope) => {
                            let name = "reml_raw_memory_release_call_borrows_v1";
                            let target =
                                module.declare_func_in_func(aggregate_runtime[name], builder.func);
                            let address = builder.ins().stack_addr(pointer, slots[*scope], 0);
                            builder.ins().call(target, &[address]);
                        }
                        Operation::ClosureNew(value, env, entry) => {
                            let entry =
                                module.declare_func_in_func(functions[*entry], builder.func);
                            let code = builder.ins().func_addr(pointer, entry);
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_closure_new"],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*env)?, code]);
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ClosureCall(value, callee, args) => {
                            let arguments =
                                args.iter()
                                    .map(|arg| resolve(*arg))
                                    .collect::<Result<Vec<_>, _>>()?;
                            let address = pack_pointers(&mut builder, pointer, &arguments)?;
                            let argc = builder.ins().iconst(int, arguments.len() as i64);
                            let target = module.declare_func_in_func(
                                aggregate_runtime[closure_call],
                                builder.func,
                            );
                            let call = builder
                                .ins()
                                .call(target, &[resolve(*callee)?, argc, address]);
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ClosureArgument(value, argv, index) => {
                            let offset = i32::try_from(
                                index.checked_mul(8).ok_or("引数配列が大きすぎます")?,
                            )?;
                            values[*value] = Some(builder.ins().load(
                                pointer,
                                MemFlagsData::trusted(),
                                resolve(*argv)?,
                                offset,
                            ));
                        }
                        Operation::ScalarRuntimeCall(value, runtime, arguments, flags) => {
                            let symbol = scalar_runtime[runtime.symbol()];
                            let target = module.declare_func_in_func(symbol, builder.func);
                            let mut operands = arguments
                                .iter()
                                .map(|argument| resolve(*argument))
                                .collect::<Result<Vec<_>, _>>()?;
                            operands.extend(
                                flags
                                    .iter()
                                    .map(|flag| builder.ins().iconst(types::I32, i64::from(*flag))),
                            );
                            let call = builder.ins().call(target, &operands);
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::SequenceCall(value, runtime, arguments, layout) => {
                            let mut name = runtime.symbol();
                            let mut operands = arguments
                                .iter()
                                .map(|argument| resolve(*argument))
                                .collect::<Result<Vec<_>, _>>()?;
                            if let Some(layout) = layout {
                                name = reml_mir::collection_key::typed_collection_symbol(name)
                                    .expect("型付きコレクション ABI");
                                let data =
                                    module.declare_data_in_func(strings[*layout], builder.func);
                                operands.push(builder.ins().symbol_value(pointer, data));
                                operands.push(
                                    builder
                                        .ins()
                                        .iconst(int, program.strings[*layout].len() as i64),
                                );
                            }
                            let symbol = aggregate_runtime[name];
                            let target = module.declare_func_in_func(symbol, builder.func);
                            let call = builder.ins().call(target, &operands);
                            let result = builder.inst_results(call)[0];
                            values[*value] = Some(if runtime.returns_bool() {
                                builder.ins().uextend(int, result)
                            } else {
                                result
                            });
                        }
                        Operation::IoCall(value, runtime, arguments) => {
                            let symbol = aggregate_runtime[runtime.symbol()];
                            let target = module.declare_func_in_func(symbol, builder.func);
                            let mut operands = Vec::new();
                            for argument in arguments {
                                let data = resolve(*argument)?;
                                if function.values[*argument] == ScalarType::Str {
                                    let length = string_lengths[*argument]
                                        .ok_or("パスに渡す文字列の長さが定義されていません")?;
                                    string.push_argument(&mut builder, &mut operands, data, length);
                                } else {
                                    operands.push(data);
                                }
                            }
                            let call = builder.ins().call(target, &operands);
                            values[*value] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::StringConstant(value, index) => {
                            let data = module.declare_data_in_func(strings[*index], builder.func);
                            values[*value] = Some(builder.ins().symbol_value(pointer, data));
                            string_lengths[*value] = Some(
                                builder
                                    .ins()
                                    .iconst(int, program.strings[*index].len() as i64),
                            );
                        }
                        Operation::RegexMatch(result, target, pattern) => {
                            let callee = module.declare_func_in_func(
                                aggregate_runtime["reml_pattern_table_match"],
                                builder.func,
                            );
                            let target_data = resolve(*target)?;
                            let target_len = string_lengths[*target]
                                .ok_or("正規表現の対象文字列に長さがありません")?;
                            let table =
                                module.declare_data_in_func(pattern_tables[*pattern], builder.func);
                            let table = builder.ins().symbol_value(pointer, table);
                            let call = builder
                                .ins()
                                .call(callee, &[target_data, target_len, table]);
                            let matched = builder.inst_results(call)[0];
                            values[*result] = Some(builder.ins().uextend(int, matched));
                        }
                        Operation::Refcount(value, retain) => {
                            let symbol = if *retain { "inc_ref" } else { "dec_ref" };
                            let target = module
                                .declare_func_in_func(aggregate_runtime[symbol], builder.func);
                            builder.ins().call(target, &[resolve(*value)?]);
                        }
                        Operation::Box(result, value) => {
                            let ty = function.values[*value];
                            let operand = resolve(*value)?;
                            let operand = match ty {
                                ScalarType::Float32 => builder.ins().fpromote(types::F64, operand),
                                ScalarType::Bool => builder.ins().ireduce(types::I8, operand),
                                ScalarType::Char => builder.ins().ireduce(types::I32, operand),
                                _ => operand,
                            };
                            let mut operands = Vec::new();
                            if ty == ScalarType::Str {
                                let length = string_lengths[*value]
                                    .ok_or("ボックス化する文字列の長さが定義されていません")?;
                                string.push_argument(&mut builder, &mut operands, operand, length);
                            } else {
                                operands.push(operand);
                            }
                            let symbol = aggregate_runtime[ty.boxing_symbols().0];
                            let target = module.declare_func_in_func(symbol, builder.func);
                            let call = builder.ins().call(target, &operands);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::Unbox(result, value) => {
                            let ty = function.values[*result];
                            let symbol = aggregate_runtime[ty.boxing_symbols().1];
                            let target = module.declare_func_in_func(symbol, builder.func);
                            let mut operands = vec![resolve(*value)?];
                            if ty == ScalarType::Str {
                                let slot = string.return_slot(&mut builder, &mut operands);
                                let call = builder.ins().call(target, &operands);
                                let (data, length) = string.read_return(&mut builder, call, slot);
                                values[*result] = Some(data);
                                string_lengths[*result] = Some(length);
                            } else {
                                let call = builder.ins().call(target, &operands);
                                let primary = builder.inst_results(call)[0];
                                values[*result] = Some(match ty {
                                    ScalarType::Float32 => {
                                        builder.ins().fdemote(types::F32, primary)
                                    }
                                    ScalarType::Bool | ScalarType::Char => {
                                        builder.ins().uextend(int, primary)
                                    }
                                    _ => primary,
                                });
                            }
                        }
                        Operation::Aggregate(result, kind, items) => {
                            let arguments = items
                                .iter()
                                .map(|item| resolve(*item))
                                .collect::<Result<Vec<_>, _>>()?;
                            let address = pack_pointers(&mut builder, pointer, &arguments)?;
                            let length = builder.ins().iconst(int, items.len() as i64);
                            let target = module.declare_func_in_func(
                                aggregate_runtime[kind.constructor()],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[length, address]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::AggregateGet(result, kind, value, index) => {
                            let index = builder.ins().iconst(int, *index as i64);
                            let target = module.declare_func_in_func(
                                aggregate_runtime[kind.getter()],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*value)?, index]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::SequenceLength(result, sequence, layout) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[layout.length_symbol()],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*sequence)?]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::ArrayGet(result, array, index, access) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[access.symbol()],
                                builder.func,
                            );
                            let call = builder
                                .ins()
                                .call(target, &[resolve(*array)?, resolve(*index)?]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::FixedArrayWrite(place, index, value) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[FIXED_ARRAY_WRITE],
                                builder.func,
                            );
                            builder.ins().call(
                                target,
                                &[resolve(*place)?, resolve(*index)?, resolve(*value)?],
                            );
                        }
                        Operation::SequenceSlice(result, sequence, front, back, layout) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[layout.slice_symbol()],
                                builder.func,
                            );
                            let front = builder.ins().iconst(int, *front as i64);
                            let back = builder.ins().iconst(int, *back as i64);
                            let call = builder
                                .ins()
                                .call(target, &[resolve(*sequence)?, front, back]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::RegisterSourceMetadata(value, kind, index) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[kind.symbol()],
                                builder.func,
                            );
                            let global = module.declare_data_in_func(strings[*index], builder.func);
                            let schema = builder.ins().symbol_value(pointer, global);
                            let length = builder
                                .ins()
                                .iconst(int, program.strings[*index].len() as i64);
                            let mut args = vec![resolve(*value)?, schema, length];
                            if let SourceMetadataKind::Variant(arity) = kind {
                                args.push(builder.ins().iconst(int, *arity));
                            }
                            builder.ins().call(target, &args);
                        }
                        Operation::AdtNew(result, tag, payload) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_adt_new"],
                                builder.func,
                            );
                            let tag = builder.ins().iconst(types::I32, i64::from(*tag));
                            let call = builder.ins().call(target, &[tag, resolve(*payload)?]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::AdtTest(result, input, tag) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_is_ctor_tag"],
                                builder.func,
                            );
                            let tag = builder.ins().iconst(types::I32, i64::from(*tag));
                            let call = builder.ins().call(target, &[resolve(*input)?, tag]);
                            let cond = builder.inst_results(call)[0];
                            values[*result] = Some(builder.ins().uextend(int, cond));
                        }
                        Operation::AdtPayload(result, input) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime["reml_adt_payload"],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*input)?]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::OptionCall(result, runtime, input) => {
                            let target = module.declare_func_in_func(
                                aggregate_runtime[runtime.symbol()],
                                builder.func,
                            );
                            let call = builder.ins().call(target, &[resolve(*input)?]);
                            values[*result] = Some(builder.inst_results(call)[0]);
                        }
                        Operation::StringCall(result, runtime, arguments) => {
                            let target =
                                module.declare_func_in_func(string_runtime[runtime], builder.func);
                            let mut operands = Vec::new();
                            for argument in arguments {
                                let data = resolve(*argument)?;
                                if matches!(
                                    runtime,
                                    StringRuntime::JsonStringify | StringRuntime::FormatFloat
                                ) {
                                    operands.push(data);
                                    continue;
                                }
                                let length = string_lengths[*argument]
                                    .ok_or("文字列の長さが定義されていません")?;
                                if matches!(
                                    runtime,
                                    StringRuntime::Compare | StringRuntime::RawEqual
                                ) {
                                    operands.push(string.address(&mut builder, data, length));
                                } else {
                                    string.push_argument(&mut builder, &mut operands, data, length);
                                }
                            }
                            let slot = if string_runtime_returns_string(*runtime) {
                                string.return_slot(&mut builder, &mut operands)
                            } else {
                                None
                            };
                            let call = builder.ins().call(target, &operands);
                            if let Some(value) = result {
                                if *runtime == StringRuntime::Compare {
                                    let order = builder.inst_results(call)[0];
                                    values[*value] = Some(builder.ins().sextend(int, order));
                                } else if *runtime == StringRuntime::RawEqual {
                                    let equal = builder.inst_results(call)[0];
                                    values[*value] = Some(builder.ins().uextend(int, equal));
                                } else if runtime.parses_float() {
                                    values[*value] = Some(builder.inst_results(call)[0]);
                                } else {
                                    let (data, length) =
                                        string.read_return(&mut builder, call, slot);
                                    values[*value] = Some(data);
                                    string_lengths[*value] = Some(length);
                                }
                            }
                        }
                    }
                }
                match block
                    .terminator
                    .as_ref()
                    .ok_or("制御フローの終端がありません")?
                {
                    Terminator::Jump(target) => {
                        builder.ins().jump(blocks[*target], &[]);
                    }
                    Terminator::Branch(test, yes, no) => {
                        let test = values[*test].ok_or("分岐条件が定義されていません")?;
                        builder
                            .ins()
                            .brif(test, blocks[*yes], &[], blocks[*no], &[]);
                    }
                    Terminator::Return(value) => {
                        let mut result = vec![values[*value].ok_or("戻り値が定義されていません")?];
                        result.extend(string_lengths[*value]);
                        builder.ins().return_(&result);
                    }
                    Terminator::PanicReturn => {
                        let result = internal_types(function.result)
                            .map(|ty| match ty {
                                types::F32 => builder.ins().f32const(Ieee32::with_bits(0)),
                                types::F64 => builder.ins().f64const(Ieee64::with_bits(0)),
                                _ => builder.ins().iconst(ty, 0),
                            })
                            .collect::<Vec<_>>();
                        builder.ins().return_(&result);
                    }
                    Terminator::InitializationCycle(text) => {
                        let target =
                            initialization_cycle.ok_or("初期化循環の診断関数がありません")?;
                        let target = module.declare_func_in_func(target, builder.func);
                        let text = module.declare_data_in_func(strings[*text], builder.func);
                        let message = builder.ins().symbol_value(pointer, text);
                        builder.ins().call(target, &[message]);
                        builder
                            .ins()
                            .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));
                    }
                    Terminator::Trap => {
                        builder
                            .ins()
                            .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));
                    }
                }
            }
            builder.seal_all_blocks();
            builder.finalize(frontend_config);
        }
        module.define_function(*symbol, &mut context)?;
        module.clear_context(&mut context);
    }

    let main = declare(
        &mut module,
        "main",
        Linkage::Export,
        &[types::I32, pointer],
        &[types::I32],
    )?;
    let stack = declare(
        &mut module,
        "reml_effect_stack_set_stack_base",
        Linkage::Import,
        &[pointer],
        &[],
    )?;
    let exit_status = declare(
        &mut module,
        "reml_stdio_exit_status",
        Linkage::Import,
        &[types::I32],
        &[types::I32],
    )?;
    let panic_finish = program
        .has_panic
        .then(|| declare(&mut module, "reml_panic_finish", Linkage::Import, &[], &[]))
        .transpose()?;
    let capture_c_borrow_grant = program
        .needs_c_borrow_grant()
        .then(|| {
            declare(
                &mut module,
                "reml_capture_c_borrow_grant_v1",
                Linkage::Import,
                &[],
                &[],
            )
        })
        .transpose()?;
    context.func.signature = module
        .declarations()
        .get_function_decl(main)
        .signature
        .clone();
    let stack = module.declare_func_in_func(stack, &mut context.func);
    let exit_status = module.declare_func_in_func(exit_status, &mut context.func);
    let entrypoint = module.declare_func_in_func(functions[program.main], &mut context.func);
    let panic_finish = panic_finish.map(|id| module.declare_func_in_func(id, &mut context.func));
    let capture_c_borrow_grant =
        capture_c_borrow_grant.map(|id| module.declare_func_in_func(id, &mut context.func));
    let launch_capabilities = program
        .launch_capabilities_slot
        .map(|slot| {
            let capture = declare(
                &mut module,
                "reml_capture_launch_capabilities_v1",
                Linkage::Import,
                &[],
                &[int],
            )?;
            let release = declare(
                &mut module,
                "reml_release_launch_capabilities_v1",
                Linkage::Import,
                &[int],
                &[],
            )?;
            Ok::<_, Box<dyn Error>>((
                module.declare_data_in_func(globals[slot], &mut context.func),
                module.declare_func_in_func(capture, &mut context.func),
                module.declare_func_in_func(release, &mut context.func),
            ))
        })
        .transpose()?;
    {
        let mut builder = FunctionBuilder::new(&mut context.func, &mut frontend);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        let slot =
            builder.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let base = builder.ins().stack_addr(pointer, slot, 0);
        builder.ins().call(stack, &[base]);
        if let Some(capture) = capture_c_borrow_grant {
            builder.ins().call(capture, &[]);
        }
        let captured = launch_capabilities.map(|(slot, capture, release)| {
            let address = builder.ins().symbol_value(pointer, slot);
            let call = builder.ins().call(capture, &[]);
            let launch = builder.inst_results(call)[0];
            builder
                .ins()
                .store(MemFlagsData::trusted(), launch, address, 0);
            (launch, release)
        });
        let call = builder.ins().call(entrypoint, &[]);
        let value = builder.inst_results(call)[0];
        if let Some((launch, release)) = captured {
            builder.ins().call(release, &[launch]);
        }
        if let Some(finish) = panic_finish {
            builder.ins().call(finish, &[]);
        }
        let code = builder.ins().ireduce(types::I32, value);
        let call = builder.ins().call(exit_status, &[code]);
        let code = builder.inst_results(call)[0];
        builder.ins().return_(&[code]);
        builder.seal_all_blocks();
        builder.finalize(frontend_config);
    }
    module.define_function(main, &mut context)?;
    Ok(main)
}

fn pack_pointers(
    builder: &mut FunctionBuilder<'_>,
    pointer: Type,
    items: &[Value],
) -> Result<Value, Box<dyn Error>> {
    if items.is_empty() {
        return Ok(builder.ins().iconst(pointer, 0));
    }
    let size = i32::try_from(
        items
            .len()
            .checked_mul(8)
            .ok_or("ポインタ配列が大きすぎます")?,
    )?;
    let slot = builder.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        size as u32,
        3,
    ));
    for (index, item) in items.iter().enumerate() {
        builder
            .ins()
            .stack_store(pointer, *item, slot, (index * 8) as i32);
    }
    Ok(builder.ins().stack_addr(pointer, slot, 0))
}
