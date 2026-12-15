//! Evaluates inline assembly, lays out ABI outputs, emits the call, and writes results back.
use super::super::{
    build_inline_asm_constraint_list, emit_unit_value, emit_value_expr, map_type_token_to_llvm,
    native_operand_alignment, native_operand_llvm_type, parse_inline_asm_options,
    rebind_target_operand, EmittedValue, InlineAsmOutputTarget, LlvmBuilder, LlvmInstr, MirExpr,
    MirExprId, MirInlineAsmInput, MirInlineAsmOutput, MirSourceSpan,
};
use std::collections::HashMap;

// Pass only borrowed metadata for this assembly instruction, without holding the builder, full MIR, or shared state.
pub(in crate::codegen) struct Source<'a> {
    pub(in crate::codegen) expr_id: MirExprId,
    pub(in crate::codegen) source_span: Option<&'a MirSourceSpan>,
    pub(in crate::codegen) ty: &'a str,
    pub(in crate::codegen) template: &'a str,
    pub(in crate::codegen) outputs: &'a [MirInlineAsmOutput],
    pub(in crate::codegen) inputs: &'a [MirInlineAsmInput],
    pub(in crate::codegen) clobbers: &'a [String],
    pub(in crate::codegen) options: &'a [String],
}
pub(in crate::codegen) fn emit(
    source: Source<'_>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let Source {
        expr_id,
        source_span,
        ty,
        template,
        outputs,
        inputs,
        clobbers,
        options,
    } = source;
    let mut instrs = Vec::new();
    let span = source_span
        .map(|span| format!("{}:{}", span.start, span.end))
        .unwrap_or_else(|| "unknown".to_string());
    instrs.push(LlvmInstr::Comment(format!(
        "reml.native inline_asm expr#{expr_id} span={span}"
    )));
    let input_values = evaluate_inputs(inputs, expr_map, &mut instrs, ssa);
    let output_targets = evaluate_outputs(outputs, expr_map, &mut instrs, ssa);
    let constraint_list = build_inline_asm_constraint_list(outputs, inputs, clobbers);
    let constraints = constraint_list.join(",");
    let (sideeffect, alignstack) = parse_inline_asm_options(options);
    let ret_ty = return_type(&output_targets, ssa);
    let (call_result, call) = build_call(
        template,
        constraints,
        (sideeffect, alignstack),
        &input_values,
        &ret_ty,
        !output_targets.is_empty(),
        ssa,
    );
    instrs.push(call);
    let mut result = emit_unit_value(ssa);
    result.instrs = instrs;
    if output_targets.is_empty() {
        result.instrs.push(LlvmInstr::Comment(format!(
            "inline_asm expr#{expr_id} -> unit"
        )));
        return result;
    }
    let aggregate = call_result.unwrap_or_else(|| ssa.new_tmp("asm_missing"));
    if output_targets.len() == 1 {
        return write_single_output(
            expr_id,
            ty,
            aggregate,
            &output_targets,
            result,
            expr_map,
            ssa,
        );
    }
    write_multiple_outputs(
        expr_id,
        aggregate,
        ret_ty,
        output_targets,
        result,
        expr_map,
        ssa,
    )
}

