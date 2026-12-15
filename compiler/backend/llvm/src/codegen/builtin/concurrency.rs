//! Lowers async payloads, cancellation tokens, and task scopes and handles their ownership.
use super::super::{
    emit_string_literal_ptr, emit_unit_value, emit_value_expr, ensure_call_arg_pointer,
    release_borrowed_call_temporary, release_inline_arc, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId, RecordBoundaryConversion, INTRINSIC_ASYNC_CANCEL_TOKEN_CANCEL,
    INTRINSIC_ASYNC_CANCEL_TOKEN_FREE, INTRINSIC_ASYNC_CANCEL_TOKEN_NEW,
    INTRINSIC_ASYNC_PAYLOAD_CANCEL_AFTER_MS, INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS,
    INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS_CANCELABLE, INTRINSIC_ASYNC_PAYLOAD_TIMEOUT,
    INTRINSIC_ASYNC_PAYLOAD_WAIT_IO_MS, INTRINSIC_ASYNC_TASK_SCOPE_RUN_STRUCTURAL,
};
use std::collections::HashMap;

pub(in crate::codegen) fn payload_sleep_ms(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let ms_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = ms_value.instrs;
    let result = ssa.new_tmp("async_sleep_payload");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS.into(),
        args: vec![(ssa.pointer_type(), ms_value.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn payload_wait_io_ms(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_WAIT_IO_MS,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let ms_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = ms_value.instrs;
    let result = ssa.new_tmp("async_wait_payload");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_WAIT_IO_MS.into(),
        args: vec![(ssa.pointer_type(), ms_value.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn payload_sleep_ms_cancelable(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS_CANCELABLE,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let ms_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let token_value = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = ms_value.instrs;
    instrs.extend(token_value.instrs);
    let result = ssa.new_tmp("async_sleep_cancel_payload");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_SLEEP_MS_CANCELABLE.into(),
        args: vec![
            (ssa.pointer_type(), ms_value.operand),
            (ssa.pointer_type(), token_value.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn payload_cancel_after_ms(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_CANCEL_AFTER_MS,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let ms_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let token_value = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = ms_value.instrs;
    instrs.extend(token_value.instrs);
    let result = ssa.new_tmp("async_cancel_after_payload");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_CANCEL_AFTER_MS.into(),
        args: vec![
            (ssa.pointer_type(), ms_value.operand),
            (ssa.pointer_type(), token_value.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn payload_timeout(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_TIMEOUT,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let future_payload = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let limit_ms = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let origin = ensure_call_arg_pointer(emit_value_expr(args[2], expr_map, ssa), ssa);
    let mut instrs = future_payload.instrs;
    instrs.extend(limit_ms.instrs);
    instrs.extend(origin.instrs);
    let result = ssa.new_tmp("async_timeout_payload");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_TIMEOUT.into(),
        args: vec![
            (ssa.pointer_type(), future_payload.operand),
            (ssa.pointer_type(), limit_ms.operand),
            (ssa.pointer_type(), origin.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn timeout(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_PAYLOAD_TIMEOUT,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let future_payload = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let limit_ms = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = future_payload.instrs;
    instrs.extend(limit_ms.instrs);
    let result = ssa.new_tmp("async_timeout");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_PAYLOAD_TIMEOUT.into(),
        args: vec![
            (ssa.pointer_type(), future_payload.operand),
            (ssa.pointer_type(), limit_ms.operand),
            (ssa.pointer_type(), "null".into()),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn cancel_token_new(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_CANCEL_TOKEN_NEW
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("async_cancel_token_new");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_CANCEL_TOKEN_NEW.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn cancel_token_free(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare i32 {}({})",
        INTRINSIC_ASYNC_CANCEL_TOKEN_FREE,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let token_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = token_value.instrs;
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "i32".into(),
        callee: INTRINSIC_ASYNC_CANCEL_TOKEN_FREE.into(),
        args: vec![(ssa.pointer_type(), token_value.operand)],
    });
    let mut unit = emit_unit_value(ssa);
    unit.instrs.splice(0..0, instrs);
    Some(unit)
}

pub(in crate::codegen) fn cancel_token_cancel(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare i32 {}({})",
        INTRINSIC_ASYNC_CANCEL_TOKEN_CANCEL,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let token_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = token_value.instrs;
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "i32".into(),
        callee: INTRINSIC_ASYNC_CANCEL_TOKEN_CANCEL.into(),
        args: vec![(ssa.pointer_type(), token_value.operand)],
    });
    let mut unit = emit_unit_value(ssa);
    unit.instrs.splice(0..0, instrs);
    Some(unit)
}

pub(in crate::codegen) fn with_task_scope(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    emit_async_with_task_scope_call(args[0], None, expr_map, ssa)
}

pub(in crate::codegen) fn with_task_scope_options(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    emit_async_with_task_scope_call(args[1], Some(args[0]), expr_map, ssa)
}

struct ScopeValues {
    instrs: Vec<LlvmInstr>,
    options_input: Option<String>,
    options_operand: String,
    body_operand: String,
    origin_ptr: String,
}

/// Runs async task scope validation, callbacks, and cleanup in one native frame.
pub(in crate::codegen) fn emit_async_with_task_scope_call(
    body: MirExprId,
    options: Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let mut values = evaluate_scope(body, options, expr_map, ssa);
    let result = call_scope(&mut values, ssa);
    release_scope_temporaries(body, options, expr_map, &mut values, ssa);
    if ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(values.instrs.len());
    }
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs: values.instrs,
    })
}

fn evaluate_scope(
    body: MirExprId,
    options: Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> ScopeValues {
    let mut instrs = Vec::new();
    let mut options_input = None;
    let mut options_operand = "null".to_string();
    if let Some(options_id) = options {
        let options_value =
            ensure_call_arg_pointer(emit_value_expr(options_id, expr_map, ssa), ssa);
        instrs.extend(options_value.instrs);
        options_operand = options_value.operand;
        if let Some(plan) = expr_map
            .get(&options_id)
            .and_then(|expr| RecordBoundaryConversion::for_boundary_type(&expr.ty))
            .filter(|plan| matches!(plan, RecordBoundaryConversion::Record(name) if name == "TaskScopeOptions"))
        {
            let converted = plan.emit(&options_operand, true, ssa);
            instrs.extend(converted.instrs);
            options_input = Some(options_operand);
            options_operand = converted.operand;
        }
    }

    let body_value = ensure_call_arg_pointer(emit_value_expr(body, expr_map, ssa), ssa);
    instrs.extend(body_value.instrs);

    let (origin_ptr, origin_instrs) = emit_string_literal_ptr("task_scope_exit", ssa);
    instrs.extend(origin_instrs);
    ScopeValues {
        instrs,
        options_input,
        options_operand,
        body_operand: body_value.operand,
        origin_ptr,
    }
}

fn call_scope(values: &mut ScopeValues, ssa: &mut LlvmBuilder) -> String {
    let run_decl = format!(
        "declare {} {}({}, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_ASYNC_TASK_SCOPE_RUN_STRUCTURAL,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(run_decl);
    let result = ssa.new_tmp("task_scope_result");
    values.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_ASYNC_TASK_SCOPE_RUN_STRUCTURAL.into(),
        args: vec![
            (ssa.pointer_type(), values.options_operand.clone()),
            (ssa.pointer_type(), values.body_operand.clone()),
            (ssa.pointer_type(), std::mem::take(&mut values.origin_ptr)),
        ],
    });

    result
}

fn release_scope_temporaries(
    body: MirExprId,
    options: Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    values: &mut ScopeValues,
    ssa: &mut LlvmBuilder,
) {
    // After the native scope frame finishes, release temporary options and lambdas under the borrowed-call
    // convention. Named owners stay with the caller.
    values.instrs.extend(release_borrowed_call_temporary(
        body,
        &values.body_operand,
        expr_map,
        ssa,
    ));
    if let Some(options_id) = options {
        let options_input = values
            .options_input
            .as_deref()
            .unwrap_or(&values.options_operand);
        values.instrs.extend(release_borrowed_call_temporary(
            options_id,
            options_input,
            expr_map,
            ssa,
        ));
        if values.options_input.is_some() {
            values
                .instrs
                .push(release_inline_arc(values.options_operand.clone(), ssa));
        }
    }
}
