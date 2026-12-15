//! Lowers format templates and arguments to the standard text ABI.
use super::super::{
    emit_call_args_ptr, emit_string_literal_value, emit_value_expr, ensure_string_value,
    ensure_typed_call_arg_pointer,
    register_std_text_format_decl, sanitize_llvm_ident, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    template: &str,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let template_value = ensure_string_value(
        emit_string_literal_value(template, ssa),
        ssa,
        "std.text.format template",
    );
    let instrs = template_value.instrs;
    let values = evaluate_arguments(args, expr_map, ssa);
    emit_call(template_value.operand, instrs, values, ssa)
}

fn evaluate_arguments(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<EmittedValue> {
    let mut values = Vec::with_capacity(args.len());
    for arg in args {
        let value = emit_value_expr(*arg, expr_map, ssa);
        let source_type = expr_map.get(arg).map(|expr| expr.ty.as_str());
        values.push(ensure_typed_call_arg_pointer(value, source_type, ssa));
    }
    values
}

fn emit_call(
    template_operand: String,
    mut instrs: Vec<LlvmInstr>,
    values: Vec<EmittedValue>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let argc = values.len();
    let (argv, argv_instrs) = emit_call_args_ptr(values, ssa);
    instrs.extend(argv_instrs);
    register_std_text_format_decl(ssa);
    let result = ssa.new_tmp("std_text_format");
    let string_ty = ssa.string_type();
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: string_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident("reml_std_text_format")),
        args: vec![
            (string_ty.clone(), template_operand),
            ("i64".into(), argc.to_string()),
            (ssa.pointer_type(), argv),
        ],
    });
    EmittedValue {
        ty: string_ty,
        operand: result,
        instrs,
    }
}
