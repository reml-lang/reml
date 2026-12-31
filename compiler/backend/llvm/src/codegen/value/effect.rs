//! Lowers effect performance, handler installation, and the resume ABI.
use super::super::{
    append_native_launch_id, box_unless_pointer, build_effect_handle_target_function,
    build_effect_handler_function, build_effect_resume_stub, coerce_emitted_value_to_llvm_type,
    collect_handle_capture_values, emit_handler_env_tuple, emit_managed_value_retain,
    emit_raw_string_owner_call, emit_string_literal_ptr, emit_value_expr, ensure_bool_value,
    ensure_f64_value, ensure_i64_value, ensure_string_value, ensure_typed_call_arg_pointer,
    handle_escape,
    explicit_return, expr_binding_requires_managed_retain, extract_local_name_from_summary, handler_stub_symbol,
    infer_expr_llvm_type, inline_aggregate, is_closure_type_token, map_type_token_to_llvm,
    parse_result_llvm_type, register_effect_handle_run_decl, register_perform_decl,
    register_refcount_decls, register_resume_invoke_decl, register_resume_trampoline_decl,
    release_borrowed_call_temporary, release_inline_arc, resume_stub_symbol, sanitize_llvm_symbol,
    EmittedValue, HandlerCaptureInfo, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, MirExprKind,
    MirHandlerDecl, MirHandlerEntry, MirHandlerParam, INTRINSIC_DEC_REF,
    INTRINSIC_EFFECT_HANDLE_RUN, INTRINSIC_EFFECT_HANDLE_RUN_OWNED, INTRINSIC_INC_REF,
    INTRINSIC_PERFORM, INTRINSIC_PERFORM_OWNED, INTRINSIC_PERFORM_STANDARD_IO_OWNED,
    INTRINSIC_RESUME_INVOKE,
};
use std::collections::HashMap;

/// 利用者が定義した操作の結果、`handle` と `resume` の結果は、受け取り側が所有する。
pub(in crate::codegen) fn result_is_owned(expr: &MirExpr, ssa: &LlvmBuilder) -> bool {
    !ssa.is_wasm_target()
        && match &expr.kind {
            MirExprKind::Handle { .. } | MirExprKind::Resume { .. } => true,
            MirExprKind::PerformCall {
                effect,
                standard_io,
                ..
            } => !standard_io && (is_user_operation(effect) || returns_task_value(effect)),
            _ => false,
        }
}

fn is_user_operation(effect: &str) -> bool {
    !effect.starts_with("effect.")
}

/// タスクの結果を、所有権付きの箱で受け取る操作か。
fn returns_task_value(effect: &str) -> bool {
    matches!(effect, "effect.async.join" | "effect.async.race_take")
}

/// 共通の参照カウントで、ハンドラとの受け渡しの所有権を表せる型か。
fn is_transferable_pointer(ty: &str, ssa: &LlvmBuilder) -> bool {
    ssa.uses_generic_refcount(ty) || is_closure_type_token(ty)
}

/// 値を箱に入れ、所有権ごとハンドラの境界を越えて渡す。
///
/// 二つ目の値は、受け取り側が箱を `dec_ref` で解放できるかを表す。
fn transfer(
    expr_id: MirExprId,
    mut value: EmittedValue,
    borrowed: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, bool) {
    let source_ty = expr_map.get(&expr_id).map(|expr| expr.ty.as_str());
    if ssa.is_wasm_target() {
        return (box_unless_pointer(value, source_ty, ssa), false);
    }
    if value.ty == ssa.pointer_type() {
        if borrowed {
            let retain = emit_managed_value_retain(&value.operand, &value.ty, source_ty, ssa);
            value.instrs.extend(retain);
        }
        let owned = source_ty.is_some_and(|ty| is_transferable_pointer(ty, ssa));
        return (value, owned);
    }
    let owned = value.ty != parse_result_llvm_type(ssa);
    let raw_string = (value.ty == ssa.string_type()).then(|| value.operand.clone());
    let mut boxed = ensure_typed_call_arg_pointer(value, source_ty, ssa);
    if let Some(raw) = raw_string {
        // 文字列の箱は自分の参照を持つので、元の一時値は別に解放する。
        let release = release_borrowed_call_temporary(expr_id, &raw, expr_map, ssa);
        boxed.instrs.extend(release);
    }
    (boxed, owned)
}

