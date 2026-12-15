//! Lowers parser combinators, callbacks, and repetition and handles parser cleanup.
use super::super::{
    emit_array_element_expr, emit_inline_parse_binary_parser_call, emit_inline_parse_parser_value,
    emit_inline_parse_ternary_parser_call, emit_inline_parse_unary_parser_call,
    emit_parse_binary_parser_call, emit_parse_callback_arg, emit_parse_choice_from_array_literal,
    emit_parse_i64_arg, emit_parse_parser_arg, emit_parse_repeat_max_arg,
    emit_parse_repeat_max_value, emit_parse_ternary_parser_call, emit_parse_unary_parser_call,
    emit_value_expr, ensure_call_arg_pointer, inline_repeat_max_has_supported_type,
    is_unit_return_signature, parse_literal_summary, release_borrowed_call_temporary,
    BuiltinCallKind, EmittedValue, LiteralSummary, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    MirExprKind, INTRINSIC_PARSE_AND_THEN, INTRINSIC_PARSE_ATTEMPT, INTRINSIC_PARSE_BETWEEN,
    INTRINSIC_PARSE_CHOICE_FROM_LIST, INTRINSIC_PARSE_CUT, INTRINSIC_PARSE_CUT_HERE,
    INTRINSIC_PARSE_DELIMITED, INTRINSIC_PARSE_MANY, INTRINSIC_PARSE_MANY1,
    INTRINSIC_PARSE_MANY_TILL, INTRINSIC_PARSE_MAP, INTRINSIC_PARSE_MAP_UNIT, INTRINSIC_PARSE_OPT,
    INTRINSIC_PARSE_OR, INTRINSIC_PARSE_PRECEDED, INTRINSIC_PARSE_REPEAT, INTRINSIC_PARSE_SEP_BY,
    INTRINSIC_PARSE_SEP_BY1, INTRINSIC_PARSE_SKIP_L, INTRINSIC_PARSE_SKIP_R,
    INTRINSIC_PARSE_TERMINATED, INTRINSIC_PARSE_THEN, INTRINSIC_PARSE_TRACE,
};
use std::collections::HashMap;

