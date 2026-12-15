//! Argument order and fixed ABI for parse positions, spans, symbols, and keywords.
use super::super::{
    emit_array_element_expr, emit_inline_parse_parser_value, emit_inline_parse_unary_parser_call,
    emit_parse_parser_arg, emit_parse_string_ptr_arg, emit_parse_unary_parser_call,
    emit_value_expr, ensure_i64_value, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr,
    MirExpr, MirExprId, INTRINSIC_PARSE_KEYWORD, INTRINSIC_PARSE_KEYWORD_WITH,
    INTRINSIC_PARSE_POSITION, INTRINSIC_PARSE_SPANNED, INTRINSIC_PARSE_SPAN_NEW,
    INTRINSIC_PARSE_SYMBOL, INTRINSIC_PARSE_SYMBOL_WITH,
};
use std::collections::HashMap;

pub(in crate::codegen) fn position(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_POSITION
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_position");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_POSITION.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn spanned(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_SPANNED,
        "parse.spanned",
    )
}

struct SpanArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
}

pub(in crate::codegen) fn span(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 6 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64, i64, i64, i64, i64, i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_SPAN_NEW
    );
    ssa.register_decl(decl);
    let mut prepared = evaluate_span_arguments(args, expr_map, ssa);
    let result = ssa.new_tmp("parse_span");
    prepared.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_SPAN_NEW.into(),
        args: prepared.call_args,
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs: prepared.instrs,
    })
}

pub(in crate::codegen) fn symbol(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseSymbol => INTRINSIC_PARSE_SYMBOL,
        BuiltinCallKind::ParseKeyword => INTRINSIC_PARSE_KEYWORD,
        _ => INTRINSIC_PARSE_SYMBOL,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let space_value = emit_value_expr(args[0], expr_map, ssa);
    let text_value = emit_value_expr(args[1], expr_map, ssa);
    let (space_ptr, mut instrs) = emit_parse_parser_arg(space_value, ssa, "parse.symbol");
    let (text_ptr, text_instrs) = emit_parse_string_ptr_arg(text_value, ssa, "parse.symbol");
    instrs.extend(text_instrs);
    let result = ssa.new_tmp("parse_symbol");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), space_ptr),
            (ssa.pointer_type(), text_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn symbol_with(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseSymbolWith => INTRINSIC_PARSE_SYMBOL_WITH,
        BuiltinCallKind::ParseKeywordWith => INTRINSIC_PARSE_KEYWORD_WITH,
        _ => INTRINSIC_PARSE_SYMBOL_WITH,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let text_value = emit_value_expr(args[0], expr_map, ssa);
    let space_value = emit_value_expr(args[1], expr_map, ssa);
    let (text_ptr, mut instrs) = emit_parse_string_ptr_arg(text_value, ssa, "parse.symbol_with");
    let (space_ptr, space_instrs) = emit_parse_parser_arg(space_value, ssa, "parse.symbol_with");
    instrs.extend(space_instrs);
    let result = ssa.new_tmp("parse_symbol_with");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), text_ptr),
            (ssa.pointer_type(), space_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn evaluate_span_arguments(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> SpanArguments {
    let contexts = [
        "parse.span start_byte",
        "parse.span start_line",
        "parse.span start_column",
        "parse.span end_byte",
        "parse.span end_line",
        "parse.span end_column",
    ];
    // Preserve the evaluation and conversion order of the six subexpressions before combining their instructions.
    let values: [EmittedValue; 6] = std::array::from_fn(|index| {
        ensure_i64_value(
            emit_value_expr(args[index], expr_map, ssa),
            ssa,
            contexts[index],
        )
    });
    let [first, remaining @ ..] = values;
    let mut instrs = first.instrs;
    let mut call_args = Vec::with_capacity(6);
    call_args.push(("i64".into(), first.operand));
    for value in remaining {
        instrs.extend(value.instrs);
        call_args.push(("i64".into(), value.operand));
    }
    SpanArguments { instrs, call_args }
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_position(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_POSITION
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_position");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_POSITION.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_spanned(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_SPANNED, "parse.spanned")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_span(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 6 {
        return None;
    }
    let decl = format!(
        "declare {} {}(i64, i64, i64, i64, i64, i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_SPAN_NEW
    );
    ssa.register_decl(decl);
    let start_byte = ensure_i64_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "parse.span start_byte",
    );
    let start_line = ensure_i64_value(
        emit_array_element_expr(&args[1], ssa),
        ssa,
        "parse.span start_line",
    );
    let start_column = ensure_i64_value(
        emit_array_element_expr(&args[2], ssa),
        ssa,
        "parse.span start_column",
    );
    let end_byte = ensure_i64_value(
        emit_array_element_expr(&args[3], ssa),
        ssa,
        "parse.span end_byte",
    );
    let end_line = ensure_i64_value(
        emit_array_element_expr(&args[4], ssa),
        ssa,
        "parse.span end_line",
    );
    let end_column = ensure_i64_value(
        emit_array_element_expr(&args[5], ssa),
        ssa,
        "parse.span end_column",
    );
    let mut instrs = start_byte.instrs;
    instrs.extend(start_line.instrs);
    instrs.extend(start_column.instrs);
    instrs.extend(end_byte.instrs);
    instrs.extend(end_line.instrs);
    instrs.extend(end_column.instrs);
    let result = ssa.new_tmp("parse_span");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_SPAN_NEW.into(),
        args: vec![
            ("i64".into(), start_byte.operand),
            ("i64".into(), start_line.operand),
            ("i64".into(), start_column.operand),
            ("i64".into(), end_byte.operand),
            ("i64".into(), end_line.operand),
            ("i64".into(), end_column.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_symbol(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseSymbol => INTRINSIC_PARSE_SYMBOL,
        BuiltinCallKind::ParseKeyword => INTRINSIC_PARSE_KEYWORD,
        _ => INTRINSIC_PARSE_SYMBOL,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let space_value = emit_inline_parse_parser_value(&args[0], ssa);
    let text_value = emit_array_element_expr(&args[1], ssa);
    let (space_ptr, mut instrs) = emit_parse_parser_arg(space_value, ssa, "parse.symbol");
    let (text_ptr, text_instrs) = emit_parse_string_ptr_arg(text_value, ssa, "parse.symbol");
    instrs.extend(text_instrs);
    let result = ssa.new_tmp("parse_symbol");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), space_ptr),
            (ssa.pointer_type(), text_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
