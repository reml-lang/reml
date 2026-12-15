//! Evaluates inputs to embedded LLVM IR, rewrites templates, and recovers return values.
use super::super::{
    emit_unit_value, emit_value_expr, find_last_assigned_ssa, native_operand_llvm_type,
    rename_llvm_ir_ssa, replace_llvm_ir_placeholders, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId, MirSourceSpan,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    expr_id: MirExprId,
    source_span: Option<&MirSourceSpan>,
    result_abi: &Option<reml_mir::NativeOperandType>,
    template: &str,
    inputs: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut instrs = Vec::new();
    let span = source_span
        .map(|span| format!("{}:{}", span.start, span.end))
        .unwrap_or_else(|| "unknown".to_string());
    instrs.push(LlvmInstr::Comment(format!(
        "reml.native llvm_ir expr#{expr_id} span={span}"
    )));
    let input_operands = evaluate_inputs(inputs, expr_map, &mut instrs, ssa);
    let rendered = render_template(expr_id, template, &input_operands);
    let ret_ty = result_abi
        .as_ref()
        .and_then(native_operand_llvm_type)
        .unwrap_or_else(|| ssa.pointer_type());
    append_template(expr_id, &rendered, &mut instrs);
    finish_result(
        expr_id,
        result_abi,
        ret_ty,
        rendered.result_operand,
        instrs,
        ssa,
    )
}

fn evaluate_inputs(
    inputs: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Vec<String> {
    let mut input_operands = Vec::new();
    for input_id in inputs {
        let value = emit_value_expr(*input_id, expr_map, ssa);
        instrs.extend(value.instrs);
        input_operands.push(value.operand);
    }
    input_operands
}

struct RenderedTemplate {
    rendered: String,
    result_operand: Option<String>,
    invalid_placeholders: Vec<usize>,
}
fn render_template(
    expr_id: MirExprId,
    template: &str,
    input_operands: &[String],
) -> RenderedTemplate {
    let prefix = format!("llvm_ir{expr_id}_");
    let renamed = rename_llvm_ir_ssa(template, &prefix);
    let (rendered, invalid_placeholders) = replace_llvm_ir_placeholders(&renamed, input_operands);
    let result_operand = find_last_assigned_ssa(&rendered);
    RenderedTemplate {
        rendered,
        result_operand,
        invalid_placeholders,
    }
}

fn append_template(expr_id: MirExprId, rendered: &RenderedTemplate, instrs: &mut Vec<LlvmInstr>) {
    for line in rendered.rendered.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            instrs.push(LlvmInstr::Raw(trimmed.to_string()));
        }
    }
    if !rendered.invalid_placeholders.is_empty() {
        instrs.push(LlvmInstr::Comment(format!(
            "llvm_ir expr#{expr_id} invalid placeholders: {:?}",
            rendered.invalid_placeholders
        )));
    }
}

fn finish_result(
    expr_id: MirExprId,
    result_abi: &Option<reml_mir::NativeOperandType>,
    ret_ty: String,
    result_operand: Option<String>,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if matches!(
        result_abi,
        Some(reml_mir::NativeOperandType::Unit)
    ) {
        let mut result = emit_unit_value(ssa);
        result.instrs = instrs;
        result
    } else if let Some(result_operand) = result_operand {
        EmittedValue {
            ty: ret_ty,
            operand: result_operand,
            instrs,
        }
    } else {
        instrs.push(LlvmInstr::Comment(format!(
            "llvm_ir expr#{expr_id} missing result"
        )));
        EmittedValue {
            ty: ret_ty,
            operand: "null".into(),
            instrs,
        }
    }
}