/// 節や対象式の結果を、所有権付きの箱にする。
pub(in crate::codegen) fn transfer_result(
    body: MirExprId,
    operand: String,
    ty: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, bool) {
    let borrowed = returns_borrowed(body, expr_map, ssa);
    let value = EmittedValue {
        ty,
        operand,
        instrs: Vec::new(),
    };
    transfer(body, value, borrowed, expr_map, ssa)
}

/// 節の引数や捕捉した値を、そのまま結果として返すか。
///
/// ブロックを抜けた後も束縛が見える名前は、節の外側に所有者がいる。
fn returns_borrowed(
    body: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    let Some(expr) = expr_map.get(&body) else {
        return false;
    };
    match &expr.kind {
        MirExprKind::Block {
            tail: Some(tail), ..
        } => {
            // これらの型は、ブロックの出口で既に参照を増やしている。
            let retained = ssa.is_inline_owned_aggregate(&expr.ty)
                || is_closure_type_token(&expr.ty)
                || super::super::is_erased_type_variable(&expr.ty);
            !retained && returns_borrowed(*tail, expr_map, ssa)
        }
        MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary)
            .is_some_and(|name| {
                ssa.resolve_local(&name).is_some()
                    || ssa.resolve_param(&name).is_some()
                    || ssa.resolve_module_binding(&name).is_some()
            }),
        _ => expr_binding_requires_managed_retain(body, expr_map, ssa),
    }
}

/// ハンドラの境界から受け取った値を取り出し、不要になった箱を解放する。
pub(in crate::codegen) fn receive(
    expected_ty: String,
    source_ty: Option<&str>,
    received: EmittedValue,
    context: &str,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let owner = received.operand.clone();
    let release = !ssa.is_wasm_target();
    if release {
        if let Some(aggregate) = source_ty
            .and_then(|ty| inline_aggregate::from_type_token(ty, &ssa.type_mapping))
        {
            let mut value = aggregate.unbox_value(received, ssa);
            let retain = emit_managed_value_retain(&value.operand, &value.ty, source_ty, ssa);
            value.instrs.extend(retain);
            value.instrs.push(release_inline_arc(owner, ssa));
            return value;
        }
    }
    let string = expected_ty == ssa.string_type();
    let mut value = if expected_ty == "i64" {
        ensure_i64_value(received, ssa, context)
    } else if expected_ty == ssa.bool_type() {
        ensure_bool_value(received, ssa, context)
    } else if string {
        ensure_string_value(received, ssa, context)
    } else if expected_ty == "i32" {
        coerce_emitted_value_to_llvm_type(received, "i32", source_ty, ssa, context)
    } else if expected_ty == "double" {
        ensure_f64_value(received, ssa, context)
    } else {
        return received;
    };
    if release {
        if string {
            let retain = emit_raw_string_owner_call(&value.operand, true, ssa);
            value.instrs.extend(retain);
        }
        value.instrs.push(release_inline_arc(owner, ssa));
    }
    value
}

pub(in crate::codegen) fn yield_value(
    argument: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = emit_value_expr(argument, expr_map, ssa);
    let string_cleanup = if value.ty == ssa.string_type() {
        release_borrowed_call_temporary(argument, &value.operand, expr_map, ssa)
    } else {
        Vec::new()
    };
    let retain = value.ty == ssa.pointer_type()
        && expr_binding_requires_managed_retain(argument, expr_map, ssa);
    let source_type = expr_map.get(&argument).map(|expr| expr.ty.as_str());
    let boxed = ensure_typed_call_arg_pointer(value, source_type, ssa);
    let mut instrs = boxed.instrs;
    instrs.extend(string_cleanup);
    let ptr = ssa.pointer_type();
    if retain && boxed.operand != "null" {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_INC_REF.into(),
            args: vec![(ptr.clone(), boxed.operand.clone())],
        });
    }
    ssa.register_decl(format!("declare void @reml_generator_yield_owned({ptr})"));
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: "@reml_generator_yield_owned".into(),
        args: vec![(ptr.clone(), boxed.operand)],
    });
    EmittedValue {
        ty: ptr,
        operand: "null".into(),
        instrs,
    }
}

