//! Lowers system runtime and inspect builtins. The parent starts and ends cleanup scopes.
use super::super::{
    emit_array_element_expr, emit_value_expr, emit_zero_arg_direct_call, ensure_call_arg_pointer,
    register_direct_call_decl, release_borrowed_call_temporary, release_inline_arc,
    sanitize_llvm_ident, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn runtime_platform_info(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_platform_system_env_platform_info",
        "runtime_platform_info",
        ssa,
    ))
}

pub(in crate::codegen) fn runtime_has_capability(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let id_value = emit_value_expr(args[0], expr_map, ssa);
    let id_was_boxed = id_value.ty != ssa.pointer_type();
    let id = ensure_call_arg_pointer(id_value, ssa);
    let id_operand = id.operand.clone();
    let mut instrs = id.instrs;
    let call_args = vec![(ssa.pointer_type(), id.operand)];
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_has_capability",
        &ssa.bool_type(),
        &call_args,
    );
    let result = ssa.new_tmp("runtime_has_capability");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.bool_type(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_has_capability")
        ),
        args: call_args.clone(),
    });
    if id_was_boxed {
        instrs.push(release_inline_arc(id_operand, ssa));
    } else {
        instrs.extend(release_borrowed_call_temporary(
            args[0],
            &id_operand,
            expr_map,
            ssa,
        ));
    }
    Some(EmittedValue {
        ty: ssa.bool_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_plugin_invoke(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    let mut temporaries = Vec::new();
    for arg in args {
        let raw = emit_value_expr(*arg, expr_map, ssa);
        let was_boxed = raw.ty != ssa.pointer_type();
        let value = ensure_call_arg_pointer(raw, ssa);
        instrs.extend(value.instrs);
        temporaries.push((*arg, value.operand.clone(), was_boxed));
        call_args.push((ssa.pointer_type(), value.operand));
    }
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_plugin_invoke",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_plugin_invoke");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@reml_std_system_runtime_plugin_invoke".into(),
        args: call_args,
    });
    for (arg, operand, was_boxed) in temporaries {
        if was_boxed {
            instrs.push(release_inline_arc(operand, ssa));
        } else {
            instrs.extend(release_borrowed_call_temporary(
                arg, &operand, expr_map, ssa,
            ));
        }
    }
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_execution_scope(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 5 {
        return None;
    }
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    for arg in args {
        let value = ensure_call_arg_pointer(emit_value_expr(*arg, expr_map, ssa), ssa);
        instrs.extend(value.instrs);
        call_args.push((ssa.pointer_type(), value.operand));
    }
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_scope",
        &ret_ty,
        &call_args,
    );
    let scope_handle = ssa.new_tmp("runtime_execution_scope");
    instrs.push(LlvmInstr::Call {
        result: Some(scope_handle.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_scope")
        ),
        args: call_args,
    });
    ssa.register_decl(format!(
        "declare {} @reml_adt_new(i32, {})",
        ssa.pointer_type(),
        ssa.pointer_type()
    ));
    let result = ssa.new_tmp("runtime_execution_scope_result");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@reml_adt_new".into(),
        args: vec![
            ("i32".into(), "0".into()),
            (ssa.pointer_type(), scope_handle),
        ],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_verify_capability(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let id = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = id.instrs;
    let call_args = vec![(ssa.pointer_type(), id.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_verify_capability",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_verify_capability");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_verify_capability")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_verify_capability_stage(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let id = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let requirement = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = Vec::new();
    instrs.extend(id.instrs);
    instrs.extend(requirement.instrs);
    let call_args = vec![
        (ssa.pointer_type(), id.operand),
        (ssa.pointer_type(), requirement.operand),
    ];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_verify_capability_stage",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_verify_capability_stage");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_verify_capability_stage")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_verify_requirement_set(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let contract = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = contract.instrs;
    let call_args = vec![(ssa.pointer_type(), contract.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_verify_requirement_set",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_verify_requirement_set");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_verify_requirement_set")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_register_bridge(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let descriptor = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = descriptor.instrs;
    let call_args = vec![(ssa.pointer_type(), descriptor.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_register_bridge",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_register_bridge");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_register_bridge")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_describe_bridge(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let id_value = emit_value_expr(args[0], expr_map, ssa);
    let id_was_boxed = id_value.ty != ssa.pointer_type();
    let id = ensure_call_arg_pointer(id_value, ssa);
    let id_operand = id.operand.clone();
    let mut instrs = id.instrs;
    let call_args = vec![(ssa.pointer_type(), id.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_describe_bridge",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_describe_bridge");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_describe_bridge")
        ),
        args: call_args,
    });
    if id_was_boxed {
        instrs.push(release_inline_arc(id_operand, ssa));
    } else {
        instrs.extend(release_borrowed_call_temporary(
            args[0],
            &id_operand,
            expr_map,
            ssa,
        ));
    }
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn runtime_acquire_bridge(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let id = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = id.instrs;
    let call_args = vec![(ssa.pointer_type(), id.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_acquire_bridge",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_acquire_bridge");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_acquire_bridge")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn inspect_sub_scope(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let path_value = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let scope_operand = scope_value.operand.clone();
    let path_operand = path_value.operand.clone();
    let mut instrs = Vec::new();
    instrs.extend(scope_value.instrs);
    instrs.extend(path_value.instrs);
    let call_args = vec![
        (ssa.pointer_type(), scope_value.operand),
        (ssa.pointer_type(), path_value.operand),
    ];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_sub_scope",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_sub_scope");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_sub_scope")
        ),
        args: call_args,
    });
    instrs.extend(release_borrowed_call_temporary(
        args[0],
        &scope_operand,
        expr_map,
        ssa,
    ));
    instrs.extend(release_borrowed_call_temporary(
        args[1],
        &path_operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn inspect_registry(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let scope_operand = scope_value.operand.clone();
    let mut instrs = scope_value.instrs;
    let call_args = vec![(ssa.pointer_type(), scope_value.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_registry",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_registry");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_registry")
        ),
        args: call_args,
    });
    instrs.extend(release_borrowed_call_temporary(
        args[0],
        &scope_operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn inspect_resolved_limits(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let scope_operand = scope_value.operand.clone();
    let mut instrs = scope_value.instrs;
    let call_args = vec![(ssa.pointer_type(), scope_value.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_resolved_limits",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_resolved_limits");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_resolved_limits")
        ),
        args: call_args,
    });
    instrs.extend(release_borrowed_call_temporary(
        args[0],
        &scope_operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_platform_info(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    Some(emit_zero_arg_direct_call(
        "reml_std_platform_system_env_platform_info",
        "runtime_platform_info",
        ssa,
    ))
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_has_capability(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let id = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let mut instrs = id.instrs;
    let call_args = vec![(ssa.pointer_type(), id.operand)];
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_has_capability",
        &ssa.bool_type(),
        &call_args,
    );
    let result = ssa.new_tmp("runtime_has_capability");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.bool_type(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_runtime_has_capability")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ssa.bool_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_plugin_invoke(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    for arg in args {
        let value = ensure_call_arg_pointer(emit_array_element_expr(arg, ssa), ssa);
        instrs.extend(value.instrs);
        call_args.push((ssa.pointer_type(), value.operand));
    }
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_runtime_plugin_invoke",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("runtime_plugin_invoke");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@reml_std_system_runtime_plugin_invoke".into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_execution_scope(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 5 {
        return None;
    }
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    for arg in args {
        let value = ensure_call_arg_pointer(emit_array_element_expr(arg, ssa), ssa);
        instrs.extend(value.instrs);
        call_args.push((ssa.pointer_type(), value.operand));
    }
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_scope",
        &ret_ty,
        &call_args,
    );
    let scope_handle = ssa.new_tmp("runtime_execution_scope");
    instrs.push(LlvmInstr::Call {
        result: Some(scope_handle.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_scope")
        ),
        args: call_args,
    });
    ssa.register_decl(format!(
        "declare {} @reml_adt_new(i32, {})",
        ssa.pointer_type(),
        ssa.pointer_type()
    ));
    let result = ssa.new_tmp("runtime_execution_scope_result");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@reml_adt_new".into(),
        args: vec![
            ("i32".into(), "0".into()),
            (ssa.pointer_type(), scope_handle),
        ],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_sub_scope(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let path_value = ensure_call_arg_pointer(emit_array_element_expr(&args[1], ssa), ssa);
    let mut instrs = Vec::new();
    instrs.extend(scope_value.instrs);
    instrs.extend(path_value.instrs);
    let call_args = vec![
        (ssa.pointer_type(), scope_value.operand),
        (ssa.pointer_type(), path_value.operand),
    ];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_sub_scope",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_sub_scope");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_sub_scope")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_registry(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let mut instrs = scope_value.instrs;
    let call_args = vec![(ssa.pointer_type(), scope_value.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_registry",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_registry");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_registry")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_resolved_limits(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let scope_value = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let mut instrs = scope_value.instrs;
    let call_args = vec![(ssa.pointer_type(), scope_value.operand)];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(
        ssa,
        "reml_std_system_inspect_execution_metrics_resolved_limits",
        &ret_ty,
        &call_args,
    );
    let result = ssa.new_tmp("inspect_resolved_limits");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident("reml_std_system_inspect_execution_metrics_resolved_limits")
        ),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}
