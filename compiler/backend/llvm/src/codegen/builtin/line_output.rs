//! Handles the string ABI for standard output and standard error and cleans up borrowed temporaries.
use super::super::{
    emit_value_expr, line_output_intrinsic, register_line_output_decl,
    release_borrowed_call_temporary, spill_println_string_arg, BuiltinCallKind, EmittedValue,
    LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let intrinsic = line_output_intrinsic(kind);
    register_line_output_decl(ssa, intrinsic);
    let arg_id = args.first()?;
    let arg_value = emit_value_expr(*arg_id, expr_map, ssa);
    let mut instrs = arg_value.instrs;
    let result = ssa.new_tmp("println");
    let string_ty = ssa.string_type();
    let (spilled_arg, spill_instrs) =
        spill_println_string_arg(arg_value.operand.clone(), ssa, "println_arg_addr");
    instrs.extend(spill_instrs);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: intrinsic.into(),
        args: vec![(string_ty, spilled_arg)],
    });
    instrs.extend(release_borrowed_call_temporary(
        *arg_id,
        &arg_value.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
