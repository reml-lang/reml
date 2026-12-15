//! Fixed ABI for block comment delimiters and the nesting flag.
use super::super::{
    emit_parse_bool_arg, emit_parse_string_ptr_arg, emit_value_expr, EmittedValue, LlvmBuilder,
    LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_LEX_COMMENT_BLOCK,
};
use std::collections::HashMap;

pub(in crate::codegen) fn comment_block(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, i1)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_COMMENT_BLOCK,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let start_value = emit_value_expr(args[0], expr_map, ssa);
    let end_value = emit_value_expr(args[1], expr_map, ssa);
    let nested_value = emit_value_expr(args[2], expr_map, ssa);
    let (start_ptr, mut instrs) = emit_parse_string_ptr_arg(start_value, ssa, "lex.comment_block");
    let (end_ptr, end_instrs) = emit_parse_string_ptr_arg(end_value, ssa, "lex.comment_block");
    instrs.extend(end_instrs);
    let (nested, nested_instrs) = emit_parse_bool_arg(nested_value, ssa, "lex.comment_block");
    instrs.extend(nested_instrs);
    let result = ssa.new_tmp("lex_comment_block");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_COMMENT_BLOCK.into(),
        args: vec![
            (ssa.pointer_type(), start_ptr),
            (ssa.pointer_type(), end_ptr),
            ("i1".into(), nested),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
