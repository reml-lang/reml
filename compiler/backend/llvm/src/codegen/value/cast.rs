//! Prepares cast operands, applies the checked ABI for each type, and handles result widths.
use super::super::{
    cast_source_kind_token, coerce_numeric_scalar, emit_value_expr, ensure_bool_value,
    ensure_char_value, ensure_f64_value, is_bool_type_token, is_char_type_token,
    is_float_type_token, is_unsigned_integer_type_token, register_cast_runtime_decls, EmittedValue,
    LlvmBuilder, LlvmInstr, MirCastTarget, MirExpr, MirExprId,
    INTRINSIC_CAST_FLOAT_TO_FLOAT_CHECKED, INTRINSIC_CAST_FLOAT_TO_INT_CHECKED,
    INTRINSIC_CAST_INT_CHECKED, INTRINSIC_CAST_INT_TO_CHAR_CHECKED,
    INTRINSIC_CAST_INT_TO_FLOAT_CHECKED, INTRINSIC_CAST_TO_BOOL_FROM_FLOAT,
    INTRINSIC_CAST_TO_BOOL_FROM_INT,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    inner: &MirExprId,
    target: &MirCastTarget,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    register_cast_runtime_decls(ssa);
    let source_value = emit_value_expr(*inner, expr_map, ssa);
    let source_token = expr_map
        .get(inner)
        .map(|expr| expr.ty.as_str())
        .unwrap_or("Int");
    let source_kind = cast_source_kind_token(source_token);
    match target {
        MirCastTarget::SignedInt { bits } | MirCastTarget::UnsignedInt { bits } => cast_integer(
            *bits,
            matches!(target, MirCastTarget::UnsignedInt { .. }),
            source_kind,
            source_token,
            source_value,
            ssa,
        ),
        MirCastTarget::Float { bits } => {
            cast_float(bits, source_kind, source_token, source_value, ssa)
        }
        MirCastTarget::Bool => cast_boolean(source_token, source_value, ssa),
        MirCastTarget::Char => cast_character(source_token, source_value, ssa),
    }
}

fn cast_integer(
    bits: u16,
    unsigned: bool,
    source_kind: i32,
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = prepare_integer_source(source_token, source_value, ssa);
    let mut instrs = value.instrs;
    let result = ssa.new_tmp(if unsigned { "cast_u64" } else { "cast_i64" });
    let propagating = ssa.record_panic_checkpoint;
    let mut args = vec![(value.ty.clone(), value.operand)];
    let callee = if value.ty == "double" {
        if propagating {
            "@reml_cast_float_to_int_propagating"
        } else {
            INTRINSIC_CAST_FLOAT_TO_INT_CHECKED
        }
    } else {
        args.push(("i32".into(), source_kind.to_string()));
        if propagating {
            "@reml_cast_int_propagating"
        } else {
            INTRINSIC_CAST_INT_CHECKED
        }
    };
    args.extend([
        ("i32".into(), i32::from(unsigned).to_string()),
        ("i32".into(), bits.to_string()),
    ]);
    if propagating {
        let arg_types = args
            .iter()
            .map(|(ty, _)| ty.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        ssa.register_decl(format!("declare i64 {callee}({arg_types})"));
    }
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "i64".into(),
        callee: callee.into(),
        args,
    });
    if propagating {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    coerce_numeric_scalar(
        EmittedValue {
            ty: "i64".into(),
            operand: result,
            instrs,
        },
        &format!("i{bits}"),
        unsigned,
        ssa,
        "as-cast result",
    )
}

fn cast_float(
    bits: &u16,
    source_kind: i32,
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_float_type_token(source_token) {
        float_from_float(bits, source_value, ssa)
    } else {
        float_from_integer(bits, source_kind, source_token, source_value, ssa)
    }
}

fn cast_boolean(
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_float_type_token(source_token) {
        boolean_from_float(source_value, ssa)
    } else if is_bool_type_token(source_token) {
        ensure_bool_value(source_value, ssa, "as-cast source")
    } else if is_char_type_token(source_token) {
        boolean_from_character(source_value, ssa)
    } else {
        boolean_from_integer(source_token, source_value, ssa)
    }
}

fn cast_character(
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = if is_bool_type_token(source_token) {
        widen_boolean(source_value, ssa)
    } else if is_char_type_token(source_token) {
        let char_value = ensure_char_value(source_value, ssa, "as-cast source");
        return char_value;
    } else {
        coerce_numeric_scalar(
            source_value,
            "i64",
            is_unsigned_integer_type_token(source_token),
            ssa,
            "as-cast source",
        )
    };
    let mut instrs = value.instrs;
    let result = ssa.new_tmp("cast_char");
    let (callee, ret_ty) = if ssa.record_panic_checkpoint {
        let callee = "@reml_cast_int_to_char_propagating";
        ssa.register_decl(format!("declare i64 {callee}(i64)"));
        (callee, "i64")
    } else {
        (INTRINSIC_CAST_INT_TO_CHAR_CHECKED, "i32")
    };
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.into(),
        callee: callee.into(),
        args: vec![("i64".into(), value.operand)],
    });
    if ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    coerce_numeric_scalar(
        EmittedValue {
            ty: ret_ty.into(),
            operand: result,
            instrs,
        },
        "i32",
        true,
        ssa,
        "as-cast result",
    )
}

