//! Handles value expression exit markers, ownership during propagation, wrappers, and branches.
use super::super::{
    effective_predecessor_label, emit_bool_expr, emit_managed_value_retain, emit_unit_value,
    emit_value_expr, expr_binding_requires_managed_retain, owned_control_flow_result, EmittedValue,
    LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn returning(
    expr_id: MirExprId,
    value: &Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut inner = if let Some(value_id) = value {
        emit_value_expr(*value_id, expr_map, ssa)
    } else {
        emit_unit_value(ssa)
    };
    inner
        .instrs
        .push(LlvmInstr::Comment(format!("return expr#{expr_id}")));
    inner
}

pub(in crate::codegen) fn propagate(
    expr_id: MirExprId,
    expr: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut inner = emit_value_expr(*expr, expr_map, ssa);
    // Extracting a payload consumes one Result or Option owner.
    // Retain an owner for propagation because the existing binding stays in scope.
    if expr_binding_requires_managed_retain(*expr, expr_map, ssa) {
        let source_ty = expr_map.get(expr).map(|value| value.ty.as_str());
        inner.instrs.extend(emit_managed_value_retain(
            &inner.operand,
            &inner.ty,
            source_ty,
            ssa,
        ));
    }
    inner
        .instrs
        .push(LlvmInstr::Comment(format!("propagate expr#{expr_id}")));
    inner
}

pub(in crate::codegen) fn panic(
    expr_id: MirExprId,
    argument: &Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut inner = if let Some(arg_id) = argument {
        emit_value_expr(*arg_id, expr_map, ssa)
    } else {
        emit_unit_value(ssa)
    };
    inner
        .instrs
        .push(LlvmInstr::Comment(format!("panic expr#{expr_id}")));
    inner
}

pub(in crate::codegen) fn effect_block(
    expr_id: MirExprId,
    body: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut value = emit_value_expr(*body, expr_map, ssa);
    value
        .instrs
        .push(LlvmInstr::Comment(format!("effect_block expr#{expr_id}")));
    value
}

pub(in crate::codegen) fn unsafe_block(
    expr_id: MirExprId,
    body: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut value = emit_value_expr(*body, expr_map, ssa);
    value
        .instrs
        .push(LlvmInstr::Comment(format!("unsafe_block expr#{expr_id}")));
    value
}

pub(in crate::codegen) fn if_else(
    condition: &MirExprId,
    then_branch: &MirExprId,
    else_branch: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (cond, mut instrs) = emit_bool_expr(*condition, expr_map, ssa);
    let then_label = ssa.new_tmp("if_then");
    let else_label = ssa.new_tmp("if_else");
    let end_label = ssa.new_tmp("if_end");
    let then_value = owned_control_flow_result(*then_branch, expr_map, ssa);
    let else_value = owned_control_flow_result(*else_branch, expr_map, ssa);
    let then_predecessor = effective_predecessor_label(&then_label[1..], &then_value.instrs);
    let else_predecessor = effective_predecessor_label(&else_label[1..], &else_value.instrs);
    instrs.push(LlvmInstr::Raw(format!(
        "br i1 {cond}, label {then_label}, label {else_label}"
    )));
    instrs.push(LlvmInstr::Raw(format!("{}:", &then_label[1..])));
    instrs.extend(then_value.instrs);
    instrs.push(LlvmInstr::Raw(format!("br label {end_label}")));
    instrs.push(LlvmInstr::Raw(format!("{}:", &else_label[1..])));
    instrs.extend(else_value.instrs);
    instrs.push(LlvmInstr::Raw(format!("br label {end_label}")));
    instrs.push(LlvmInstr::Raw(format!("{}:", &end_label[1..])));
    if then_value.ty == else_value.ty {
        let ret_ty = then_value.ty;
        let result = ssa.new_tmp("ifelse");
        instrs.push(LlvmInstr::Phi {
            result: result.clone(),
            ty: ret_ty.clone(),
            incomings: vec![
                (then_value.operand, then_predecessor),
                (else_value.operand, else_predecessor),
            ],
        });
        EmittedValue {
            ty: ret_ty,
            operand: result,
            instrs,
        }
    } else {
        instrs.push(LlvmInstr::Comment(
            "ifelse type mismatch -> fallback null".into(),
        ));
        EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs,
        }
    }
}
