//! Lowers diagnostic and audit builtins while preserving type, dictionary, record, and borrowing boundaries.
use super::super::{
    emit_array_element_expr, emit_consumed_diagnostic_builder, emit_pointer_direct_call,
    emit_value_expr, ensure_call_arg_pointer, ensure_string_value, library_callbacks,
    register_direct_call_decl, release_borrowed_call_temporary, release_inline_arc,
    sanitize_llvm_ident, unwrap_inline_node, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId, RecordBoundaryConversion,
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
        args: vec![(string_ty, message.operand)],
    });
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
            (string_ty, code.operand),
        ],
    });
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
            (string_ty, hint.operand),
        ],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn diagnostic_attach_audit(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let builder = emit_consumed_diagnostic_builder(args[0], expr_map, ssa);
    let audit = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = builder.instrs;
    instrs.extend(audit.instrs);
    let symbol_name = "reml_std_errors_diagnostic_attach_audit_v1";
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[
            (ssa.pointer_type(), builder.operand.clone()),
            (ssa.pointer_type(), audit.operand.clone()),
        ],
    );
    let result = ssa.new_tmp("diag_attach_audit");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (ssa.pointer_type(), builder.operand),
            (ssa.pointer_type(), audit.operand),
        ],
    });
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
    let error = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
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

pub(in crate::codegen) fn diagnostic_new_uuid(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let symbol_name = "reml_std_errors_diagnostic_new_uuid_v1";
    let ret_ty = ssa.string_type();
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &[]);
    let result = ssa.new_tmp("diagnostic_uuid");
    Some(EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
            args: Vec::new(),
        }],
    })
}

pub(in crate::codegen) fn diagnostics_emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let diagnostic = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let source = diagnostic.operand.clone();
    let mut result = emit_diagnostic_to_sink(kind, diagnostic, ssa);
    result.instrs.extend(release_borrowed_call_temporary(
        args[0], &source, expr_map, ssa,
    ));
    Some(result)
}

fn emit_diagnostic_to_sink(
    kind: BuiltinCallKind,
    diagnostic: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (symbol, prefix) = match kind {
        BuiltinCallKind::DiagnosticEmit => {
            ("reml_std_errors_diagnostic_emit_v1", "errors_diag_emit")
        }
        BuiltinCallKind::DiagnosticsEmit => ("reml_std_system_diagnostics_emit", "diag_emit"),
        _ => unreachable!(),
    };
    let native = relayout_diagnostic(diagnostic, true, ssa);
    let native_owner = native.operand.clone();
    let mut result = emit_pointer_direct_call(symbol, prefix, vec![native], ssa);
    result.instrs.push(release_inline_arc(native_owner, ssa));
    result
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

pub(in crate::codegen) fn audit_emit(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let diagnostic = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let sink = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = diagnostic.instrs;
    instrs.extend(sink.instrs);
    let symbol_name = "reml_std_system_audit_emit";
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[
            (ssa.pointer_type(), diagnostic.operand.clone()),
            (ssa.pointer_type(), sink.operand.clone()),
        ],
    );
    let result = ssa.new_tmp("audit_emit");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (ssa.pointer_type(), diagnostic.operand),
            (ssa.pointer_type(), sink.operand),
        ],
    });
    library_callbacks::checkpoint(symbol_name, &instrs, ssa);
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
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
pub(in crate::codegen) fn inline_diagnostic_record_call(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let expected = if kind == BuiltinCallKind::DiagnosticAttachAudit {
        2
    } else {
        1
    };
    if args.len() != expected {
        return None;
    }
    let first = emit_array_element_expr(&args[0], ssa);
    Some(match kind {
        BuiltinCallKind::DiagnosticAttachAudit => {
            let audit = emit_array_element_expr(&args[1], ssa);
            emit_pointer_direct_call(
                "reml_std_errors_diagnostic_attach_audit_v1",
                "diag_attach_audit",
                vec![first, audit],
                ssa,
            )
        }
        BuiltinCallKind::DiagnosticFinish => finish_diagnostic(first, ssa),
        BuiltinCallKind::DiagnosticEmit | BuiltinCallKind::DiagnosticsEmit => {
            let diagnostic = ensure_call_arg_pointer(first, ssa);
            let source = diagnostic.operand.clone();
            let mut result = emit_diagnostic_to_sink(kind, diagnostic, ssa);
            if ssa.owned_closure_temporaries.remove(&source) {
                result.instrs.push(release_inline_arc(source, ssa));
            }
            result
        }
        _ => unreachable!(),
    })
}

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
pub(in crate::codegen) fn inline_new_uuid(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let symbol_name = "reml_std_errors_diagnostic_new_uuid_v1";
    let ret_ty = ssa.string_type();
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &[]);
    let result = ssa.new_tmp("diagnostic_uuid");
    Some(EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
            args: Vec::new(),
        }],
    })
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
