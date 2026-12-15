//! Handles zero-argument constructors and the ABI for typed collections.
use super::super::{
    emit_string_literal_ptr, emit_zero_arg_direct_call, register_direct_call_decl, BuiltinCallKind,
    EmittedValue, LlvmBuilder, LlvmInstr, MirExprId,
};
use reml_mir::collection_key::{typed_collection_symbol, CollectionKeyLayout};

pub(in crate::codegen) fn append_collection_key_args(
    callee: &str,
    ty: &str,
    instrs: &mut Vec<LlvmInstr>,
    args: &mut Vec<(String, String)>,
    ssa: &mut LlvmBuilder,
) -> Option<&'static str> {
    if ssa.is_wasm_target() {
        return None;
    }
    let symbol = typed_collection_symbol(callee)?;
    let registry = &ssa.ctor_registry;
    let layout = match callee {
        "reml_std_collections_iter_max_with_key_v1" =>
            CollectionKeyLayout::for_max_with_key(ty, &registry.key_records, &registry.key_sums),
        _ => CollectionKeyLayout::for_collection(ty, &registry.key_records, &registry.key_sums),
    }?;
    let layout = serde_json::to_string(&layout).expect("MIR キーレイアウトの直列化");
    let (pointer, layout_instrs) = emit_string_literal_ptr(&layout, ssa);
    instrs.extend(layout_instrs);
    args.push((ssa.pointer_type(), pointer));
    args.push(("i64".into(), layout.len().to_string()));
    Some(symbol)
}

fn collection_empty_symbols(kind: BuiltinCallKind) -> (&'static str, &'static str) {
    match kind {
        BuiltinCallKind::MapEmpty => ("reml_std_collections_map_empty", "map_empty"),
        BuiltinCallKind::MapEmptyMap => ("reml_std_collections_map_empty_map", "map_empty_map"),
        BuiltinCallKind::SetEmpty => ("reml_std_collections_set_empty", "set_empty"),
        BuiltinCallKind::SetEmptySet => ("reml_std_collections_set_empty_set", "set_empty_set"),
        _ => unreachable!(),
    }
}

pub(in crate::codegen) fn collection_empty(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    result_type_hint: Option<&str>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let (symbol, stem) = collection_empty_symbols(kind);
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    let typed_symbol = result_type_hint
        .and_then(|ty| append_collection_key_args(symbol, ty, &mut instrs, &mut call_args, ssa));
    let Some(typed_symbol) = typed_symbol else {
        return Some(emit_zero_arg_direct_call(symbol, stem, ssa));
    };
    let ty = ssa.pointer_type();
    let operand = ssa.new_tmp(stem);
    register_direct_call_decl(ssa, typed_symbol, &ty, &call_args);
    instrs.push(LlvmInstr::Call {
        result: Some(operand.clone()),
        ret_ty: ty.clone(),
        callee: format!("@{typed_symbol}"),
        args: call_args,
    });
    Some(EmittedValue {
        ty,
        operand,
        instrs,
    })
}

pub(in crate::codegen) fn ffi_int(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_interop_c_dsl_int",
        "ffi_int",
        ssa,
    ))
}

pub(in crate::codegen) fn ffi_double(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_interop_c_dsl_double",
        "ffi_double",
        ssa,
    ))
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_collection_empty(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let (symbol, stem) = collection_empty_symbols(kind);
    Some(emit_zero_arg_direct_call(symbol, stem, ssa))
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_ffi_int(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_interop_c_dsl_int",
        "ffi_int",
        ssa,
    ))
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_ffi_double(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_interop_c_dsl_double",
        "ffi_double",
        ssa,
    ))
}