fn prepare_integer_source(
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_float_type_token(source_token) {
        ensure_f64_value(source_value, ssa, "as-cast source")
    } else if is_bool_type_token(source_token) {
        widen_boolean(source_value, ssa)
    } else if is_char_type_token(source_token) {
        widen_character(source_value, ssa)
    } else {
        coerce_numeric_scalar(
            source_value,
            "i64",
            is_unsigned_integer_type_token(source_token),
            ssa,
            "as-cast source",
        )
    }
}

fn prepare_scalar_source(
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_bool_type_token(source_token) {
        widen_boolean(source_value, ssa)
    } else if is_char_type_token(source_token) {
        widen_character(source_value, ssa)
    } else {
        coerce_numeric_scalar(
            source_value,
            "i64",
            is_unsigned_integer_type_token(source_token),
            ssa,
            "as-cast source",
        )
    }
}

fn float_from_float(bits: &u16, source_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let value = ensure_f64_value(source_value, ssa, "as-cast source");
    let mut instrs = value.instrs;
    let result = ssa.new_tmp("cast_f64");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "double".into(),
        callee: INTRINSIC_CAST_FLOAT_TO_FLOAT_CHECKED.into(),
        args: vec![
            ("double".into(), value.operand),
            ("i32".into(), bits.to_string()),
        ],
    });
    coerce_numeric_scalar(
        EmittedValue {
            ty: "double".into(),
            operand: result,
            instrs,
        },
        if *bits == 32 { "float" } else { "double" },
        false,
        ssa,
        "as-cast result",
    )
}

fn float_from_integer(
    bits: &u16,
    source_kind: i32,
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = prepare_scalar_source(source_token, source_value, ssa);
    let mut instrs = value.instrs;
    let result = ssa.new_tmp("cast_int_to_f64");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "double".into(),
        callee: INTRINSIC_CAST_INT_TO_FLOAT_CHECKED.into(),
        args: vec![
            ("i64".into(), value.operand),
            ("i32".into(), source_kind.to_string()),
            ("i32".into(), bits.to_string()),
        ],
    });
    coerce_numeric_scalar(
        EmittedValue {
            ty: "double".into(),
            operand: result,
            instrs,
        },
        if *bits == 32 { "float" } else { "double" },
        false,
        ssa,
        "as-cast result",
    )
}

fn boolean_from_float(source_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let value = ensure_f64_value(source_value, ssa, "as-cast source");
    let mut instrs = value.instrs;
    let result = ssa.new_tmp("cast_bool");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.bool_type(),
        callee: INTRINSIC_CAST_TO_BOOL_FROM_FLOAT.into(),
        args: vec![("double".into(), value.operand)],
    });
    EmittedValue {
        ty: ssa.bool_type(),
        operand: result,
        instrs,
    }
}

fn boolean_from_character(source_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let char_value = ensure_char_value(source_value, ssa, "as-cast source");
    let mut instrs = char_value.instrs;
    let widened = ssa.new_tmp("char_to_i64");
    instrs.push(LlvmInstr::Raw(format!(
        "{widened} = zext i32 {} to i64",
        char_value.operand
    )));
    let result = ssa.new_tmp("cast_bool");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.bool_type(),
        callee: INTRINSIC_CAST_TO_BOOL_FROM_INT.into(),
        args: vec![("i64".into(), widened)],
    });
    EmittedValue {
        ty: ssa.bool_type(),
        operand: result,
        instrs,
    }
}

fn boolean_from_integer(
    source_token: &str,
    source_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = coerce_numeric_scalar(
        source_value,
        "i64",
        is_unsigned_integer_type_token(source_token),
        ssa,
        "as-cast source",
    );
    let mut instrs = value.instrs;
    let result = ssa.new_tmp("cast_bool");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.bool_type(),
        callee: INTRINSIC_CAST_TO_BOOL_FROM_INT.into(),
        args: vec![("i64".into(), value.operand)],
    });
    EmittedValue {
        ty: ssa.bool_type(),
        operand: result,
        instrs,
    }
}

fn widen_boolean(source_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let bool_value = ensure_bool_value(source_value, ssa, "as-cast source");
    let mut instrs = bool_value.instrs;
    let widened = ssa.new_tmp("bool_to_i64");
    instrs.push(LlvmInstr::Raw(format!(
        "{widened} = zext i1 {} to i64",
        bool_value.operand
    )));
    EmittedValue {
        ty: "i64".into(),
        operand: widened,
        instrs,
    }
}

fn widen_character(source_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let char_value = ensure_char_value(source_value, ssa, "as-cast source");
    let mut instrs = char_value.instrs;
    let widened = ssa.new_tmp("char_to_i64");
    instrs.push(LlvmInstr::Raw(format!(
        "{widened} = zext i32 {} to i64",
        char_value.operand
    )));
    EmittedValue {
        ty: "i64".into(),
        operand: widened,
        instrs,
    }
}