pub(in crate::codegen) fn perform(
    expr_id: MirExprId,
    effect: &str,
    standard_io: bool,
    argument: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = emit_value_expr(*argument, expr_map, ssa);
    let native_io = standard_io && !ssa.is_wasm_target();
    let user_operation = !standard_io && is_user_operation(effect);
    let borrowed_payload = native_io
        && value.ty == ssa.pointer_type()
        && expr_binding_requires_managed_retain(*argument, expr_map, ssa);
    let (value, owned_payload) = if user_operation {
        let borrowed = expr_binding_requires_managed_retain(*argument, expr_map, ssa);
        transfer(*argument, value, borrowed, expr_map, ssa)
    } else {
        let source_ty = expr_map.get(argument).map(|expr| expr.ty.as_str());
        (box_unless_pointer(value, source_ty, ssa), false)
    };
    let mut instrs = value.instrs;
    let standard_name = standard_io.then(|| {
        let operation = effect.rsplit([':', '.']).next().unwrap_or(effect);
        format!(
            "{}::{operation}",
            reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER
        )
    });
    let (effect_ptr, effect_instrs) =
        emit_string_literal_ptr(standard_name.as_deref().unwrap_or(effect), ssa);
    instrs.extend(effect_instrs);
    let result = ssa.new_tmp("perform");
    if borrowed_payload {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_INC_REF.into(),
            args: vec![(ssa.pointer_type(), value.operand.clone())],
        });
    }
    // spawn は必要な参照をキュー側で保持する。呼び出し式で作った
    // ラムダだけをここで解放し、既存の束縛から借りた参照には触れない。
    let spawned_closure = (!ssa.is_wasm_target()
        && matches!(
            effect,
            "effect.async.spawn" | "effect.async.spawn_try" | "effect.async.race_arm"
        )
        && expr_map
            .get(argument)
            .is_some_and(|arg| matches!(arg.kind, MirExprKind::Lambda { .. })))
    .then(|| value.operand.clone());
    let mut args = vec![(ssa.pointer_type(), effect_ptr), (value.ty, value.operand)];
    let callee = if native_io {
        let pointer = ssa.pointer_type();
        ssa.register_decl(format!(
            "declare {pointer} {INTRINSIC_PERFORM_STANDARD_IO_OWNED}({pointer}, {pointer}, i64)"
        ));
        append_native_launch_id(&mut instrs, &mut args, ssa);
        INTRINSIC_PERFORM_STANDARD_IO_OWNED
    } else if owned_payload && args[1].1 != "null" {
        let pointer = ssa.pointer_type();
        ssa.register_decl(format!(
            "declare {pointer} {INTRINSIC_PERFORM_OWNED}({pointer}, {pointer})"
        ));
        INTRINSIC_PERFORM_OWNED
    } else {
        register_perform_decl(ssa);
        INTRINSIC_PERFORM
    };
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args,
    });
    if let Some(closure) = spawned_closure {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_DEC_REF.into(),
            args: vec![(ssa.pointer_type(), closure)],
        });
    }
    if ssa.record_panic_checkpoint && crate::codegen::panic_flow::effect_can_panic(effect) {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let performed = EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    };
    let expected_ty = infer_expr_llvm_type(expr_id, expr_map, ssa);
    if user_operation || returns_task_value(effect) {
        let source_ty = expr_map.get(&expr_id).map(|expr| expr.ty.as_str());
        receive(expected_ty, source_ty, performed, "perform", ssa)
    } else {
        finish_perform(expected_ty, performed, ssa)
    }
}

