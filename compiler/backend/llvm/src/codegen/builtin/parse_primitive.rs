//! Lowers parser primitive values, failures, rules, and labels through parser and string ABIs.
use super::super::{
    emit_array_element_expr, emit_inline_parse_parser_value, emit_parse_parser_arg,
    emit_parse_string_ptr_arg, emit_value_expr, ensure_call_arg_pointer, json_expr_is_unit,
    BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    INTRINSIC_PARSE_FAIL, INTRINSIC_PARSE_FAIL_ERROR, INTRINSIC_PARSE_LABEL,
    INTRINSIC_PARSE_LABEL_WITH, INTRINSIC_PARSE_LEX_STRING, INTRINSIC_PARSE_OK,
    INTRINSIC_PARSE_OK_VALUE, INTRINSIC_PARSE_RULE, INTRINSIC_PARSE_RULE_WITH,
    INTRINSIC_PARSE_SPACE,
};
use std::collections::HashMap;

pub(in crate::codegen) fn space(args: &[MirExprId], ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!("declare {} {}()", ssa.pointer_type(), INTRINSIC_PARSE_SPACE);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_space");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_SPACE.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn ok(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() > 1 {
        return None;
    }
    let mut instrs = Vec::new();
    let unit_argument = args.first().is_some_and(|arg_id| {
        expr_map
            .get(arg_id)
            .is_some_and(|expr| matches!(expr.ty.as_str(), "()" | "Unit" | "unit"))
    });
    let (callee, call_args) = if let Some(arg_id) = args.first().filter(|_| !unit_argument) {
        let arg_value = emit_value_expr(*arg_id, expr_map, ssa);
        let arg_ptr = ensure_call_arg_pointer(arg_value, ssa);
        instrs.extend(arg_ptr.instrs);
        let decl = format!(
            "declare {} {}({})",
            ssa.pointer_type(),
            INTRINSIC_PARSE_OK_VALUE,
            ssa.pointer_type()
        );
        ssa.register_decl(decl);
        (
            INTRINSIC_PARSE_OK_VALUE,
            vec![(ssa.pointer_type(), arg_ptr.operand)],
        )
    } else {
        let decl = format!("declare {} {}()", ssa.pointer_type(), INTRINSIC_PARSE_OK);
        ssa.register_decl(decl);
        (INTRINSIC_PARSE_OK, Vec::new())
    };
    let result = ssa.new_tmp("parse_ok");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn fail(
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
        INTRINSIC_PARSE_FAIL,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let arg_value = emit_value_expr(args[0], expr_map, ssa);
    let (arg_ptr, mut instrs) = emit_parse_string_ptr_arg(arg_value, ssa, "parse.fail");
    let result = ssa.new_tmp("parse_fail");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_FAIL.into(),
        args: vec![(ssa.pointer_type(), arg_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn fail_error(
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
        INTRINSIC_PARSE_FAIL_ERROR,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let arg_value = emit_value_expr(args[0], expr_map, ssa);
    let result = ssa.new_tmp("parse_fail_error");
    let mut instrs = arg_value.instrs;
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_FAIL_ERROR.into(),
        args: vec![(ssa.pointer_type(), arg_value.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn rule(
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
        INTRINSIC_PARSE_RULE,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let name_value = emit_value_expr(args[0], expr_map, ssa);
    let parser_value = emit_value_expr(args[1], expr_map, ssa);
    let (name_ptr, mut instrs) = emit_parse_string_ptr_arg(name_value, ssa, "parse.rule");
    let (parser_ptr, parser_instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.rule");
    instrs.extend(parser_instrs);
    let result = ssa.new_tmp("parse_rule");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_RULE.into(),
        args: vec![
            (ssa.pointer_type(), name_ptr),
            (ssa.pointer_type(), parser_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn label(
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
        INTRINSIC_PARSE_LABEL,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let name_value = emit_value_expr(args[0], expr_map, ssa);
    let parser_value = emit_value_expr(args[1], expr_map, ssa);
    let (name_ptr, mut instrs) = emit_parse_string_ptr_arg(name_value, ssa, "parse.label");
    let (parser_ptr, parser_instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.label");
    instrs.extend(parser_instrs);
    let result = ssa.new_tmp("parse_label");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LABEL.into(),
        args: vec![
            (ssa.pointer_type(), name_ptr),
            (ssa.pointer_type(), parser_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn rule_with(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseRuleWith => INTRINSIC_PARSE_RULE_WITH,
        BuiltinCallKind::ParseLabelWith => INTRINSIC_PARSE_LABEL_WITH,
        _ => INTRINSIC_PARSE_RULE_WITH,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_value_expr(args[0], expr_map, ssa);
    let name_value = emit_value_expr(args[1], expr_map, ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.rule_with");
    let (name_ptr, name_instrs) = emit_parse_string_ptr_arg(name_value, ssa, "parse.rule_with");
    instrs.extend(name_instrs);
    let result = ssa.new_tmp("parse_rule_with");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            (ssa.pointer_type(), name_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_ok(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() > 1 {
        return None;
    }
    let mut instrs = Vec::new();
    let unit_argument = args.first().is_some_and(json_expr_is_unit);
    let (callee, call_args) = if let Some(arg) = args.first().filter(|_| !unit_argument) {
        let value = emit_array_element_expr(arg, ssa);
        let value_ptr = ensure_call_arg_pointer(value, ssa);
        instrs.extend(value_ptr.instrs);
        let decl = format!(
            "declare {} {}({})",
            ssa.pointer_type(),
            INTRINSIC_PARSE_OK_VALUE,
            ssa.pointer_type()
        );
        ssa.register_decl(decl);
        (
            INTRINSIC_PARSE_OK_VALUE,
            vec![(ssa.pointer_type(), value_ptr.operand)],
        )
    } else {
        let decl = format!("declare {} {}()", ssa.pointer_type(), INTRINSIC_PARSE_OK);
        ssa.register_decl(decl);
        (INTRINSIC_PARSE_OK, Vec::new())
    };
    let result = ssa.new_tmp("parse_ok");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_fail(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_FAIL,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let arg_value = emit_array_element_expr(&args[0], ssa);
    let (arg_ptr, mut instrs) = emit_parse_string_ptr_arg(arg_value, ssa, "parse.fail");
    let result = ssa.new_tmp("parse_fail");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_FAIL.into(),
        args: vec![(ssa.pointer_type(), arg_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_lex_string(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_LEX_STRING,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let text_value = emit_array_element_expr(&args[0], ssa);
    let (text_ptr, mut instrs) = emit_parse_string_ptr_arg(text_value, ssa, "lex.string");
    let result = ssa.new_tmp("lex_string");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_LEX_STRING.into(),
        args: vec![(ssa.pointer_type(), text_ptr)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_rule(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseRule => INTRINSIC_PARSE_RULE,
        BuiltinCallKind::ParseLabel => INTRINSIC_PARSE_LABEL,
        _ => INTRINSIC_PARSE_RULE,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let name_value = emit_array_element_expr(&args[0], ssa);
    let parser_value = emit_inline_parse_parser_value(&args[1], ssa);
    let (name_ptr, mut instrs) = emit_parse_string_ptr_arg(name_value, ssa, "parse.rule");
    let (parser_ptr, parser_instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.rule");
    instrs.extend(parser_instrs);
    let result = ssa.new_tmp("parse_rule");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), name_ptr),
            (ssa.pointer_type(), parser_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_rule_with(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::ParseRuleWith => INTRINSIC_PARSE_RULE_WITH,
        BuiltinCallKind::ParseLabelWith => INTRINSIC_PARSE_LABEL_WITH,
        _ => INTRINSIC_PARSE_RULE_WITH,
    };
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        callee,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let parser_value = emit_inline_parse_parser_value(&args[0], ssa);
    let name_value = emit_array_element_expr(&args[1], ssa);
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(parser_value, ssa, "parse.rule_with");
    let (name_ptr, name_instrs) = emit_parse_string_ptr_arg(name_value, ssa, "parse.rule_with");
    instrs.extend(name_instrs);
    let result = ssa.new_tmp("parse_rule_with");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: vec![
            (ssa.pointer_type(), parser_ptr),
            (ssa.pointer_type(), name_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
