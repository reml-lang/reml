//! Lowers diagnostic builtins while preserving type, dictionary, record, and borrowing boundaries.
use super::super::{
    emit_array_element_expr, emit_consumed_diagnostic_builder, emit_pointer_direct_call,
    emit_value_expr, ensure_call_arg_pointer, ensure_string_value, register_direct_call_decl,
    release_borrowed_call_temporary, release_inline_arc, resolve_builtin_call_kind,
    sanitize_llvm_ident, unwrap_inline_node, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId, MirExprKind, RecordBoundaryConversion,
};
use std::collections::HashMap;

pub(in crate::codegen) fn diagnostic_builder(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let message = ensure_string_value(
        emit_value_expr(args[0], expr_map, ssa),
        ssa,
        "diagnostic builder message",
    );
    let mut instrs = message.instrs;
    let symbol_name = "reml_std_errors_diagnostic_builder_v1";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), message.operand.clone())],
    );
    let result = ssa.new_tmp("diag_builder");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, message.operand.clone())],
    });
    instrs.extend(release_borrowed_call_temporary(
        args[0],
        &message.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn diagnostic_with_code(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let builder = emit_consumed_diagnostic_builder(args[0], expr_map, ssa);
    let code = ensure_string_value(
        emit_value_expr(args[1], expr_map, ssa),
        ssa,
        "diagnostic code",
    );
    let mut instrs = builder.instrs;
    instrs.extend(code.instrs);
    let symbol_name = "reml_std_errors_diagnostic_with_code_v1";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[
            (ssa.pointer_type(), builder.operand.clone()),
            (string_ty.clone(), code.operand.clone()),
        ],
    );
    let result = ssa.new_tmp("diag_with_code");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (ssa.pointer_type(), builder.operand),
            (string_ty, code.operand.clone()),
        ],
    });
    instrs.extend(release_borrowed_call_temporary(
        args[1],
        &code.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn diagnostic_add_hint(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let builder = emit_consumed_diagnostic_builder(args[0], expr_map, ssa);
    // `hint_text` は文字列をそのまま返すので、解放するかは中の文字列の式で決める。
    let owner = match expr_map.get(&args[1]).map(|hint| &hint.kind) {
        Some(MirExprKind::Call {
            callee,
            args: inner,
        }) if inner.len() == 1
            && matches!(
                resolve_builtin_call_kind(*callee, expr_map),
                Some(BuiltinCallKind::DiagnosticHintText)
            ) =>
        {
            inner[0]
        }
        _ => args[1],
    };
    let hint = ensure_string_value(
        emit_value_expr(args[1], expr_map, ssa),
        ssa,
        "diagnostic hint",
    );
    let mut instrs = builder.instrs;
    instrs.extend(hint.instrs);
    let symbol_name = "reml_std_errors_diagnostic_add_hint_v1";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[
            (ssa.pointer_type(), builder.operand.clone()),
            (string_ty.clone(), hint.operand.clone()),
        ],
    );
    let result = ssa.new_tmp("diag_add_hint");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (ssa.pointer_type(), builder.operand),
            (string_ty, hint.operand.clone()),
        ],
    });
    instrs.extend(release_borrowed_call_temporary(
        owner,
        &hint.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn diagnostic_from_error(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !(1..=2).contains(&args.len()) {
        return None;
    }
    let error = emit_value_expr(args[0], expr_map, ssa);
    // 文字列は箱が別に保持するので、呼び出しの後に元の一時値を解放する。
    let text = (error.ty == ssa.string_type()).then(|| error.operand.clone());
    let error = ensure_call_arg_pointer(error, ssa);
    if args.len() == 1 && expr_map.get(&args[0])?.ty == "StatisticsError" {
        let original = error.operand.clone();
        let mut result = emit_statistics_error_diagnostic(error, ssa)?;
        result.instrs.extend(release_borrowed_call_temporary(
            args[0], &original, expr_map, ssa,
        ));
        return Some(result);
    }
    if args.len() == 1 && expr_map.get(&args[0])?.ty == "CollectError" {
        let original = error.operand.clone();
        let mut result = emit_collect_error_diagnostic(error, ssa);
        result.instrs.extend(release_borrowed_call_temporary(
            args[0], &original, expr_map, ssa,
        ));
        return Some(result);
    }
    let mut instrs = error.instrs;
    let dictionary = if let Some(dictionary_id) = args.get(1) {
        let dictionary = emit_value_expr(*dictionary_id, expr_map, ssa);
        instrs.extend(dictionary.instrs);
        dictionary.operand
    } else {
        match expr_map.get(&args[0]).map(|expr| expr.ty.as_str()) {
            Some("Str") => "0".into(),
            Some("CollectError") => "1".into(),
            _ => return None,
        }
    };
    let symbol_name = "reml_std_errors_diagnostic_from_error_v1";
    let ret_ty = ssa.pointer_type();
    let call_args = vec![
        (ssa.pointer_type(), error.operand),
        ("i64".into(), dictionary),
    ];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("diag_from_error");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    let converted = RecordBoundaryConversion::for_type("Diagnostic")
        .expect("Diagnostic record boundary plan")
        .emit(&result, false, ssa);
    instrs.extend(converted.instrs);
    instrs.push(release_inline_arc(result, ssa));
    if let Some(text) = text {
        instrs.extend(release_borrowed_call_temporary(
            args[0], &text, expr_map, ssa,
        ));
    }
    Some(EmittedValue {
        ty: ret_ty,
        operand: converted.operand,
        instrs,
    })
}

fn emit_collect_error_diagnostic(error: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let mut instrs = error.instrs;
    let native = RecordBoundaryConversion::for_type("CollectError")
        .expect("CollectError record boundary plan")
        .emit(&error.operand, true, ssa);
    instrs.extend(native.instrs);
    let symbol = "reml_diagnostic_from_collect_error";
    let ret_ty = ssa.pointer_type();
    let args = vec![(ret_ty.clone(), native.operand.clone())];
    register_direct_call_decl(ssa, symbol, &ret_ty, &args);
    let result = ssa.new_tmp("collect_error_diagnostic");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{symbol}"),
        args,
    });
    instrs.push(release_inline_arc(native.operand, ssa));
    let converted = RecordBoundaryConversion::for_type("Diagnostic")
        .expect("Diagnostic record boundary plan")
        .emit(&result, false, ssa);
    instrs.extend(converted.instrs);
    instrs.push(release_inline_arc(result, ssa));
    EmittedValue {
        ty: ret_ty,
        operand: converted.operand,
        instrs,
    }
}