pub(in crate::codegen) fn handle(
    expr_id: MirExprId,
    target: &MirExprId,
    handler: &MirHandlerDecl,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let PreparedHandle {
        capture_infos,
        env_operand,
        mut instrs,
        resume_symbol,
    } = prepare_handle(expr_id, target, handler, expr_map, ssa);
    let handlers = install_entries(expr_id, target, handler, &capture_infos, expr_map, ssa);
    let target_symbol = install_target(
        expr_id,
        target,
        &capture_infos,
        &handlers,
        &resume_symbol,
        expr_map,
        ssa,
    );
    let handled = ssa.new_tmp("handle_run");
    let escapes = expr_map
        .get(&expr_id)
        .is_some_and(|expr| handle_escape::escapes(expr, expr_map));
    if escapes && ssa.record_panic_checkpoint && !ssa.is_wasm_target() {
        instrs.extend(handle_escape::run(
            target_symbol,
            env_operand,
            handled.clone(),
            ssa,
        ));
    } else {
        if escapes {
            explicit_return::unsupported(expr_id, ssa);
        }
        let callee = if ssa.is_wasm_target() || env_operand == "null" {
            INTRINSIC_EFFECT_HANDLE_RUN
        } else {
            INTRINSIC_EFFECT_HANDLE_RUN_OWNED
        };
        register_effect_handle_run_decl(ssa, callee);
        instrs.push(LlvmInstr::Call {
            result: Some(handled.clone()),
            ret_ty: ssa.pointer_type(),
            callee: callee.into(),
            args: vec![
                (ssa.pointer_type(), target_symbol),
                (ssa.pointer_type(), env_operand),
            ],
        });
    }
    // ハンドラ本体の panic は null を返す。通常の戻り値を取り出す前に
    // 呼び出し元の後始末へ分岐し、最初の診断を保つ。
    if ssa.record_panic_checkpoint && !ssa.is_wasm_target() {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let expected_ty = infer_expr_llvm_type(expr_id, expr_map, ssa);
    let handled = EmittedValue {
        ty: ssa.pointer_type(),
        operand: handled,
        instrs,
    };
    let source_ty = expr_map.get(&expr_id).map(|expr| expr.ty.as_str());
    receive(expected_ty, source_ty, handled, "handle resume", ssa)
}

pub(in crate::codegen) fn resume(
    ty: &str,
    value: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let payload = emit_value_expr(*value, expr_map, ssa);
    if ssa.resolve_param("resume").is_none() {
        let source_ty = expr_map.get(value).map(|expr| expr.ty.as_str());
        let payload = box_unless_pointer(payload, source_ty, ssa);
        let mut instrs = payload.instrs;
        instrs.push(LlvmInstr::Comment(
            "resume outside handler -> passthrough".into(),
        ));
        return EmittedValue {
            ty: payload.ty,
            operand: payload.operand,
            instrs,
        };
    }
    let borrowed = expr_binding_requires_managed_retain(*value, expr_map, ssa);
    let (payload, _) = transfer(*value, payload, borrowed, expr_map, ssa);
    let mut instrs = payload.instrs;
    register_resume_invoke_decl(ssa);
    let result = ssa.new_tmp("resume_call");
    instrs.push(LlvmInstr::Comment("resume call via resume frame".into()));
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_RESUME_INVOKE.into(),
        args: vec![
            (ssa.pointer_type(), "%resume".into()),
            (ssa.pointer_type(), payload.operand),
        ],
    });
    // 再開した計算か後続の操作節が panic すると null が返る。値を取り出す前に
    // この節の後始末へ分岐し、最初の診断を保つ。
    if ssa.record_panic_checkpoint && !ssa.is_wasm_target() {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let resumed = EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    };
    let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    receive(expected_ty, Some(ty), resumed, "resume", ssa)
}

