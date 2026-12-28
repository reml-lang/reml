//! Tests code generation by family.
use super::builtin::math::emit as emit_portable_math_call;
use super::builtin::parse_explicit::arity_is_valid as explicit_parse_builtin_arity_is_valid;
use super::builtin::parse_shared::emit as emit_shared_parse_builtin_call;
use std::collections::{BTreeSet, HashMap};

use super::{
    bind_pattern_operand, bind_pattern_value_with_source, build_component_string_wrapper,
    build_function_wrapper, build_wasi_eprintln_wrapper, build_wasi_println_wrapper,
    builtin_api_routes, coerce_emitted_value_to_llvm_type, effective_predecessor_label,
    emit_array_element_expr, emit_body_value, emit_bool_expr, emit_builtin_call,
    emit_builtin_call_with_result, emit_current_scope_managed_releases,
    emit_current_scope_unique_releases, emit_generic_layout_bundle, emit_guard_cond,
    emit_inline_builtin_call, emit_interop_foreign_value_layout_bundle,
    emit_interop_symbol_layout_bundle, emit_lambda_env_tuple, emit_parse_callback_arg,
    emit_parse_i64_arg, emit_parse_parser_arg, emit_parse_repeat_max_value,
    emit_parse_string_ptr_arg, emit_record_field_expr, emit_record_literal_value_from_fields,
    emit_set_element_expr, emit_typed_fallback_value, emit_value_expr,
    ensure_array_element_pointer, ensure_call_arg_pointer, ensure_record_field_pointer,
    ensure_string_value, infer_expr_source_type, infer_propagate_flavor,
    infer_propagate_payload_llvm_type, inline_repeat_max_has_supported_type,
    intrinsic_propagate_payload, is_borrowed_parse_stream_continuation_argument,
    llvm_instruction_result_type, llvm_placeholder_types, lower_stmt_to_blocks, memory_layout_query_value,
    native_operand_alignment, native_operand_llvm_type, native_writeback_mode,
    normalize_darwin_arm64_string_call_arg, prepare_binding_ownership,
    recover_missing_body_operand, register_propagate_payload_decl, release_borrowed_call_temporary,
    rename_llvm_ir_ssa, replace_llvm_ir_placeholders, resolve_builtin_call_kind,
    sanitize_llvm_ident, stable_runtime_type_id, writeback_store, BasicBlock, BuiltinCallKind,
    CodegenContext, EmittedValue, LlvmBlock, LlvmBuilder, LlvmInstr, LlvmTerminator, LocalBinding,
    MirCastTarget, MirExpr, MirExprKind, MirFunction, MirLambdaCapture, MirMatchArm, MirPattern,
    MirPatternKind, MirStmt, MirStmtKind, OperandPhiBlocks, PropagateFlavor, RecordLiteralField,
    INTRINSIC_PARSE_REPEAT_MAX_OPTION_TO_I64,
};
use crate::ffi_lowering::FfiCallSignature;
use crate::target_machine::{DataLayoutSpec, TargetMachineBuilder, Triple};
use crate::type_mapping::RemlType;
use reml_api_ids::{RuntimeCallId, StdApiId};

fn test_builder() -> (CodegenContext, LlvmBuilder) {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let builder = LlvmBuilder::new(&shared, "fallback_test");
    (codegen, builder)
}

fn diagnostic_codes(codegen: CodegenContext) -> Vec<String> {
    codegen
        .finish_module("fallback_test")
        .lowering_diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn resolve_canonical(path: &str) -> Option<BuiltinCallKind> {
    builtin_api_routes::resolve(StdApiId::from_canonical_path(path))
}

fn resolve_internal(key: &str) -> Option<BuiltinCallKind> {
    builtin_api_routes::resolve_runtime(RuntimeCallId::from_manifest_key(key))
}

mod closure;
mod collections;
mod concurrency;
mod control;
mod core;
mod errors;
mod interop;
mod io;
mod math;
mod native;
mod parse;
mod recovery;
mod system;
mod text;
mod type_tokens;
