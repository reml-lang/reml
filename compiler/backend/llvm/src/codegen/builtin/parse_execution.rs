//! Fixed ABI for ParseResult diagnostic messages and the run configuration builder.
use super::super::{
    emit_value_expr, parse_result_llvm_type, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr,
    MirExprId, INTRINSIC_PARSE_DIAGNOSTICS_FIRST_MESSAGE, INTRINSIC_PARSE_RUN_CONFIG_BUILDER,
};
use std::collections::HashMap;

pub(in crate::codegen) fn diagnostics_first_message(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let parse_result_value = emit_value_expr(args[0], expr_map, ssa);
    let (callee, argument_type) = if parse_result_value.ty == ssa.pointer_type() {
        (
            "@reml_private_parse_record_first_message_v1",
            ssa.pointer_type(),
        )
    } else {
        (
            INTRINSIC_PARSE_DIAGNOSTICS_FIRST_MESSAGE,
            parse_result_llvm_type(ssa),
        )
    };
    ssa.register_decl(format!(
        "declare {} {callee}({argument_type})",
        ssa.string_type()
    ));
    let mut instrs = parse_result_value.instrs;
    let result = ssa.new_tmp("parse_diag_first_message");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.string_type(),
        callee: callee.into(),
        args: vec![(argument_type, parse_result_value.operand)],
    });
    Some(EmittedValue {
        ty: ssa.string_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn run_config_builder(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_RUN_CONFIG_BUILDER
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_run_config_builder");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_RUN_CONFIG_BUILDER.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