fn evaluate_inputs(
    inputs: &[MirInlineAsmInput],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Vec<EmittedValue> {
    let mut input_values = Vec::new();
    for input in inputs {
        let mut value = emit_value_expr(input.expr, expr_map, ssa);
        instrs.extend(std::mem::take(&mut value.instrs));
        if let Some(operand_type) = input.operand_type.as_ref() {
            if let Some(abi_type) = native_operand_llvm_type(operand_type) {
                value.ty = abi_type;
            }
        }
        input_values.push(value);
    }
    input_values
}

fn evaluate_outputs(
    outputs: &[MirInlineAsmOutput],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Vec<InlineAsmOutputTarget> {
    let mut output_targets: Vec<InlineAsmOutputTarget> = Vec::new();
    for output in outputs {
        let target_value = emit_value_expr(output.target, expr_map, ssa);
        instrs.extend(target_value.instrs);
        let output_ty = output
            .operand_type
            .as_ref()
            .and_then(native_operand_llvm_type)
            .unwrap_or_else(|| ssa.pointer_type());
        let output_alignment = output
            .operand_type
            .as_ref()
            .and_then(|operand| native_operand_alignment(operand, ssa.type_mapping.data_layout()))
            .unwrap_or_else(|| {
                ssa.record_recovery_error(
                    "native.inline_asm.alignment_unresolved",
                    "target ABI alignment",
                    "unresolved",
                    "inline asm output alignment could not be resolved",
                );
                1
            });
        output_targets.push((
            output.target,
            Some((target_value.operand, target_value.ty)),
            output_ty,
            output_alignment,
        ));
    }
    output_targets
}

fn return_type(output_targets: &[InlineAsmOutputTarget], ssa: &LlvmBuilder) -> String {
    if output_targets.is_empty() {
        "void".into()
    } else if output_targets.len() == 1 {
        output_targets
            .first()
            .map(|(_, _, ty, _)| ty.clone())
            .unwrap_or_else(|| ssa.pointer_type())
    } else {
        let joined = output_targets
            .iter()
            .map(|(_, _, ty, _)| ty.clone())
            .collect::<Vec<_>>()
            .join(", ");
        format!("{{{joined}}}")
    }
}

fn build_call(
    template: &str,
    constraints: String,
    options: (bool, bool),
    input_values: &[EmittedValue],
    ret_ty: &str,
    has_outputs: bool,
    ssa: &mut LlvmBuilder,
) -> (Option<String>, LlvmInstr) {
    let call_result = if !has_outputs {
        None
    } else {
        Some(ssa.new_tmp("asm"))
    };
    let call = LlvmInstr::InlineAsm {
        result: call_result.clone(),
        ret_ty: ret_ty.to_owned(),
        template: template.to_owned(),
        constraints,
        args: input_values
            .iter()
            .map(|value| (value.ty.clone(), value.operand.clone()))
            .collect(),
        sideeffect: options.0,
        alignstack: options.1,
    };
    (call_result, call)
}

fn write_single_output(
    expr_id: MirExprId,
    ty: &str,
    aggregate: String,
    output_targets: &[InlineAsmOutputTarget],
    mut result: EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (target_id, target_operand, output_ty, output_alignment) = output_targets
        .first()
        .cloned()
        .unwrap_or((expr_id, None, ssa.pointer_type(), 1));
    result.instrs.extend(rebind_target_operand(
        target_id,
        target_operand,
        aggregate.clone(),
        output_ty.clone(),
        Some(output_alignment),
        expr_map,
        ssa,
    ));
    if let Some(expr_ty) = map_type_token_to_llvm(ty, ssa) {
        if expr_ty == output_ty {
            return EmittedValue {
                ty: expr_ty,
                operand: aggregate,
                instrs: result.instrs,
            };
        }
    }
    result.instrs.push(LlvmInstr::Comment(format!(
        "inline_asm expr#{expr_id} -> output stored"
    )));
    result
}

fn write_multiple_outputs(
    expr_id: MirExprId,
    aggregate: String,
    ret_ty: String,
    output_targets: Vec<InlineAsmOutputTarget>,
    mut result: EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    for (index, (target_id, target_operand, output_ty, output_alignment)) in
        output_targets.into_iter().enumerate()
    {
        let extracted = ssa.new_tmp("asm_out");
        result.instrs.push(LlvmInstr::ExtractValue {
            result: extracted.clone(),
            aggregate_ty: ret_ty.clone(),
            aggregate: aggregate.clone(),
            index,
        });
        result.instrs.extend(rebind_target_operand(
            target_id,
            target_operand,
            extracted,
            output_ty,
            Some(output_alignment),
            expr_map,
            ssa,
        ));
    }
    result.instrs.push(LlvmInstr::Comment(format!(
        "inline_asm expr#{expr_id} -> outputs stored"
    )));
    result
}
