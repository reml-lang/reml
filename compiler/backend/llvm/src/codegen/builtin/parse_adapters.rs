//! Fixed ABI and cleanup for parser whitespace adapters, lookahead, and chaining.
use super::super::{
    emit_inline_parse_binary_parser_call, emit_inline_parse_unary_parser_call,
    emit_parse_binary_parser_call, emit_parse_unary_parser_call, EmittedValue, LlvmBuilder,
    MirExpr, MirExprId, INTRINSIC_PARSE_CHAINL1, INTRINSIC_PARSE_CHAINR1, INTRINSIC_PARSE_LEXEME,
    INTRINSIC_PARSE_LEXEME_WITH, INTRINSIC_PARSE_LEX_TOKEN, INTRINSIC_PARSE_LEX_TRIM_WITH,
    INTRINSIC_PARSE_LOOKAHEAD, INTRINSIC_PARSE_NOT_FOLLOWED_BY, INTRINSIC_PARSE_PADDED,
};
use std::collections::HashMap;

pub(in crate::codegen) fn lexeme(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_LEXEME, "parse.lexeme")
}

pub(in crate::codegen) fn lexeme_with(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_LEXEME_WITH,
        "parse.lexeme_with",
    )
}

pub(in crate::codegen) fn padded(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_PADDED, "parse.padded")
}

pub(in crate::codegen) fn trim_with(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_LEX_TRIM_WITH,
        "parse.lex.trim_with",
    )
}

pub(in crate::codegen) fn lookahead(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_LOOKAHEAD,
        "parse.lookahead",
    )
}

pub(in crate::codegen) fn not_followed_by(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_NOT_FOLLOWED_BY,
        "parse.not_followed_by",
    )
}

pub(in crate::codegen) fn chainl1(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_CHAINL1,
        "parse.chainl1",
    )
}

pub(in crate::codegen) fn chainr1(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_CHAINR1,
        "parse.chainr1",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_lexeme(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_LEXEME, "parse.lexeme")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_lexeme_with(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(
        args,
        ssa,
        INTRINSIC_PARSE_LEXEME_WITH,
        "parse.lexeme_with",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_padded(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_PADDED, "parse.padded")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_trim_with(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(
        args,
        ssa,
        INTRINSIC_PARSE_LEX_TRIM_WITH,
        "parse.lex.trim_with",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_token(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_LEX_TOKEN, "parse.lex.token")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_lookahead(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_LOOKAHEAD, "parse.lookahead")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_not_followed_by(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(
        args,
        ssa,
        INTRINSIC_PARSE_NOT_FOLLOWED_BY,
        "parse.not_followed_by",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_chainl1(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_CHAINL1, "parse.chainl1")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_chainr1(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_CHAINR1, "parse.chainr1")
}
