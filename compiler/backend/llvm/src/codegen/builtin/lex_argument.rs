//! Prepares lexer predicate, string, and Unicode arguments for the fixed ABI.
use super::super::{
    emit_parse_string_ptr_arg, emit_value_expr, ensure_call_arg_pointer, BuiltinCallKind,
    EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_LEX_COMMENT_LINE,
    INTRINSIC_PARSE_LEX_NONE_OF, INTRINSIC_PARSE_LEX_ONE_OF, INTRINSIC_PARSE_LEX_SATISFY,
    INTRINSIC_PARSE_LEX_STRING, INTRINSIC_PARSE_LEX_TAKE_WHILE, INTRINSIC_PARSE_LEX_TAKE_WHILE1,
    INTRINSIC_PARSE_LEX_UNICODE_CATEGORY, INTRINSIC_PARSE_LEX_UNICODE_PROPERTY,
    INTRINSIC_PARSE_LEX_UNICODE_SCRIPT,
};
use std::collections::HashMap;

pub(in crate::codegen) fn satisfy(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let callee = predicate_intrinsic(kind);
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let pred_value = emit_value_expr(args[0], expr_map, ssa);
    let pred_ptr = ensure_call_arg_pointer(pred_value, ssa);
    let mut instrs = pred_ptr.instrs;
    let result = ssa.new_tmp("lex_pred");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![(ssa.pointer_type(), pred_ptr.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn string(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let callee = string_intrinsic(kind);
    let context = string_context(kind);
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let text_value = emit_value_expr(args[0], expr_map, ssa);
    let (text_ptr, mut instrs) = emit_parse_string_ptr_arg(text_value, ssa, context);
    let result = ssa.new_tmp("lex_string");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![(ssa.pointer_type(), text_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn predicate_intrinsic(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::LexSatisfy => INTRINSIC_PARSE_LEX_SATISFY,
        BuiltinCallKind::LexTakeWhile => INTRINSIC_PARSE_LEX_TAKE_WHILE,
        BuiltinCallKind::LexTakeWhile1 => INTRINSIC_PARSE_LEX_TAKE_WHILE1,
        _ => INTRINSIC_PARSE_LEX_SATISFY,
    }
}

fn string_intrinsic(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::LexString => INTRINSIC_PARSE_LEX_STRING,
        BuiltinCallKind::LexOneOf => INTRINSIC_PARSE_LEX_ONE_OF,
        BuiltinCallKind::LexNoneOf => INTRINSIC_PARSE_LEX_NONE_OF,
        BuiltinCallKind::LexCommentLine => INTRINSIC_PARSE_LEX_COMMENT_LINE,
        BuiltinCallKind::LexUnicodeCategory => INTRINSIC_PARSE_LEX_UNICODE_CATEGORY,
        BuiltinCallKind::LexUnicodeScript => INTRINSIC_PARSE_LEX_UNICODE_SCRIPT,
        BuiltinCallKind::LexUnicodeProperty => INTRINSIC_PARSE_LEX_UNICODE_PROPERTY,
        _ => INTRINSIC_PARSE_LEX_STRING,
    }
}

fn string_context(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::LexUnicodeCategory => "lex.unicode_category",
        BuiltinCallKind::LexUnicodeScript => "lex.unicode_script",
        BuiltinCallKind::LexUnicodeProperty => "lex.unicode_property",
        BuiltinCallKind::LexCommentLine => "lex.comment_line",
        _ => "lex.string",
    }
}
