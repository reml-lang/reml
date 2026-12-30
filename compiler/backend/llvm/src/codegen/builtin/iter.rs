//! Lowers iterator collectors, witness callbacks, accumulators, and ownership.
use super::super::{
    emit_managed_value_retain, emit_value_expr, ensure_call_arg_pointer, ensure_i64_value,
    ensure_typed_call_arg_pointer, infer_expr_source_type, iter_fold_acc_tag_from_type,
    iter_fold_init_to_i64, iter_fold_result_from_i64, library_callbacks, prepare_binding_ownership,
    register_direct_call_decl, register_iter_fold_decl, release_borrowed_call_temporary,
    release_inline_arc, sanitize_llvm_ident, value::call::finish_indirect_result, EmittedValue,
    LlvmBuilder, LlvmInstr, MirExpr, MirExprId, RecordBoundaryConversion,
};
use std::collections::HashMap;

// Own only the values being evaluated. Reuse the existing SSA values and input indices.
struct CollectorValues {
    iterator: EmittedValue,
    builder: EmittedValue,
    builder_source_ty: Option<String>,
    builder_was_boxed: bool,
    limit: Option<EmittedValue>,
    push: EmittedValue,
    finish: EmittedValue,
}

struct CollectorArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
}

pub(in crate::codegen) fn iter_collect(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    collect(true, args, expr_map, ssa, None)
}

pub(in crate::codegen) fn iter_try_collect(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    collect(false, args, expr_map, ssa, result_type_hint)
}

fn collect(
    with_limit: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    let expected = if with_limit { 5 } else { 4 };
    let has_audit_mode = !with_limit && args.len() == expected + 1;
    if !has_audit_mode && args.len() != expected {
        return None;
    }
    let values = evaluate_collector(with_limit, args, expr_map, ssa);
    let mut prepared = transfer_builder(args[1], values, expr_map, ssa);
    let propagating = !with_limit && ssa.record_panic_checkpoint;
    let (symbol, label) = if with_limit {
        (
            "reml_std_collections_iter_collect_callbacks",
            "iter_collect",
        )
    } else if has_audit_mode {
        let mode = ensure_i64_value(
            emit_value_expr(args[4], expr_map, ssa),
            ssa,
            "Iter.try_collect audit mode",
        );
        if mode.ty != "i64" {
            return None;
        }
        prepared.instrs.extend(mode.instrs);
        prepared.call_args.extend([
            ("i64".into(), mode.operand),
            ("i64".into(), i64::from(propagating).to_string()),
        ]);
        ("reml_iter_try_collect_audited", "iter_try_collect")
    } else if propagating {
        ("reml_iter_try_collect_propagating", "iter_try_collect")
    } else {
        (
            "reml_std_collections_iter_try_collect_callbacks",
            "iter_try_collect",
        )
    };
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(ssa, symbol, &ret_ty, &prepared.call_args);
    let result = ssa.new_tmp(label);
    prepared.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol)),
        args: prepared.call_args.clone(),
    });
    release_callback_temporaries(
        &[
            (args[0], &prepared.call_args[0].1),
            (args[expected - 2], &prepared.call_args[expected - 2].1),
            (args[expected - 1], &prepared.call_args[expected - 1].1),
        ],
        expr_map,
        &mut prepared.instrs,
        ssa,
    );
    if with_limit {
        library_callbacks::checkpoint(symbol, &prepared.instrs, ssa);
    } else if propagating {
        ssa.panic_checkpoint = Some(prepared.instrs.len());
    }
    let result = if let Some(plan) = result_type_hint.and_then(RecordBoundaryConversion::for_type) {
        let converted = plan.emit(&result, false, ssa);
        prepared.instrs.extend(converted.instrs);
        prepared.instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else {
        result
    };
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs: prepared.instrs,
    })
}

