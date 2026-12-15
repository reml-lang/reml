//! Builds text and pretty-printing values and their ABI and ownership. The parent owns shared cleanup.
use super::super::{
    emit_array_element_expr, emit_value_expr, ensure_call_arg_pointer, ensure_i64_value,
    register_direct_call_decl, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn text_pretty_cst_printer(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let ret_ty = ssa.pointer_type();
    ssa.register_decl(format!("declare {ret_ty} @Pretty_u002Ecst_printer()"));
    let result = ssa.new_tmp("pretty_cst_printer");
    Some(EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: "@Pretty_u002Ecst_printer".into(),
            args: Vec::new(),
        }],
    })
}

pub(in crate::codegen) fn text_pretty_cst_doc(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let printer = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let node = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = printer.instrs;
    instrs.extend(node.instrs);
    let call_args = vec![
        (ssa.pointer_type(), printer.operand),
        (ssa.pointer_type(), node.operand),
    ];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(ssa, "Pretty_u002Ecst_doc", &ret_ty, &call_args);
    let result = ssa.new_tmp("pretty_cst_doc");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@Pretty_u002Ecst_doc".into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn text_pretty_render(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let doc = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let width = ensure_i64_value(
        emit_value_expr(args[1], expr_map, ssa),
        ssa,
        "pretty render width",
    );
    let mut instrs = doc.instrs;
    instrs.extend(width.instrs);
    let call_args = vec![
        (ssa.pointer_type(), doc.operand),
        ("i64".into(), width.operand),
    ];
    let ret_ty = ssa.string_type();
    register_direct_call_decl(ssa, "Pretty_u002Erender", &ret_ty, &call_args);
    let result = ssa.new_tmp("pretty_render");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@Pretty_u002Erender".into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn inline_cst_printer(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let ret_ty = ssa.pointer_type();
    ssa.register_decl(format!("declare {ret_ty} @Pretty_u002Ecst_printer()"));
    let result = ssa.new_tmp("pretty_cst_printer");
    Some(EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: "@Pretty_u002Ecst_printer".into(),
            args: Vec::new(),
        }],
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_cst_doc(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let printer = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let node = ensure_call_arg_pointer(emit_array_element_expr(&args[1], ssa), ssa);
    let mut instrs = printer.instrs;
    instrs.extend(node.instrs);
    let call_args = vec![
        (ssa.pointer_type(), printer.operand),
        (ssa.pointer_type(), node.operand),
    ];
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(ssa, "Pretty_u002Ecst_doc", &ret_ty, &call_args);
    let result = ssa.new_tmp("pretty_cst_doc");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@Pretty_u002Ecst_doc".into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_render(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let doc = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let width = ensure_i64_value(
        emit_array_element_expr(&args[1], ssa),
        ssa,
        "pretty render width",
    );
    let mut instrs = doc.instrs;
    instrs.extend(width.instrs);
    let call_args = vec![
        (ssa.pointer_type(), doc.operand),
        ("i64".into(), width.operand),
    ];
    let ret_ty = ssa.string_type();
    register_direct_call_decl(ssa, "Pretty_u002Erender", &ret_ty, &call_args);
    let result = ssa.new_tmp("pretty_render");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: "@Pretty_u002Erender".into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}