pub(in crate::codegen) fn then(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseThen => INTRINSIC_PARSE_THEN,
        BuiltinCallKind::ParseAndThen => INTRINSIC_PARSE_AND_THEN,
        BuiltinCallKind::ParseSkipL => INTRINSIC_PARSE_SKIP_L,
        BuiltinCallKind::ParseSkipR => INTRINSIC_PARSE_SKIP_R,
        BuiltinCallKind::ParseOr => INTRINSIC_PARSE_OR,
        _ => INTRINSIC_PARSE_THEN,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let lhs_value = emit_value_expr(args[0], expr_map, ssa);
    let rhs_value = emit_value_expr(args[1], expr_map, ssa);
    let (lhs_ptr, mut instrs) = emit_parse_parser_arg(lhs_value, ssa, "parse.binop");
    let rhs_ptr = if kind == BuiltinCallKind::ParseAndThen {
        let (mapper_ptr, mapper_instrs) = emit_parse_callback_arg(rhs_value, ssa, "parse.and_then");
        instrs.extend(mapper_instrs);
        mapper_ptr
    } else {
        let (rhs_ptr, rhs_instrs) = emit_parse_parser_arg(rhs_value, ssa, "parse.binop");
        instrs.extend(rhs_instrs);
        rhs_ptr
    };
    let result = ssa.new_tmp("parse_bin");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![(ssa.pointer_type(), lhs_ptr), (ssa.pointer_type(), rhs_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn map(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let mapper_returns_unit = expr_map
        .get(&args[1])
        .map(|expr| is_unit_return_signature(&expr.ty))
        .unwrap_or(false);
    let intrinsic = if mapper_returns_unit {
        INTRINSIC_PARSE_MAP_UNIT
    } else {
        INTRINSIC_PARSE_MAP
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        intrinsic,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_value_expr(args[0], expr_map, ssa);
    let mapper_value = emit_value_expr(args[1], expr_map, ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.map");
    let (mapper_ptr, mapper_instrs) = emit_parse_callback_arg(mapper_value, ssa, "parse.map");
    instrs.extend(mapper_instrs);
    let result = ssa.new_tmp("parse_map");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: intrinsic.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            (ssa.pointer_type(), mapper_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn choice(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let arg_id = *args.first()?;
    if let Some(expr) = expr_map.get(&arg_id) {
        if let MirExprKind::Literal { summary } = &expr.kind {
            if let LiteralSummary::Array { elements } = parse_literal_summary(summary) {
                return Some(emit_parse_choice_from_array_literal(&elements, ssa));
            }
        }
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_CHOICE_FROM_LIST,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let arg_value = emit_value_expr(arg_id, expr_map, ssa);
    let boxed = ensure_call_arg_pointer(arg_value, ssa);
    let result = ssa.new_tmp("parse_choice");
    let mut instrs = boxed.instrs;
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_CHOICE_FROM_LIST.into(),
        args: vec![(ssa.pointer_type(), boxed.operand.clone())],
    });
    instrs.extend(release_borrowed_call_temporary(
        arg_id,
        &boxed.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn cut(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_CUT, "parse.cut")
}

pub(in crate::codegen) fn cut_here(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_CUT_HERE
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_cut_here");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_CUT_HERE.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn attempt(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_ATTEMPT,
        "parse.attempt",
    )
}

pub(in crate::codegen) fn trace(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_TRACE, "parse.trace")
}

pub(in crate::codegen) fn opt(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_OPT, "parse.opt")
}

pub(in crate::codegen) fn many(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_MANY, "parse.many")
}

pub(in crate::codegen) fn many1(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_unary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_MANY1, "parse.many1")
}

pub(in crate::codegen) fn repeat(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, i64, i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_REPEAT,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_value_expr(args[0], expr_map, ssa);
    let min_value = emit_value_expr(args[1], expr_map, ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.repeat");
    let (min_operand, min_instrs) = emit_parse_i64_arg(min_value, ssa, "parse.repeat");
    instrs.extend(min_instrs);
    let (max_operand, max_instrs) =
        if let Some(value) = emit_parse_repeat_max_arg(args[2], expr_map, ssa) {
            value
        } else {
            let max_value = emit_value_expr(args[2], expr_map, ssa);
            emit_parse_repeat_max_value(max_value, ssa)
        };
    instrs.extend(max_instrs);
    let result = ssa.new_tmp("parse_repeat");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_REPEAT.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            ("i64".into(), min_operand),
            ("i64".into(), max_operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn sep_by(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(args, expr_map, ssa, INTRINSIC_PARSE_SEP_BY, "parse.sep_by")
}

pub(in crate::codegen) fn sep_by1(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_SEP_BY1,
        "parse.sep_by1",
    )
}

pub(in crate::codegen) fn many_till(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_MANY_TILL,
        "parse.many_till",
    )
}

pub(in crate::codegen) fn between(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_ternary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_BETWEEN,
        "parse.between",
    )
}

pub(in crate::codegen) fn preceded(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_PRECEDED,
        "parse.preceded",
    )
}

pub(in crate::codegen) fn terminated(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_binary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_TERMINATED,
        "parse.terminated",
    )
}

pub(in crate::codegen) fn delimited(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_parse_ternary_parser_call(
        args,
        expr_map,
        ssa,
        INTRINSIC_PARSE_DELIMITED,
        "parse.delimited",
    )
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_then(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseThen => INTRINSIC_PARSE_THEN,
        BuiltinCallKind::ParseAndThen => INTRINSIC_PARSE_AND_THEN,
        BuiltinCallKind::ParseSkipL => INTRINSIC_PARSE_SKIP_L,
        BuiltinCallKind::ParseSkipR => INTRINSIC_PARSE_SKIP_R,
        BuiltinCallKind::ParseOr => INTRINSIC_PARSE_OR,
        _ => INTRINSIC_PARSE_THEN,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let lhs_value = emit_inline_parse_parser_value(&args[0], ssa);
    let rhs_value = if kind == BuiltinCallKind::ParseAndThen {
        emit_array_element_expr(&args[1], ssa)
    } else {
        emit_inline_parse_parser_value(&args[1], ssa)
    };
    let (lhs_ptr, mut instrs) = emit_parse_parser_arg(lhs_value, ssa, "parse.binop");
    let rhs_ptr = if kind == BuiltinCallKind::ParseAndThen {
        let (mapper_ptr, mapper_instrs) =
            emit_parse_callback_arg(rhs_value, ssa, "parse.and_then.inline");
        instrs.extend(mapper_instrs);
        mapper_ptr
    } else {
        let (rhs_ptr, rhs_instrs) = emit_parse_parser_arg(rhs_value, ssa, "parse.binop");
        instrs.extend(rhs_instrs);
        rhs_ptr
    };
    let result = ssa.new_tmp("parse_bin");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![(ssa.pointer_type(), lhs_ptr), (ssa.pointer_type(), rhs_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_map(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let intrinsic = INTRINSIC_PARSE_MAP;
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        intrinsic,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_inline_parse_parser_value(&args[0], ssa);
    let mapper_value = emit_array_element_expr(&args[1], ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.map");
    let (mapper_ptr, mapper_instrs) =
        emit_parse_callback_arg(mapper_value, ssa, "parse.map.inline");
    instrs.extend(mapper_instrs);
    let result = ssa.new_tmp("parse_map");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: intrinsic.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            (ssa.pointer_type(), mapper_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_choice(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_CHOICE_FROM_LIST,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let arg_value = emit_array_element_expr(&args[0], ssa);
    let boxed = ensure_call_arg_pointer(arg_value, ssa);
    let result = ssa.new_tmp("parse_choice");
    let mut instrs = boxed.instrs;
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_CHOICE_FROM_LIST.into(),
        args: vec![(ssa.pointer_type(), boxed.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_cut(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_CUT, "parse.cut")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_cut_here(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_CUT_HERE
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_cut_here");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_CUT_HERE.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_attempt(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_ATTEMPT, "parse.attempt")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_trace(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_TRACE, "parse.trace")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_opt(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_OPT, "parse.opt")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_many(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_MANY, "parse.many")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_many1(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_unary_parser_call(args, ssa, INTRINSIC_PARSE_MANY1, "parse.many1")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_repeat(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 3 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, i64, i64)",
        ssa.pointer_type(),
        INTRINSIC_PARSE_REPEAT,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_inline_parse_parser_value(&args[0], ssa);
    let min_value = emit_array_element_expr(&args[1], ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.repeat");
    let (min_operand, min_instrs) = emit_parse_i64_arg(min_value, ssa, "parse.repeat");
    instrs.extend(min_instrs);
    let max_value = emit_array_element_expr(&args[2], ssa);
    let (max_operand, max_instrs) = if inline_repeat_max_has_supported_type(&args[2]) {
        emit_parse_repeat_max_value(max_value, ssa)
    } else {
        let unsupported = EmittedValue {
            ty: args[2]
                .get("ty")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unsupported")
                .into(),
            operand: max_value.operand,
            instrs: max_value.instrs,
        };
        emit_parse_repeat_max_value(unsupported, ssa)
    };
    instrs.extend(max_instrs);
    let result = ssa.new_tmp("parse_repeat");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_REPEAT.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            ("i64".into(), min_operand),
            ("i64".into(), max_operand),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_sep_by(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_SEP_BY, "parse.sep_by")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_sep_by1(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_SEP_BY1, "parse.sep_by1")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_many_till(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_MANY_TILL, "parse.many_till")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_between(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_ternary_parser_call(args, ssa, INTRINSIC_PARSE_BETWEEN, "parse.between")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_preceded(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_PRECEDED, "parse.preceded")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_terminated(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_binary_parser_call(args, ssa, INTRINSIC_PARSE_TERMINATED, "parse.terminated")
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_delimited(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    emit_inline_parse_ternary_parser_call(args, ssa, INTRINSIC_PARSE_DELIMITED, "parse.delimited")
}