fn evaluate_collector(
    with_limit: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> CollectorValues {
    let iterator = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let builder_source_ty = infer_expr_source_type(args[1], expr_map, ssa);
    let builder_value = emit_value_expr(args[1], expr_map, ssa);
    let builder_was_boxed = builder_value.ty != ssa.pointer_type();
    let raw_string = (builder_value.ty == ssa.string_type()).then(|| builder_value.operand.clone());
    let mut builder = ensure_call_arg_pointer(builder_value, ssa);
    if let Some(raw_string) = raw_string {
        // Release the expression's temporary owner after the generic box retains the string buffer.
        builder.instrs.extend(release_borrowed_call_temporary(
            args[1],
            &raw_string,
            expr_map,
            ssa,
        ));
    }
    let limit = with_limit.then(|| {
        ensure_i64_value(
            emit_value_expr(args[2], expr_map, ssa),
            ssa,
            "Iter.collect limit",
        )
    });
    let push_index = if with_limit { 3 } else { 2 };
    let push = ensure_call_arg_pointer(emit_value_expr(args[push_index], expr_map, ssa), ssa);
    let finish = ensure_call_arg_pointer(emit_value_expr(args[push_index + 1], expr_map, ssa), ssa);
    CollectorValues {
        iterator,
        builder,
        builder_source_ty,
        builder_was_boxed,
        limit,
        push,
        finish,
    }
}

fn transfer_builder(
    builder_id: MirExprId,
    values: CollectorValues,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> CollectorArguments {
    let mut instrs = values.iterator.instrs;
    instrs.extend(values.builder.instrs);
    let mut call_args = vec![
        (ssa.pointer_type(), values.iterator.operand),
        (ssa.pointer_type(), values.builder.operand.clone()),
    ];
    if let Some(limit) = values.limit {
        instrs.extend(limit.instrs);
        call_args.push(("i64".into(), limit.operand));
    }
    instrs.extend(values.push.instrs);
    instrs.extend(values.finish.instrs);
    if !values.builder_was_boxed
        && prepare_binding_ownership(
            builder_id,
            values.builder_source_ty.as_deref(),
            expr_map,
            ssa,
            &mut instrs,
        )
    {
        instrs.extend(emit_managed_value_retain(
            &values.builder.operand,
            &values.builder.ty,
            values.builder_source_ty.as_deref(),
            ssa,
        ));
    }
    call_args.push((ssa.pointer_type(), values.push.operand));
    call_args.push((ssa.pointer_type(), values.finish.operand));
    CollectorArguments { instrs, call_args }
}

fn release_callback_temporaries(
    values: &[(MirExprId, &str)],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    for (id, operand) in values {
        instrs.extend(release_borrowed_call_temporary(*id, operand, expr_map, ssa));
    }
}

pub(in crate::codegen) fn iter_fold(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let iter_value = emit_value_expr(args[0], expr_map, ssa);
    let iter_value = ensure_call_arg_pointer(iter_value, ssa);
    let mut init_value = emit_value_expr(args[1], expr_map, ssa);
    let closure_value = emit_value_expr(args[2], expr_map, ssa);
    let closure_value = ensure_call_arg_pointer(closure_value, ssa);

    let mut instrs = Vec::new();
    instrs.extend(iter_value.instrs);
    instrs.append(&mut init_value.instrs);
    instrs.extend(closure_value.instrs);

    if ssa.record_panic_checkpoint {
        let init_source = infer_expr_source_type(args[1], expr_map, ssa);
        let result_ty = init_value.ty.clone();
        let init_operand = init_value.operand.clone();
        let pointer_ty = ssa.pointer_type();
        let boxed = ensure_typed_call_arg_pointer(init_value, init_source.as_deref(), ssa);
        instrs.extend(boxed.instrs);
        let symbol = "@reml_iter_fold_propagating";
        ssa.register_decl(format!(
            "declare {pointer_ty} {symbol}({pointer_ty}, {pointer_ty}, {pointer_ty})"
        ));
        let result = ssa.new_tmp("iter_fold");
        instrs.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: pointer_ty.clone(),
            callee: symbol.into(),
            args: vec![
                (pointer_ty.clone(), iter_value.operand.clone()),
                (pointer_ty.clone(), boxed.operand.clone()),
                (pointer_ty.clone(), closure_value.operand.clone()),
            ],
        });
        if result_ty != pointer_ty {
            instrs.push(release_inline_arc(boxed.operand, ssa));
        }
        release_callback_temporaries(
            &[
                (args[0], &iter_value.operand),
                (args[1], &init_operand),
                (args[2], &closure_value.operand),
            ],
            expr_map,
            &mut instrs,
            ssa,
        );
        ssa.panic_checkpoint = Some(instrs.len());
        return Some(finish_indirect_result(
            false,
            init_source.as_deref(),
            result_ty,
            result,
            instrs,
            ssa,
        ));
    }

    let result_i64 = emit_fold_call(
        &init_value.ty,
        expr_map.get(&args[1]).map(|expr| expr.ty.as_str()),
        &init_value.operand,
        &iter_value.operand,
        &closure_value.operand,
        &mut instrs,
        ssa,
    );
    release_callback_temporaries(
        &[
            (args[0], &iter_value.operand),
            (args[2], &closure_value.operand),
        ],
        expr_map,
        &mut instrs,
        ssa,
    );

    let (result, result_instrs) = iter_fold_result_from_i64(&result_i64, &init_value.ty, ssa);
    instrs.extend(result_instrs);
    Some(EmittedValue {
        ty: init_value.ty,
        operand: result,
        instrs,
    })
}

fn emit_fold_call(
    init_ty: &str,
    source_ty: Option<&str>,
    init_operand: &str,
    iter_operand: &str,
    closure_operand: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let (init_i64, init_instrs) = iter_fold_init_to_i64(init_ty, source_ty, init_operand, ssa);
    instrs.extend(init_instrs);
    let acc_tag = iter_fold_acc_tag_from_type(init_ty, source_ty, ssa);
    register_iter_fold_decl(ssa);
    let result_i64 = ssa.new_tmp("iter_fold");
    instrs.push(LlvmInstr::Call {
        result: Some(result_i64.clone()),
        ret_ty: "i64".into(),
        callee: "@reml_std_collections_iter_fold".into(),
        args: vec![
            (ssa.pointer_type(), iter_operand.to_owned()),
            ("i64".into(), init_i64),
            ("i32".into(), acc_tag.to_string()),
            (ssa.pointer_type(), closure_operand.to_owned()),
        ],
    });
    result_i64
}
