//! Evaluates binary operands in order, applies the type-specific ABI, and delegates short-circuit control.
use super::super::{
    coerce_numeric_scalar, emit_bool_expr, emit_string_concat, emit_string_literal_ptr,
    emit_tuple_value_from_args, emit_value_expr, ensure_i64_value, ensure_string_value,
    ensure_typed_call_arg_pointer, is_float_type_token, map_type_token_to_llvm,
    normalize_boxed_number, register_direct_call_decl, release_borrowed_call_temporary,
    release_inline_arc, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    INTRINSIC_INT_ADD_CHECKED, INTRINSIC_INT_DIV_CHECKED, INTRINSIC_INT_MUL_CHECKED,
    INTRINSIC_INT_REM_CHECKED, INTRINSIC_INT_SUB_CHECKED,
};
use reml_analysis_model::fixed_integer_semantics::{
    FixedIntegerOperator, FixedIntegerType, IntegerCountOperation,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    expr_id: MirExprId,
    operator: &str,
    left: &MirExprId,
    right: &MirExprId,
    ty: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    match operator {
        reml_mir::SUM_PLACE_READ => {
            let mut value = emit_value_expr(*left, expr_map, ssa);
            if let Some(expr) = expr_map.get(left) {
                super::super::algebraic_place::load_match_target(&mut value, &expr.ty, ssa);
            }
            value
        }
        ".." | "..=" => emit_range(left, right, expr_map, ssa),
        "__reml_compare_order" => emit_ordering(left, right, expr_map, ssa),
        "&&" | "and" | "||" | "or" | "==" | "!=" | "<" | "<=" | ">" | ">=" => {
            emit_boolean(expr_id, expr_map, ssa)
        }
        "+" => emit_add(ty, left, right, expr_map, ssa),
        "%" => emit_remainder(ty, left, right, expr_map, ssa),
        "-" => emit_subtract(ty, left, right, expr_map, ssa),
        "*" => emit_multiply(ty, left, right, expr_map, ssa),
        "**" => emit_power(ty, left, right, expr_map, ssa),
        "&" | "|" | "^" => {
            let lhs = emit_value_expr(*left, expr_map, ssa);
            let rhs = emit_value_expr(*right, expr_map, ssa);
            emit_bitwise(operator, ty, lhs, rhs, ssa)
        }
        "~" => {
            let lhs = emit_value_expr(*left, expr_map, ssa);
            let rhs = EmittedValue { ty: "i64".into(), operand: "-1".into(), instrs: Vec::new() };
            emit_bitwise("^", ty, lhs, rhs, ssa)
        }
        "<<" | ">>" | "lshr" => {
            let lhs = emit_value_expr(*left, expr_map, ssa);
            let rhs = emit_value_expr(*right, expr_map, ssa);
            let op = match operator {
                "<<" => IntegerCountOperation::ShiftLeft,
                ">>" => IntegerCountOperation::ShiftRight,
                _ => IntegerCountOperation::LogicalShiftRight,
            };
            emit_checked_integer("shift", op as i32, None, ty, lhs, rhs, ssa)
        }
        "/" => emit_divide(ty, left, right, expr_map, ssa),
        _ => emit_unsupported(operator, ssa),
    }
}

