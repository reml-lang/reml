//! Controls evaluation order and the string, scalar, and span ABIs for numeric lexer diagnostics.
use super::super::{
    emit_array_element_expr, emit_parse_string_ptr_arg, emit_value_expr, ensure_call_arg_pointer,
    ensure_i64_value, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    INTRINSIC_PARSE_LEX_NUMERIC_OVERFLOW_ERROR, INTRINSIC_PARSE_LEX_NUMERIC_PARSE_ERROR,
};
use std::collections::HashMap;

struct OverflowValues {
    digits: EmittedValue,
    min: EmittedValue,
    max: EmittedValue,
    target: EmittedValue,
    radix: EmittedValue,
    span: EmittedValue,
}

struct NumericArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
}

pub(in crate::codegen) fn numeric_overflow_error(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 6 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {}, {}, i64, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_NUMERIC_OVERFLOW_ERROR,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let values = evaluate_overflow_arguments(args, expr_map, ssa);
    let mut prepared = convert_overflow_arguments(values, ssa);
    let result = ssa.new_tmp("lex_numeric_overflow_error");
    prepared.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_NUMERIC_OVERFLOW_ERROR.into(),
        args: prepared.call_args,
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs: prepared.instrs,
    })
}

pub(in crate::codegen) fn numeric_parse_error(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_NUMERIC_PARSE_ERROR,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let repr_value = emit_value_expr(args[0], expr_map, ssa);
    let cause_value = emit_value_expr(args[1], expr_map, ssa);
    let span_value = ensure_call_arg_pointer(emit_value_expr(args[2], expr_map, ssa), ssa);
    let (repr_ptr, mut instrs) =
        emit_parse_string_ptr_arg(repr_value, ssa, "lex.numeric_parse_error repr");
    let (cause_ptr, mut extra) =
        emit_parse_string_ptr_arg(cause_value, ssa, "lex.numeric_parse_error cause");
    instrs.append(&mut extra);
    instrs.extend(span_value.instrs);
    let result = ssa.new_tmp("lex_numeric_parse_error");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_NUMERIC_PARSE_ERROR.into(),
        args: vec![
            (ssa.pointer_type(), repr_ptr),
            (ssa.pointer_type(), cause_ptr),
            (ssa.pointer_type(), span_value.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn evaluate_overflow_arguments(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> OverflowValues {
    let digits_value = emit_value_expr(args[0], expr_map, ssa);
    let min_value = emit_value_expr(args[1], expr_map, ssa);
    let max_value = emit_value_expr(args[2], expr_map, ssa);
    let target_value = emit_value_expr(args[3], expr_map, ssa);
    let radix_value = ensure_i64_value(
        emit_value_expr(args[4], expr_map, ssa),
        ssa,
        "lex.numeric_overflow_error radix",
    );
    let span_value = ensure_call_arg_pointer(emit_value_expr(args[5], expr_map, ssa), ssa);
    OverflowValues {
        digits: digits_value,
        min: min_value,
        max: max_value,
        target: target_value,
        radix: radix_value,
        span: span_value,
    }
}

fn convert_overflow_arguments(values: OverflowValues, ssa: &mut LlvmBuilder) -> NumericArguments {
    let OverflowValues {
        digits: digits_value,
        min: min_value,
        max: max_value,
        target: target_value,
        radix: radix_value,
        span: span_value,
    } = values;
    let (digits_ptr, mut instrs) =
        emit_parse_string_ptr_arg(digits_value, ssa, "lex.numeric_overflow_error digits");
    let (min_ptr, mut extra) =
        emit_parse_string_ptr_arg(min_value, ssa, "lex.numeric_overflow_error min");
    instrs.append(&mut extra);
    let (max_ptr, mut extra) =
        emit_parse_string_ptr_arg(max_value, ssa, "lex.numeric_overflow_error max");
    instrs.append(&mut extra);
    let (target_ptr, mut extra) =
        emit_parse_string_ptr_arg(target_value, ssa, "lex.numeric_overflow_error target");
    instrs.append(&mut extra);
    instrs.extend(radix_value.instrs);
    instrs.extend(span_value.instrs);
    let call_args = vec![
        (ssa.pointer_type(), digits_ptr),
        (ssa.pointer_type(), min_ptr),
        (ssa.pointer_type(), max_ptr),
        (ssa.pointer_type(), target_ptr),
        ("i64".into(), radix_value.operand),
        (ssa.pointer_type(), span_value.operand),
    ];
    NumericArguments { instrs, call_args }
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_overflow_error(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 6 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {}, {}, i64, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_NUMERIC_OVERFLOW_ERROR,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let digits_value = emit_array_element_expr(&args[0], ssa);
    let min_value = emit_array_element_expr(&args[1], ssa);
    let max_value = emit_array_element_expr(&args[2], ssa);
    let target_value = emit_array_element_expr(&args[3], ssa);
    let radix_value = ensure_i64_value(
        emit_array_element_expr(&args[4], ssa),
        ssa,
        "lex.numeric_overflow_error radix",
    );
    let span_value = ensure_call_arg_pointer(emit_array_element_expr(&args[5], ssa), ssa);
    let (digits_ptr, mut instrs) =
        emit_parse_string_ptr_arg(digits_value, ssa, "lex.numeric_overflow_error digits");
    let (min_ptr, mut extra) =
        emit_parse_string_ptr_arg(min_value, ssa, "lex.numeric_overflow_error min");
    instrs.append(&mut extra);
    let (max_ptr, mut extra) =
        emit_parse_string_ptr_arg(max_value, ssa, "lex.numeric_overflow_error max");
    instrs.append(&mut extra);
    let (target_ptr, mut extra) =
        emit_parse_string_ptr_arg(target_value, ssa, "lex.numeric_overflow_error target");
    instrs.append(&mut extra);
    instrs.extend(radix_value.instrs);
    instrs.extend(span_value.instrs);
    let result = ssa.new_tmp("lex_numeric_overflow_error");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_NUMERIC_OVERFLOW_ERROR.into(),
        args: vec![
            (ssa.pointer_type(), digits_ptr),
            (ssa.pointer_type(), min_ptr),
            (ssa.pointer_type(), max_ptr),
            (ssa.pointer_type(), target_ptr),
            ("i64".into(), radix_value.operand),
            (ssa.pointer_type(), span_value.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_parse_error(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_NUMERIC_PARSE_ERROR,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let repr_value = emit_array_element_expr(&args[0], ssa);
    let cause_value = emit_array_element_expr(&args[1], ssa);
    let span_value = ensure_call_arg_pointer(emit_array_element_expr(&args[2], ssa), ssa);
    let (repr_ptr, mut instrs) =
        emit_parse_string_ptr_arg(repr_value, ssa, "lex.numeric_parse_error repr");
    let (cause_ptr, mut extra) =
        emit_parse_string_ptr_arg(cause_value, ssa, "lex.numeric_parse_error cause");
    instrs.append(&mut extra);
    instrs.extend(span_value.instrs);
    let result = ssa.new_tmp("lex_numeric_parse_error");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_NUMERIC_PARSE_ERROR.into(),
        args: vec![
            (ssa.pointer_type(), repr_ptr),
            (ssa.pointer_type(), cause_ptr),
            (ssa.pointer_type(), span_value.operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