fn emit_statistics_error_diagnostic(
    error: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let mut instrs = error.instrs;
    let native =
        RecordBoundaryConversion::for_type("StatisticsError")?.emit(&error.operand, true, ssa);
    instrs.extend(native.instrs);
    let symbol = "reml_std_errors_diagnostic_from_error_v1";
    let ret_ty = ssa.pointer_type();
    let args = vec![(ret_ty.clone(), native.operand), ("i64".into(), "2".into())];
    register_direct_call_decl(ssa, symbol, &ret_ty, &args);
    let result = ssa.new_tmp("statistics_error_diagnostic");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{symbol}"),
        args,
    });
    let converted = RecordBoundaryConversion::for_type("Diagnostic")?.emit(&result, false, ssa);
    instrs.extend(converted.instrs);
    instrs.push(release_inline_arc(result, ssa));
    Some(EmittedValue {
        ty: ret_ty,
        operand: converted.operand,
        instrs,
    })
}

pub(in crate::codegen) fn diagnostic_hint_text(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    Some(ensure_string_value(
        emit_value_expr(args[0], expr_map, ssa),
        ssa,
        "diagnostic hint text",
    ))
}

pub(in crate::codegen) fn diagnostic_finish(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let builder = emit_consumed_diagnostic_builder(args[0], expr_map, ssa);
    Some(finish_diagnostic(builder, ssa))
}

fn finish_diagnostic(builder: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let native = emit_pointer_direct_call(
        "reml_std_errors_diagnostic_finish_v1",
        "diag_finish",
        vec![builder],
        ssa,
    );
    let native_owner = native.operand.clone();
    let mut diagnostic = relayout_diagnostic(native, false, ssa);
    diagnostic
        .instrs
        .push(release_inline_arc(native_owner, ssa));
    diagnostic
}

