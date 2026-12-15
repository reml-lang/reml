//! Fixed ABI for parse recovery, panic, and synchronization, with shared parser cleanup.
use super::super::{
    emit_inline_parse_binary_parser_call, emit_inline_parse_binary_parser_string_call,
    emit_inline_parse_binary_parser_string_value_call, emit_inline_parse_ternary_parser_call,
    emit_inline_parse_unary_parser_call, emit_parse_binary_parser_string_value_call,
    emit_parse_binary_parser_value_call, emit_parse_ternary_parser_call,
    emit_parse_ternary_parser_value_call, emit_parse_unary_parser_call, EmittedValue, LlvmBuilder,
    MirExpr, MirExprId, INTRINSIC_PARSE_PANIC_BLOCK, INTRINSIC_PARSE_PANIC_UNTIL,
    INTRINSIC_PARSE_RECOVER, INTRINSIC_PARSE_RECOVER_MISSING, INTRINSIC_PARSE_RECOVER_UNTIL,
    INTRINSIC_PARSE_RECOVER_WITH_CONTEXT, INTRINSIC_PARSE_RECOVER_WITH_DEFAULT,
    INTRINSIC_PARSE_RECOVER_WITH_INSERT, INTRINSIC_PARSE_SYNC_TO,
};
use std::collections::HashMap;

pub(in crate::codegen) fn recover(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_parse_ternary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER,
        "parse.recover",
    )
}

pub(in crate::codegen) fn recover_with_default(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_parse_ternary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_DEFAULT,
        "parse.recover_with_default",
    )
}

pub(in crate::codegen) fn recover_until(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_parse_ternary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER_UNTIL,
        "parse.recover_until",
    )
}

pub(in crate::codegen) fn recover_with_insert(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_string_value_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_INSERT,
        "parse.recover_with_insert",
    )
}

pub(in crate::codegen) fn recover_with_context(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_string_value_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_CONTEXT,
        "parse.recover_with_context",
    )
}

pub(in crate::codegen) fn recover_missing(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 4 {
        return None;
    }
    emit_parse_binary_parser_string_value_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_RECOVER_MISSING,
        "parse.recover_missing",
    )
}

pub(in crate::codegen) fn panic_until(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_parse_binary_parser_value_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_PANIC_UNTIL,
        "parse.panic_until",
    )
}

pub(in crate::codegen) fn panic_block(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 4 {
        return None;
    }
    emit_parse_ternary_parser_value_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_PANIC_BLOCK,
        "parse.panic_block",
    )
}

pub(in crate::codegen) fn sync_to(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_SYNC_TO,
        "parse.sync_to",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_inline_parse_ternary_parser_call(args, ssa, INTRINSIC_PARSE_RECOVER, "parse.recover")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover_with_default(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_inline_parse_ternary_parser_call(
        args,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_DEFAULT,
        "parse.recover_with_default",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover_until(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    emit_inline_parse_ternary_parser_call(
        args,
        ssa,
        INTRINSIC_PARSE_RECOVER_UNTIL,
        "parse.recover_until",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover_with_insert(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_string_value_call(
        args,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_INSERT,
        "parse.recover_with_insert",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover_with_context(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_string_value_call(
        args,
        ssa,
        INTRINSIC_PARSE_RECOVER_WITH_CONTEXT,
        "parse.recover_with_context",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_recover_missing(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let trimmed = match args.len() {
        3 => args,
        4 => &args[..3],
        _ => return None,
    };
    emit_inline_parse_binary_parser_string_call(
        trimmed,
        ssa,
        INTRINSIC_PARSE_RECOVER_MISSING,
        "parse.recover_missing",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_panic_until(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let trimmed = match args.len() {
        2 => args,
        3 => &args[..2],
        _ => return None,
    };
    emit_inline_parse_binary_parser_call(
        trimmed,
        ssa,
        INTRINSIC_PARSE_PANIC_UNTIL,
        "parse.panic_until",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_panic_block(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let trimmed = match args.len() {
        3 => args,
        4 => &args[..3],
        _ => return None,
    };
    emit_inline_parse_ternary_parser_call(
        trimmed,
        ssa,
        INTRINSIC_PARSE_PANIC_BLOCK,
        "parse.panic_block",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_sync_to(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_SYNC_TO, "parse.sync_to")
}
