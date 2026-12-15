//! Fixed ABI for lexer layout profiles and layout tokens.
use super::super::{
    emit_parse_string_ptr_arg, emit_value_expr, ensure_call_arg_pointer, EmittedValue, LlvmBuilder,
    LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_LAYOUT_TOKEN, INTRINSIC_PARSE_LEX_LAYOUT,
};
use std::collections::HashMap;

pub(in crate::codegen) fn layout(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_LAYOUT,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let profile_value = emit_value_expr(args[0], expr_map, ssa);
    let profile_ptr = ensure_call_arg_pointer(profile_value, ssa);
    let mut instrs = profile_ptr.instrs;
    let result = ssa.new_tmp("lex_layout");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_LAYOUT.into(),
        args: vec![(ssa.pointer_type(), profile_ptr.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn token(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LAYOUT_TOKEN,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let profile_value = emit_value_expr(args[0], expr_map, ssa);
    let text_value = emit_value_expr(args[1], expr_map, ssa);
    let profile_ptr = ensure_call_arg_pointer(profile_value, ssa);
    let (text_ptr, text_instrs) = emit_parse_string_ptr_arg(text_value, ssa, "layout_token");
    let mut instrs = profile_ptr.instrs;
    instrs.extend(text_instrs);
    let result = ssa.new_tmp("layout_token");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LAYOUT_TOKEN.into(),
        args: vec![
            (ssa.pointer_type(), profile_ptr.operand),
            (ssa.pointer_type(), text_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