fn relayout_diagnostic(
    mut value: EmittedValue,
    to_native: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let converted = RecordBoundaryConversion::for_type("Diagnostic")
        .expect("Diagnostic record boundary plan")
        .emit(&value.operand, to_native, ssa);
    value.instrs.extend(converted.instrs);
    value.operand = converted.operand;
    value
}

// Read only inline JSON, without introducing a MIR expression map or ownership state.
pub(in crate::codegen) fn inline_builder(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let message = ensure_string_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "diagnostic builder message",
    );
    let mut instrs = message.instrs;
    let symbol_name = "reml_std_errors_diagnostic_builder_v1";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), message.operand.clone())],
    );
    let result = ssa.new_tmp("diag_builder");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, message.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Read only inline JSON, without introducing a MIR expression map or ownership state.
pub(in crate::codegen) fn inline_string_update(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let builder = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let value = ensure_string_value(
        emit_array_element_expr(&args[1], ssa),
        ssa,
        "diagnostic builder string argument",
    );
    let mut instrs = builder.instrs;
    instrs.extend(value.instrs);
    let (symbol_name, prefix) = match kind {
        BuiltinCallKind::DiagnosticWithCode => {
            ("reml_std_errors_diagnostic_with_code_v1", "diag_with_code")
        }
        BuiltinCallKind::DiagnosticAddHint => {
            ("reml_std_errors_diagnostic_add_hint_v1", "diag_add_hint")
        }
        _ => unreachable!(),
    };
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    let call_args = vec![
        (ssa.pointer_type(), builder.operand),
        (string_ty, value.operand),
    ];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp(prefix);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Read only inline JSON, without introducing a MIR expression map or ownership state.

// Read only inline JSON, without introducing a MIR expression map or ownership state.
pub(in crate::codegen) fn inline_hint_text(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    Some(ensure_string_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "diagnostic hint text",
    ))
}

// Read only inline JSON, without introducing a MIR expression map or ownership state.
pub(in crate::codegen) fn inline_from_error(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !(1..=2).contains(&args.len()) {
        return None;
    }
    let error = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    if args.len() == 1
        && unwrap_inline_node(&args[0])
            .get("ty")
            .and_then(serde_json::Value::as_str)
            == Some("StatisticsError")
    {
        let original = error.operand.clone();
        let mut result = emit_statistics_error_diagnostic(error, ssa)?;
        if ssa.owned_closure_temporaries.remove(&original) {
            result.instrs.push(release_inline_arc(original, ssa));
        }
        return Some(result);
    }
    if args.len() == 1
        && unwrap_inline_node(&args[0])
            .get("ty")
            .and_then(serde_json::Value::as_str)
            == Some("CollectError")
    {
        let original = error.operand.clone();
        let mut result = emit_collect_error_diagnostic(error, ssa);
        if ssa.owned_closure_temporaries.remove(&original) {
            result.instrs.push(release_inline_arc(original, ssa));
        }
        return Some(result);
    }
    let mut instrs = error.instrs;
    let dictionary = if let Some(dictionary) = args.get(1) {
        let dictionary = emit_array_element_expr(dictionary, ssa);
        instrs.extend(dictionary.instrs);
        dictionary.operand
    } else {
        let ty = unwrap_inline_node(&args[0])
            .get("ty")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Str");
        if ty == "CollectError" { "1" } else { "0" }.into()
    };
    let symbol_name = "reml_std_errors_diagnostic_from_error_v1";
    let ret_ty = ssa.pointer_type();
    let call_args = vec![
        (ssa.pointer_type(), error.operand),
        ("i64".into(), dictionary),
    ];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("diag_from_error");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    // Custom hooks bypass the usual authored-provider route, so explicitly convert
    // Diagnostic from the native layout to the structural layout used by Reml.
    let converted = RecordBoundaryConversion::for_type("Diagnostic")
        .expect("Diagnostic record boundary plan")
        .emit(&result, false, ssa);
    instrs.extend(converted.instrs);
    instrs.push(release_inline_arc(result, ssa));
    Some(EmittedValue {
        ty: ret_ty,
        operand: converted.operand,
        instrs,
    })
}

// Read only inline JSON, without introducing a MIR expression map or ownership state.
pub(in crate::codegen) fn inline_diagnostic_finish(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let [builder] = args else { return None };
    Some(finish_diagnostic(
        emit_array_element_expr(builder, ssa),
        ssa,
    ))
}