struct PreparedHandle {
    capture_infos: Vec<HandlerCaptureInfo>,
    env_operand: String,
    instrs: Vec<LlvmInstr>,
    resume_symbol: String,
}
fn prepare_handle(
    expr_id: MirExprId,
    target: &MirExprId,
    handler: &MirHandlerDecl,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> PreparedHandle {
    let mut instrs = Vec::new();
    let capture_values = collect_handle_capture_values(*target, handler, expr_map, ssa);
    let capture_infos: Vec<HandlerCaptureInfo> = capture_values
        .iter()
        .map(|capture| capture.info.clone())
        .collect();
    let env_value = emit_handler_env_tuple(&capture_values, ssa);
    let env_operand = env_value.operand.clone();
    instrs.extend(env_value.instrs);
    let resume_symbol = resume_stub_symbol(ssa.current_function_name(), &handler.name, expr_id);
    register_resume_trampoline_decl(ssa);
    let resume_fn = build_effect_resume_stub(resume_symbol.clone(), ssa.pointer_type());
    ssa.push_inline_lambda_function(resume_fn);
    PreparedHandle {
        capture_infos,
        env_operand,
        instrs,
        resume_symbol,
    }
}

fn install_operation(
    expr_id: MirExprId,
    handler_name: &str,
    operation: (&str, &[MirHandlerParam], &MirExprId),
    capture_infos: &[HandlerCaptureInfo],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (String, String) {
    let (name, params, body) = operation;
    let effect_name = if handler_name == "Generator" {
        format!("effect.generator.{name}")
    } else {
        format!("{}::{name}", handler_name)
    };
    let handler_symbol = handler_stub_symbol(ssa.current_function_name(), &effect_name, expr_id);
    let handler_fn = build_effect_handler_function(
        handler_symbol.clone(),
        params,
        *body,
        expr_map,
        ssa,
        capture_infos,
    );
    ssa.push_inline_lambda_function(handler_fn);
    (effect_name, handler_symbol)
}

fn install_return(
    expr_id: MirExprId,
    handler_name: &str,
    target: &MirExprId,
    returning: (&String, &MirExprId),
    capture_infos: &[HandlerCaptureInfo],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let (value_ident, body) = returning;
    let effect_name = if handler_name == "Generator" {
        "effect.generator.return".to_string()
    } else {
        format!("{}::return", handler_name)
    };
    let handler_symbol = handler_stub_symbol(ssa.current_function_name(), &effect_name, expr_id);
    let params = vec![MirHandlerParam {
        name: value_ident.clone(),
        ty: expr_map
            .get(target)
            .map(|expr| expr.ty.clone())
            .unwrap_or_default(),
    }];
    let handler_fn = build_effect_handler_function(
        handler_symbol.clone(),
        &params,
        *body,
        expr_map,
        ssa,
        capture_infos,
    );
    ssa.push_inline_lambda_function(handler_fn);
    handler_symbol
}

struct RegisteredHandlers {
    operations: Vec<(String, String)>,
    returning: Option<String>,
}
fn install_entries(
    expr_id: MirExprId,
    target: &MirExprId,
    handler: &MirHandlerDecl,
    capture_infos: &[HandlerCaptureInfo],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> RegisteredHandlers {
    let mut operations = Vec::new();
    let mut returning = None;
    for entry in &handler.entries {
        match entry {
            MirHandlerEntry::Operation { name, params, body } => {
                operations.push(install_operation(
                    expr_id,
                    &handler.name,
                    (name, params, body),
                    capture_infos,
                    expr_map,
                    ssa,
                ))
            }
            MirHandlerEntry::Return { value_ident, body } => {
                returning = Some(install_return(
                    expr_id,
                    &handler.name,
                    target,
                    (value_ident, body),
                    capture_infos,
                    expr_map,
                    ssa,
                ))
            }
        }
    }
    RegisteredHandlers {
        operations,
        returning,
    }
}

fn install_target(
    expr_id: MirExprId,
    target: &MirExprId,
    capture_infos: &[HandlerCaptureInfo],
    handlers: &RegisteredHandlers,
    resume_symbol: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let target_symbol = sanitize_llvm_symbol(&format!(
        "@reml_effect_target_{}_{}",
        ssa.current_function_name(),
        expr_id
    ));
    let target_fn = build_effect_handle_target_function(
        target_symbol.clone(),
        *target,
        expr_map,
        ssa,
        capture_infos,
        &handlers.operations,
        resume_symbol,
        handlers.returning.as_deref(),
    );
    ssa.push_inline_lambda_function(target_fn);
    target_symbol
}

fn finish_perform(
    expected_ty: String,
    performed: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if expected_ty == "i64" {
        ensure_i64_value(performed, ssa, "perform")
    } else if expected_ty == ssa.bool_type() {
        ensure_bool_value(performed, ssa, "perform")
    } else if expected_ty == ssa.string_type() {
        ensure_string_value(performed, ssa, "perform")
    } else {
        performed
    }
}