fn emit_ordering(
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    use reml_mir::collection_key::CollectionKeyLayout;

    let Some(source_type) = expr_map.get(left).map(|expr| expr.ty.as_str()) else {
        return emit_unsupported("__reml_compare_order", ssa);
    };
    let lhs_val = emit_value_expr(*left, expr_map, ssa);
    let rhs_val = emit_value_expr(*right, expr_map, ssa);
    if !ssa.is_wasm_target()
        && matches!(source_type.trim(), "Int" | "int" | "i64" | "I64")
        && lhs_val.ty == "i64"
        && rhs_val.ty == "i64"
    {
        let mut instrs = lhs_val.instrs;
        instrs.extend(rhs_val.instrs);
        let lt = ssa.new_tmp("cmp_lt");
        let gt = ssa.new_tmp("cmp_gt");
        let gt_tag = ssa.new_tmp("cmp_gt_tag");
        let tag = ssa.new_tmp("cmp_tag");
        let operand = ssa.new_tmp("ordering");
        let ptr = ssa.pointer_type();
        instrs.push(LlvmInstr::Raw(format!(
            "{lt} = icmp slt i64 {}, {}",
            lhs_val.operand, rhs_val.operand
        )));
        instrs.push(LlvmInstr::Raw(format!(
            "{gt} = icmp sgt i64 {}, {}",
            lhs_val.operand, rhs_val.operand
        )));
        instrs.push(LlvmInstr::Raw(format!(
            "{gt_tag} = select i1 {gt}, i32 2, i32 1"
        )));
        instrs.push(LlvmInstr::Raw(format!(
            "{tag} = select i1 {lt}, i32 0, i32 {gt_tag}"
        )));
        register_direct_call_decl(
            ssa,
            "reml_adt_nullary_shared",
            &ptr,
            &[("i32".into(), tag.clone())],
        );
        instrs.push(LlvmInstr::Call {
            result: Some(operand.clone()),
            ret_ty: ptr.clone(),
            callee: "@reml_adt_nullary_shared".into(),
            args: vec![("i32".into(), tag)],
        });
        return EmittedValue {
            ty: ptr,
            operand,
            instrs,
        };
    }
    let registry = &ssa.ctor_registry;
    let layout = (!source_type.contains('\''))
        .then(|| CollectionKeyLayout::for_type(source_type, &registry.key_records, &registry.key_sums))
        .flatten()
        .map(|layout| serde_json::to_string(&layout).expect("キーレイアウトの直列化"));
    let mut instrs = Vec::new();
    let mut args = Vec::new();
    let mut cleanup = Vec::new();
    let ptr = ssa.pointer_type();
    for (operand, value) in [(left, lhs_val), (right, rhs_val)] {
        let boxed_here = value.ty != ptr;
        let boxed = ensure_typed_call_arg_pointer(value, Some(source_type), ssa);
        instrs.extend(boxed.instrs);
        if boxed_here {
            cleanup.push(release_inline_arc(boxed.operand.clone(), ssa));
        } else {
            cleanup.extend(release_borrowed_call_temporary(*operand, &boxed.operand, expr_map, ssa));
        }
        args.push((ptr.clone(), boxed.operand));
    }
    let (layout_ptr, layout_length) = if let Some(layout) = layout {
        let (pointer, layout_instrs) = emit_string_literal_ptr(&layout, ssa);
        instrs.extend(layout_instrs);
        (pointer, layout.len())
    } else {
        ("null".into(), 0)
    };
    args.push((ptr.clone(), layout_ptr));
    args.push(("i64".into(), layout_length.to_string()));
    let symbol = "reml_compare_key_order_v1";
    register_direct_call_decl(ssa, symbol, &ptr, &args);
    let operand = ssa.new_tmp("ordering");
    instrs.push(LlvmInstr::Call {
        result: Some(operand.clone()),
        ret_ty: ptr.clone(),
        callee: format!("@{symbol}"),
        args,
    });
    instrs.extend(cleanup);
    EmittedValue { ty: ptr, operand, instrs }
}

fn emit_range(
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let bounds = [left, right]
        .into_iter()
        .map(|bound| {
            let value = emit_value_expr(*bound, expr_map, ssa);
            let source_ty = expr_map.get(bound).map(|expr| expr.ty.as_str());
            normalize_boxed_number(value, source_ty, ssa)
        })
        .collect();
    // 整数の端点は共通の i64 ボックスに収め、射影後は元の符号と幅で扱う。
    let mut range = emit_tuple_value_from_args(bounds, ssa);
    range.instrs.insert(
        0,
        LlvmInstr::Comment("range value -> owned [start,end] aggregate".into()),
    );
    range
}

fn emit_boolean(
    expr_id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (cond, instrs) = emit_bool_expr(expr_id, expr_map, ssa);
    EmittedValue {
        ty: ssa.bool_type(),
        operand: cond,
        instrs,
    }
}

fn emit_add(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    let string_ty = ssa.string_type();
    let is_stringish = lhs.ty == string_ty || rhs.ty == string_ty;
    if is_stringish {
        add_string(lhs, rhs, left, right, expr_map, ssa)
    } else if is_float_type_token(ty) {
        arithmetic_float("fadd", ty, lhs, rhs, ssa)
    } else {
        arithmetic_integer(FixedIntegerOperator::Add, ty, lhs, rhs, ssa)
    }
}

fn emit_remainder(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    arithmetic_integer(FixedIntegerOperator::Remainder, ty, lhs, rhs, ssa)
}

