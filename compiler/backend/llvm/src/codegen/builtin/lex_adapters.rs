//! Connects lexer skip, till, trim, and token operations to parsers and handles cleanup.
use super::super::{
    emit_parse_binary_parser_call, emit_parse_unary_parser_call, EmittedValue, LlvmBuilder,
    MirExpr, MirExprId, INTRINSIC_PARSE_LEX_SKIP_MANY, INTRINSIC_PARSE_LEX_TILL,
    INTRINSIC_PARSE_LEX_TOKEN, INTRINSIC_PARSE_LEX_TRIM,
};
use std::collections::HashMap;

pub(in crate::codegen) fn skip_many(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_LEX_SKIP_MANY,
        "lex.skip_many",
    )
}

pub(in crate::codegen) fn till(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_LEX_TILL, "lex.till")
}

pub(in crate::codegen) fn trim(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_LEX_TRIM, "lex.trim")
}

pub(in crate::codegen) fn token(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_LEX_TOKEN, "lex.token")
}
