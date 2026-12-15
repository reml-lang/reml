//! Fixed lexer ABIs for radix, count, indent, hash, and dedent scalars.
use super::super::{
    emit_parse_bool_arg, emit_parse_i64_arg, emit_value_expr, BuiltinCallKind, EmittedValue,
    LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_LEX_INDENT_EQ,
    INTRINSIC_PARSE_LEX_INDENT_GT, INTRINSIC_PARSE_LEX_INT, INTRINSIC_PARSE_LEX_STRING_MULTILINE,
    INTRINSIC_PARSE_LEX_STRING_RAW_HASH, INTRINSIC_PARSE_LEX_TAKE,
    INTRINSIC_PARSE_LEX_TAKE_CODEPOINTS,
};
use std::collections::HashMap;

pub(in crate::codegen) fn int(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_INT
    );
    ssa.register_decl(decl);
    let radix_value = emit_value_expr(args[0], expr_map, ssa);
    let (radix, mut instrs) = emit_parse_i64_arg(radix_value, ssa, "lex.int");
    let result = ssa.new_tmp("lex_int");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_INT.into(),
        args: vec![("i64".into(), radix)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn take(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_TAKE
    );
    ssa.register_decl(decl);
    let count_value = emit_value_expr(args[0], expr_map, ssa);
    let (count, mut instrs) = emit_parse_i64_arg(count_value, ssa, "lex.take");
    let result = ssa.new_tmp("lex_take");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_TAKE.into(),
        args: vec![("i64".into(), count)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn take_codepoints(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_TAKE_CODEPOINTS
    );
    ssa.register_decl(decl);
    let count_value = emit_value_expr(args[0], expr_map, ssa);
    let (count, mut instrs) = emit_parse_i64_arg(count_value, ssa, "lex.take_codepoints");
    let result = ssa.new_tmp("lex_take_codepoints");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_TAKE_CODEPOINTS.into(),
        args: vec![("i64".into(), count)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn indent_eq(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::LexIndentEq => INTRINSIC_PARSE_LEX_INDENT_EQ,
        BuiltinCallKind::LexIndentGt => INTRINSIC_PARSE_LEX_INDENT_GT,
        _ => INTRINSIC_PARSE_LEX_INDENT_EQ,
    };
    let decl = format!("declare {} {}(i64)", ssa.pointer_type(), callee);
    ssa.register_decl(decl);
    let count_value = emit_value_expr(args[0], expr_map, ssa);
    let (count, mut instrs) = emit_parse_i64_arg(count_value, ssa, "lex.indent");
    let result = ssa.new_tmp("lex_indent");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![("i64".into(), count)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn string_raw_hash(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_STRING_RAW_HASH
    );
    ssa.register_decl(decl);
    let level_value = emit_value_expr(args[0], expr_map, ssa);
    let (level, mut instrs) = emit_parse_i64_arg(level_value, ssa, "lex.string_raw_hash");
    let result = ssa.new_tmp("lex_string_raw_hash");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_STRING_RAW_HASH.into(),
        args: vec![("i64".into(), level)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn string_multiline(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i1)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_STRING_MULTILINE
    );
    ssa.register_decl(decl);
    let dedent_value = emit_value_expr(args[0], expr_map, ssa);
    let (dedent, mut instrs) = emit_parse_bool_arg(dedent_value, ssa, "lex.string_multiline");
    let result = ssa.new_tmp("lex_string_multiline");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_STRING_MULTILINE.into(),
        args: vec![("i1".into(), dedent)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