fn emit_subtract(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    if is_float_type_token(ty) {
        arithmetic_float("fsub", ty, lhs, rhs, ssa)
    } else {
        arithmetic_integer(FixedIntegerOperator::Subtract, ty, lhs, rhs, ssa)
    }
}

fn emit_multiply(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    if is_float_type_token(ty) {
        arithmetic_float("fmul", ty, lhs, rhs, ssa)
    } else {
        arithmetic_integer(FixedIntegerOperator::Multiply, ty, lhs, rhs, ssa)
    }
}

fn emit_power(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    if FixedIntegerType::from_type_token(ty).is_some() {
        return emit_checked_integer(
            "pow",
            IntegerCountOperation::Power as i32,
            None,
            ty,
            lhs,
            rhs,
            ssa,
        );
    }
    let Some(float_ty) =
        map_type_token_to_llvm(ty, ssa).filter(|ty| matches!(ty.as_str(), "float" | "double"))
    else {
        return emit_unsupported("**", ssa);
    };
    let integer_exponent = expr_map
        .get(right)
        .is_some_and(|expr| FixedIntegerType::from_type_token(&expr.ty).is_some());
    let suffix = if float_ty == "float" { "f32" } else { "f64" };
    let (symbol, exponent_type) = if integer_exponent {
        (format!("reml_float_powi_{suffix}_v1"), "i64")
    } else {
        (format!("llvm.pow.{suffix}"), float_ty.as_str())
    };
    let lhs = coerce_numeric_scalar(lhs, &float_ty, false, ssa, "power base");
    let rhs = coerce_numeric_scalar(rhs, exponent_type, false, ssa, "power exponent");
    let args = vec![
        (float_ty.clone(), lhs.operand),
        (exponent_type.into(), rhs.operand),
    ];
    register_direct_call_decl(ssa, &symbol, &float_ty, &args);
    let operand = ssa.new_tmp("pow");
    let mut instrs = lhs.instrs;
    instrs.extend(rhs.instrs);
    instrs.push(LlvmInstr::Call {
        result: Some(operand.clone()),
        ret_ty: float_ty.clone(),
        callee: format!("@{symbol}"),
        args,
    });
    EmittedValue {
        ty: float_ty,
        operand,
        instrs,
    }
}

fn emit_bitwise(
    operator: &str,
    ty: &str,
    lhs: EmittedValue,
    rhs: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let Some(fixed) = FixedIntegerType::from_type_token(ty) else {
        return emit_unsupported(operator, ssa);
    };
    let op = match operator {
        "&" => "and",
        "|" => "or",
        _ => "xor",
    };
    let ty = format!("i{}", fixed.bits);
    let lhs = coerce_numeric_scalar(lhs, &ty, !fixed.signed, ssa, "bitwise lhs");
    let rhs = coerce_numeric_scalar(rhs, &ty, !fixed.signed, ssa, "bitwise rhs");
    let mut instrs = lhs.instrs;
    instrs.extend(rhs.instrs);
    let operand = ssa.new_tmp(op);
    instrs.push(LlvmInstr::BinOp {
        result: operand.clone(),
        op: op.into(),
        ty: ty.clone(),
        lhs: lhs.operand,
        rhs: rhs.operand,
    });
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

fn emit_divide(
    ty: &str,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = emit_value_expr(*left, expr_map, ssa);
    let rhs = emit_value_expr(*right, expr_map, ssa);
    if is_float_type_token(ty) {
        arithmetic_float("fdiv", ty, lhs, rhs, ssa)
    } else {
        arithmetic_integer(FixedIntegerOperator::Divide, ty, lhs, rhs, ssa)
    }
}

fn emit_unsupported(operator: &str, ssa: &mut LlvmBuilder) -> EmittedValue {
    ssa.record_recovery_error(
        "backend.lowering.unsupported_binary_operator",
        "supported binary operator",
        operator,
        "binary operator is unsupported; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(format!(
            "binary op {operator} unsupported -> fallback null"
        ))],
    }
}

fn add_string(
    lhs: EmittedValue,
    rhs: EmittedValue,
    left: &MirExprId,
    right: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let lhs = ensure_string_value(lhs, ssa, "binary add lhs");
    let rhs = ensure_string_value(rhs, ssa, "binary add rhs");
    let left_operand = lhs.operand.clone();
    let right_operand = rhs.operand.clone();
    let mut value = emit_string_concat(lhs, rhs, ssa);
    value.instrs.extend(release_borrowed_call_temporary(
        *left,
        &left_operand,
        expr_map,
        ssa,
    ));
    value.instrs.extend(release_borrowed_call_temporary(
        *right,
        &right_operand,
        expr_map,
        ssa,
    ));
    value
}

