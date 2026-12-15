//! Handles lexer configuration profiles and parser and string ABIs.
use super::super::{
    emit_parse_parser_arg, emit_parse_string_ptr_arg, emit_value_expr, ensure_call_arg_pointer,
    EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_LEX_CONFIG_LEXEME,
    INTRINSIC_PARSE_LEX_CONFIG_SYMBOL, INTRINSIC_PARSE_LEX_CONFIG_TRIVIA,
};
use std::collections::HashMap;

pub(in crate::codegen) fn config_trivia(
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
        INTRINSIC_PARSE_LEX_CONFIG_TRIVIA,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let profile_value = emit_value_expr(args[0], expr_map, ssa);
    let profile_ptr = ensure_call_arg_pointer(profile_value, ssa);
    let mut instrs = profile_ptr.instrs;
    let result = ssa.new_tmp("lex_config_trivia");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_CONFIG_TRIVIA.into(),
        args: vec![(ssa.pointer_type(), profile_ptr.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn config_lexeme(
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
        INTRINSIC_PARSE_LEX_CONFIG_LEXEME,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let profile_value = emit_value_expr(args[0], expr_map, ssa);
    let parser_value = emit_value_expr(args[1], expr_map, ssa);
    let profile_ptr = ensure_call_arg_pointer(profile_value, ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "lex.config_lexeme");
    instrs.extend(profile_ptr.instrs);
    let result = ssa.new_tmp("lex_config_lexeme");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_CONFIG_LEXEME.into(),
        args: vec![
            (ssa.pointer_type(), profile_ptr.operand),
            (ssa.pointer_type(), parser_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn config_symbol(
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
        INTRINSIC_PARSE_LEX_CONFIG_SYMBOL,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let profile_value = emit_value_expr(args[0], expr_map, ssa);
    let text_value = emit_value_expr(args[1], expr_map, ssa);
    let profile_ptr = ensure_call_arg_pointer(profile_value, ssa);
    let (text_ptr, mut instrs) = emit_parse_string_ptr_arg(text_value, ssa, "lex.config_symbol");
    instrs.extend(profile_ptr.instrs);
    let result = ssa.new_tmp("lex_config_symbol");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_CONFIG_SYMBOL.into(),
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