// Keep the result as a typed scalar and box it only at a boundary that requires ownership.
fn arithmetic_float(
    op: &str,
    ty: &str,
    lhs: EmittedValue,
    rhs: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let llvm_ty = if map_type_token_to_llvm(ty, ssa).as_deref() == Some("float") {
        "float"
    } else {
        "double"
    };
    let lhs = coerce_numeric_scalar(lhs, llvm_ty, false, ssa, "float binary lhs");
    let rhs = coerce_numeric_scalar(rhs, llvm_ty, false, ssa, "float binary rhs");
    let mut instrs = lhs.instrs;
    instrs.extend(rhs.instrs);
    let result = ssa.new_tmp(op);
    instrs.push(LlvmInstr::BinOp {
        result: result.clone(),
        op: op.into(),
        ty: llvm_ty.into(),
        lhs: lhs.operand,
        rhs: rhs.operand,
    });
    EmittedValue {
        ty: llvm_ty.into(),
        operand: result,
        instrs,
    }
}

fn arithmetic_integer(
    op: FixedIntegerOperator,
    ty: &str,
    lhs: EmittedValue,
    rhs: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    use FixedIntegerOperator::{Add, Divide, Multiply, Remainder, Subtract};

    let (name, intrinsic) = match op {
        Add => ("add", INTRINSIC_INT_ADD_CHECKED),
        Subtract => ("sub", INTRINSIC_INT_SUB_CHECKED),
        Multiply => ("mul", INTRINSIC_INT_MUL_CHECKED),
        Divide => ("div", INTRINSIC_INT_DIV_CHECKED),
        Remainder => ("mod", INTRINSIC_INT_REM_CHECKED),
    };
    emit_checked_integer(name, op.runtime_code(), Some(intrinsic), ty, lhs, rhs, ssa)
}

pub(in crate::codegen) fn emit_checked_integer(
    name: &str,
    operation: i32,
    intrinsic: Option<&str>,
    ty: &str,
    lhs: EmittedValue,
    rhs: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let fixed = FixedIntegerType::from_type_token(ty).filter(|ty| {
        intrinsic.is_none() || ssa.record_panic_checkpoint || !ty.signed || ty.bits != 64
    });
    let unsigned = fixed.is_some_and(|ty| !ty.signed);
    let prepare = |value, side, ssa: &mut LlvmBuilder| {
        let context = format!("binary {name} {side}");
        if fixed.is_some() {
            coerce_numeric_scalar(value, "i64", unsigned, ssa, &context)
        } else {
            ensure_i64_value(value, ssa, &context)
        }
    };
    let lhs = prepare(lhs, "lhs", ssa);
    let rhs = if operation >= IntegerCountOperation::Power as i32 {
        coerce_numeric_scalar(rhs, "i64", false, ssa, "integer exponent or shift count")
    } else {
        prepare(rhs, "rhs", ssa)
    };
    let mut instrs = lhs.instrs;
    instrs.extend(rhs.instrs);
    let mut args = vec![("i64".into(), lhs.operand), ("i64".into(), rhs.operand)];
    let callee = if let Some(fixed) = fixed {
        let callee = if ssa.record_panic_checkpoint {
            "@reml_fixed_int_propagating"
        } else {
            "@reml_fixed_int_checked"
        };
        ssa.register_decl(format!("declare i64 {callee}(i64, i64, i32, i32, i32)"));
        args.extend([
            ("i32".into(), operation.to_string()),
            ("i32".into(), i32::from(unsigned).to_string()),
            ("i32".into(), fixed.bits.to_string()),
        ]);
        callee
    } else {
        let intrinsic = intrinsic.expect("checked integer operation without a fixed integer type");
        ssa.register_decl(format!("declare i64 {intrinsic}(i64, i64)"));
        intrinsic
    };
    let result = ssa.new_tmp(name);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "i64".into(),
        callee: callee.into(),
        args,
    });
    if callee == "@reml_fixed_int_propagating" {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let value = EmittedValue {
        ty: "i64".into(),
        operand: result,
        instrs,
    };
    match fixed {
        Some(fixed) => coerce_numeric_scalar(
            value,
            &format!("i{}", fixed.bits),
            unsigned,
            ssa,
            "checked integer result",
        ),
        None => value,
    }
}
