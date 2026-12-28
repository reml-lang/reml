//! Selects numeric operand and conversion types and uses the existing SSA values for evaluation and fixed ABI calls.
use super::super::{
    coerce_numeric_scalar, emit_value_expr, ensure_call_arg_pointer, register_direct_call_decl,
    sanitize_llvm_ident, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;
use reml_mir::c_scalar::{CIntegerType, C_PTRDIFF_T, C_SIZE_T};
use std::collections::HashMap;

fn portable_math_numeric_kind(type_token: &str) -> Option<i32> {
    let compact = type_token.replace(' ', "").to_ascii_lowercase();
    if matches!(
        compact.as_str(),
        "uint" | "u64" | "memorysize" | "memoryaddress" | C_SIZE_T
    ) || compact.ends_with(".uint")
    {
        Some(1)
    } else if matches!(
        compact.as_str(),
        "int" | "i64" | "memoryoffset" | C_PTRDIFF_T
    ) || compact.ends_with(".int")
    {
        Some(0)
    } else if matches!(compact.as_str(), "float" | "f64") || compact.ends_with(".float") {
        Some(2)
    } else {
        None
    }
}

fn conversion_integer(token: &str, ssa: &LlvmBuilder) -> Option<FixedIntegerType> {
    FixedIntegerType::from_type_token(token).or_else(|| {
        ssa.type_mapping
            .c_integer(CIntegerType::from_mir_token(token)?)
    })
}

fn portable_math_result_kind(type_token: &str, ssa: &LlvmBuilder) -> Option<i32> {
    let compact = type_token.replace(' ', "");
    let payload = compact.strip_prefix("Result<")?.split_once(',')?.0.trim();
    match payload.to_ascii_lowercase().as_str() {
        "memorysize" => Some(3),
        "memoryoffset" => Some(4),
        "memoryaddress" => Some(5),
        C_SIZE_T => Some(6),
        C_PTRDIFF_T => Some(7),
        _ => portable_math_numeric_kind(payload)
            .or_else(|| conversion_integer(payload, ssa)?.conversion_abi_tag()),
    }
}

fn emit_portable_math_runtime_call(
    symbol: &str,
    prefix: &str,
    mut values: Vec<EmittedValue>,
    extra: Vec<(String, String)>,
    ret_ty: String,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut instrs = Vec::new();
    let mut call_args = Vec::with_capacity(values.len() + extra.len());
    for value in values.drain(..) {
        instrs.extend(value.instrs);
        call_args.push((value.ty, value.operand));
    }
    call_args.extend(extra);
    register_direct_call_decl(ssa, symbol, &ret_ty, &call_args);
    let result = ssa.new_tmp(prefix);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol)),
        args: call_args,
    });
    EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    }
}

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    let source_kind = args
        .first()
        .and_then(|id| expr_map.get(id))
        .and_then(|expr| portable_math_numeric_kind(&expr.ty));
    let pointer = ssa.pointer_type();
    match kind {
        BuiltinCallKind::MathAbs | BuiltinCallKind::MathCos => {
            abs_or_cos(kind, args, expr_map, ssa, source_kind)
        }
        BuiltinCallKind::MathCheckedAdd
        | BuiltinCallKind::MathCheckedDiv
        | BuiltinCallKind::MathCheckedMul
        | BuiltinCallKind::MathCheckedPow
        | BuiltinCallKind::MathCheckedShl
        | BuiltinCallKind::MathCheckedShr
        | BuiltinCallKind::MathCheckedSub => checked(kind, args, expr_map, ssa, pointer),
        BuiltinCallKind::MathCountOnes
        | BuiltinCallKind::MathTrailingZeros
        | BuiltinCallKind::MathLowestOneMask => {
            let [argument] = args else {
                return None;
            };
            let fixed = FixedIntegerType::from_type_token(&expr_map.get(argument)?.ty)?;
            let width = format!("i{}", fixed.bits);
            let value = emit_value_expr(*argument, expr_map, ssa);
            let value = coerce_numeric_scalar(value, &width, !fixed.signed, ssa, "bit mask");
            if kind == BuiltinCallKind::MathLowestOneMask {
                // 固定幅のビット列に対し、オーバーフローを検査せずに補数を作る。
                let negated = ssa.new_tmp("mask_negated");
                let operand = ssa.new_tmp("lowest_one_mask");
                let mut instrs = value.instrs;
                instrs.push(LlvmInstr::BinOp {
                    result: negated.clone(),
                    op: "sub".into(),
                    ty: width.clone(),
                    lhs: "0".into(),
                    rhs: value.operand.clone(),
                });
                instrs.push(LlvmInstr::BinOp {
                    result: operand.clone(),
                    op: "and".into(),
                    ty: width.clone(),
                    lhs: value.operand,
                    rhs: negated,
                });
                return Some(EmittedValue {
                    ty: width,
                    operand,
                    instrs,
                });
            }
            let (intrinsic, suffix) = if kind == BuiltinCallKind::MathTrailingZeros {
                ("cttz", ", i1")
            } else {
                ("ctpop", "")
            };
            let callee = format!("@llvm.{intrinsic}.{width}");
            ssa.register_decl(format!("declare {width} {callee}({width}{suffix})"));
            let operand = ssa.new_tmp(intrinsic);
            let mut instrs = value.instrs;
            let mut arguments = vec![(width.clone(), value.operand)];
            if kind == BuiltinCallKind::MathTrailingZeros {
                arguments.push(("i1".into(), "false".into()));
            }
            instrs.push(LlvmInstr::Call {
                result: Some(operand.clone()),
                ret_ty: width.clone(),
                callee,
                args: arguments,
            });
            Some(coerce_numeric_scalar(
                EmittedValue {
                    ty: width,
                    operand,
                    instrs,
                },
                "i64",
                true,
                ssa,
                "bit count result",
            ))
        }
        BuiltinCallKind::MathModularMul
        | BuiltinCallKind::MathModularPow
        | BuiltinCallKind::MathDivCeil => {
            let (symbol, arity) = match kind {
                BuiltinCallKind::MathModularMul => ("reml_std_math_modular_mul_u64_v1", 3),
                BuiltinCallKind::MathModularPow => ("reml_std_math_modular_pow_u64_v1", 3),
                _ => ("reml_std_math_div_ceil_i64_v1", 2),
            };
            if args.len() != arity {
                return None;
            }
            let values = args
                .iter()
                .map(|id| {
                    let value = emit_value_expr(*id, expr_map, ssa);
                    coerce_numeric_scalar(value, "i64", true, ssa, "integer arithmetic")
                })
                .collect();
            let result = emit_portable_math_runtime_call(
                symbol,
                "integer_arithmetic_result",
                values,
                Vec::new(),
                "i64".into(),
                ssa,
            );
            if ssa.record_panic_checkpoint {
                ssa.panic_checkpoint = Some(result.instrs.len());
            }
            Some(result)
        }
        BuiltinCallKind::MathIsSet | BuiltinCallKind::MathLogicalShiftRight => {
            let [left, right] = args else {
                return None;
            };
            let ty = &expr_map.get(left)?.ty;
            let lhs = emit_value_expr(*left, expr_map, ssa);
            let rhs = emit_value_expr(*right, expr_map, ssa);
            let shifted = super::super::value::binary::emit_checked_integer(
                "logical_shift_right",
                reml_analysis_model::fixed_integer_semantics::IntegerCountOperation::LogicalShiftRight
                    as i32,
                None,
                ty,
                lhs,
                rhs,
                ssa,
            );
            if kind == BuiltinCallKind::MathIsSet {
                // 検査付き右シフトの結果から最下位ビットを取り出す。
                Some(coerce_numeric_scalar(
                    shifted,
                    "i1",
                    true,
                    ssa,
                    "is_set result",
                ))
            } else {
                Some(shifted)
            }
        }
        BuiltinCallKind::MathCheckedClamp if args.len() == 3 => {
            Some(emit_portable_math_runtime_call(
                "reml_std_math_checked_clamp_v1",
                "math_checked_clamp",
                args.iter()
                    .map(|id| emit_value_expr(*id, expr_map, ssa))
                    .collect(),
                Vec::new(),
                pointer,
                ssa,
            ))
        }
        BuiltinCallKind::MathTryInto => {
            try_into(args, expr_map, ssa, source_kind, pointer, result_type_hint)
        }
        BuiltinCallKind::MathRoundInto => {
            round_into(args, expr_map, ssa, source_kind, pointer, result_type_hint)
        }
        BuiltinCallKind::MathExp => exp(args, expr_map, ssa, source_kind),
        BuiltinCallKind::MathSin | BuiltinCallKind::MathTan => {
            sin_or_tan(kind, args, expr_map, ssa, source_kind)
        }
        BuiltinCallKind::MathSqrt => sqrt(args, expr_map, ssa, source_kind, pointer),
        BuiltinCallKind::MathLog => log(args, expr_map, ssa, source_kind, pointer),
        BuiltinCallKind::MathMax
        | BuiltinCallKind::MathMin
        | BuiltinCallKind::MathPow
        | BuiltinCallKind::MathSaturatingAdd
        | BuiltinCallKind::MathSaturatingSub
        | BuiltinCallKind::MathWrappingAdd => binary(kind, args, expr_map, ssa, source_kind),
        BuiltinCallKind::MathSign => sign(args, expr_map, ssa, source_kind, pointer),
        _ => None,
    }
}

fn abs_or_cos(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let value = emit_value_expr(args[0], expr_map, ssa);
    let (symbol, prefix, ret_ty) = abs_or_cos_abi(kind, source_kind)?;
    let result =
        emit_portable_math_runtime_call(symbol, prefix, vec![value], Vec::new(), ret_ty, ssa);
    if kind == BuiltinCallKind::MathAbs && source_kind == Some(0) && ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(result.instrs.len());
    }
    Some(result)
}

fn checked(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    pointer: String,
) -> Option<EmittedValue> {
    let [left, right] = args else {
        return None;
    };
    let ty = FixedIntegerType::from_type_token(&expr_map.get(left)?.ty)?;
    let operation = checked_operation(kind);
    let uses_count = matches!(
        kind,
        BuiltinCallKind::MathCheckedPow
            | BuiltinCallKind::MathCheckedShl
            | BuiltinCallKind::MathCheckedShr
    );
    let (suffix, extra) = match (ty.bits, ty.signed, uses_count) {
        (64, true, false) => ("i64", Vec::new()),
        (64, false, false) => ("u64", Vec::new()),
        _ => (
            "fixed",
            vec![
                ("i32".into(), i32::from(!ty.signed).to_string()),
                ("i32".into(), ty.bits.to_string()),
            ],
        ),
    };
    let operands = [left, right]
        .into_iter()
        .enumerate()
        .map(|(index, id)| {
            let value = emit_value_expr(*id, expr_map, ssa);
            coerce_numeric_scalar(
                value,
                "i64",
                !ty.signed && !(uses_count && index == 1),
                ssa,
                "checked math operand",
            )
        })
        .collect();
    Some(emit_portable_math_runtime_call(
        &format!("reml_std_math_checked_{operation}_{suffix}_v1"),
        &format!("math_checked_{operation}"),
        operands,
        extra,
        pointer,
        ssa,
    ))
}

fn try_into(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
    pointer: String,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let source_kind = source_kind.or_else(|| {
        let source = &expr_map.get(&args[0])?.ty;
        if matches!(source.as_str(), "Float32" | "f32") {
            Some(2)
        } else {
            Some(i32::from(!conversion_integer(source, ssa)?.signed))
        }
    })?;
    let target_kind = portable_math_result_kind(result_type_hint?, ssa)?;
    let suffix = ["i64", "u64", "f64"].get(source_kind as usize)?;
    let value = emit_value_expr(args[0], expr_map, ssa);
    let value = match source_kind {
        0 => coerce_numeric_scalar(value, "i64", false, ssa, "math try_into source"),
        1 => coerce_numeric_scalar(value, "i64", true, ssa, "math try_into source"),
        2 => coerce_numeric_scalar(value, "double", false, ssa, "math try_into source"),
        _ => return None,
    };
    Some(emit_portable_math_runtime_call(
        &format!("reml_std_math_try_from_{suffix}_v1"),
        "math_try_into",
        vec![value],
        vec![("i32".into(), target_kind.to_string())],
        pointer,
        ssa,
    ))
}

fn round_into(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
    pointer: String,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    if args.len() != 2 || source_kind != Some(2) {
        return None;
    }
    let target_kind = portable_math_result_kind(result_type_hint?, ssa)?;
    let value = emit_value_expr(args[0], expr_map, ssa);
    let mode = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    Some(emit_portable_math_runtime_call(
        "reml_std_math_round_into_f64_v1",
        "math_round_into",
        vec![value, mode],
        vec![("i32".into(), target_kind.to_string())],
        pointer,
        ssa,
    ))
}

fn exp(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
) -> Option<EmittedValue> {
    if args.len() != 1 || source_kind != Some(2) {
        return None;
    }
    Some(emit_portable_math_runtime_call(
        "reml_std_math_exp_f64_v1",
        "math_exp",
        vec![emit_value_expr(args[0], expr_map, ssa)],
        Vec::new(),
        "double".into(),
        ssa,
    ))
}

fn sin_or_tan(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
) -> Option<EmittedValue> {
    if args.len() != 1 || source_kind != Some(2) {
        return None;
    }
    let operation = if kind == BuiltinCallKind::MathSin {
        "sin"
    } else {
        "tan"
    };
    Some(emit_portable_math_runtime_call(
        &format!("reml_std_math_{operation}_f64_v1"),
        &format!("math_{operation}"),
        vec![emit_value_expr(args[0], expr_map, ssa)],
        Vec::new(),
        "double".into(),
        ssa,
    ))
}

fn sqrt(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
    pointer: String,
) -> Option<EmittedValue> {
    if args.len() != 1 || source_kind != Some(2) {
        return None;
    }
    Some(emit_portable_math_runtime_call(
        "reml_std_math_sqrt_f64_v1",
        "math_sqrt",
        vec![emit_value_expr(args[0], expr_map, ssa)],
        Vec::new(),
        pointer,
        ssa,
    ))
}

fn log(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
    pointer: String,
) -> Option<EmittedValue> {
    if args.len() != 2 || source_kind != Some(2) {
        return None;
    }
    Some(emit_portable_math_runtime_call(
        "reml_std_math_log_f64_v1",
        "math_log",
        args.iter()
            .map(|id| emit_value_expr(*id, expr_map, ssa))
            .collect(),
        Vec::new(),
        pointer,
        ssa,
    ))
}

fn binary(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let (operation, suffix, ret_ty) = binary_abi(kind, source_kind)?;
    if matches!(
        kind,
        BuiltinCallKind::MathSaturatingAdd
            | BuiltinCallKind::MathSaturatingSub
            | BuiltinCallKind::MathWrappingAdd
    ) {
        // 呼び出しを残すと、ループがベクトル化されないため命令へ直接下げる。
        return Some(inline_integer(
            kind,
            operation,
            suffix == "i64",
            args,
            expr_map,
            ssa,
        ));
    }
    let result = emit_portable_math_runtime_call(
        &format!("reml_std_math_{operation}_{suffix}_v1"),
        &format!("math_{operation}"),
        args.iter()
            .map(|id| emit_value_expr(*id, expr_map, ssa))
            .collect(),
        Vec::new(),
        ret_ty.into(),
        ssa,
    );
    if kind == BuiltinCallKind::MathPow && suffix != "f64" && ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(result.instrs.len());
    }
    Some(result)
}

/// `int` / `uint` の wrap と飽和の加減算。どちらも 64 ビット幅。
fn inline_integer(
    kind: BuiltinCallKind,
    operation: &str,
    signed: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let left = emit_value_expr(args[0], expr_map, ssa);
    let right = emit_value_expr(args[1], expr_map, ssa);
    let mut instrs = left.instrs;
    instrs.extend(right.instrs);
    let result = ssa.new_tmp(&format!("math_{operation}"));
    if kind == BuiltinCallKind::MathWrappingAdd {
        instrs.push(LlvmInstr::BinOp {
            result: result.clone(),
            op: "add".into(),
            ty: "i64".into(),
            lhs: left.operand,
            rhs: right.operand,
        });
    } else {
        let sign = if signed { "s" } else { "u" };
        let direction = if kind == BuiltinCallKind::MathSaturatingAdd {
            "add"
        } else {
            "sub"
        };
        let callee = format!("@llvm.{sign}{direction}.sat.i64");
        ssa.register_decl(format!("declare i64 {callee}(i64, i64)"));
        instrs.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: "i64".into(),
            callee,
            args: vec![("i64".into(), left.operand), ("i64".into(), right.operand)],
        });
    }
    EmittedValue {
        ty: "i64".into(),
        operand: result,
        instrs,
    }
}

fn sign(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    source_kind: Option<i32>,
    pointer: String,
) -> Option<EmittedValue> {
    if args.len() != 1 || !matches!(source_kind, Some(0 | 2)) {
        return None;
    }
    let suffix = if source_kind == Some(2) { "f64" } else { "i64" };
    Some(emit_portable_math_runtime_call(
        &format!("reml_std_math_sign_{suffix}_v1"),
        "math_sign",
        vec![emit_value_expr(args[0], expr_map, ssa)],
        Vec::new(),
        pointer,
        ssa,
    ))
}

pub(in crate::codegen) fn handles(kind: BuiltinCallKind) -> bool {
    matches!(
        kind,
        BuiltinCallKind::MathAbs
            | BuiltinCallKind::MathCheckedClamp
            | BuiltinCallKind::MathCheckedAdd
            | BuiltinCallKind::MathCheckedPow
            | BuiltinCallKind::MathCheckedShl
            | BuiltinCallKind::MathCheckedShr
            | BuiltinCallKind::MathCountOnes
            | BuiltinCallKind::MathTrailingZeros
            | BuiltinCallKind::MathModularMul
            | BuiltinCallKind::MathModularPow
            | BuiltinCallKind::MathDivCeil
            | BuiltinCallKind::MathLowestOneMask
            | BuiltinCallKind::MathIsSet
            | BuiltinCallKind::MathLogicalShiftRight
            | BuiltinCallKind::MathCheckedDiv
            | BuiltinCallKind::MathCheckedMul
            | BuiltinCallKind::MathCheckedSub
            | BuiltinCallKind::MathRoundInto
            | BuiltinCallKind::MathTryInto
            | BuiltinCallKind::MathCos
            | BuiltinCallKind::MathExp
            | BuiltinCallKind::MathLog
            | BuiltinCallKind::MathMax
            | BuiltinCallKind::MathMin
            | BuiltinCallKind::MathPow
            | BuiltinCallKind::MathSaturatingAdd
            | BuiltinCallKind::MathSaturatingSub
            | BuiltinCallKind::MathSign
            | BuiltinCallKind::MathSin
            | BuiltinCallKind::MathSqrt
            | BuiltinCallKind::MathTan
            | BuiltinCallKind::MathWrappingAdd
    )
}

fn abs_or_cos_abi(
    kind: BuiltinCallKind,
    source_kind: Option<i32>,
) -> Option<(&'static str, &'static str, String)> {
    match (kind, source_kind) {
        (BuiltinCallKind::MathAbs, Some(0)) => {
            Some(("reml_std_math_abs_i64_v1", "math_abs", "i64".into()))
        }
        (BuiltinCallKind::MathAbs, Some(2)) => {
            Some(("reml_std_math_abs_f64_v1", "math_abs", "double".into()))
        }
        (BuiltinCallKind::MathCos, Some(2)) => {
            Some(("reml_std_math_cos_f64_v1", "math_cos", "double".into()))
        }
        _ => None,
    }
}

fn checked_operation(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::MathCheckedAdd => "add",
        BuiltinCallKind::MathCheckedPow => "pow",
        BuiltinCallKind::MathCheckedShl => "shl",
        BuiltinCallKind::MathCheckedShr => "shr",
        BuiltinCallKind::MathCheckedDiv => "div",
        BuiltinCallKind::MathCheckedMul => "mul",
        BuiltinCallKind::MathCheckedSub => "sub",
        _ => unreachable!(),
    }
}

fn binary_abi(
    kind: BuiltinCallKind,
    source_kind: Option<i32>,
) -> Option<(&'static str, &'static str, &'static str)> {
    let operation = match kind {
        BuiltinCallKind::MathMax => "max",
        BuiltinCallKind::MathMin => "min",
        BuiltinCallKind::MathPow => "pow",
        BuiltinCallKind::MathSaturatingAdd => "saturating_add",
        BuiltinCallKind::MathSaturatingSub => "saturating_sub",
        BuiltinCallKind::MathWrappingAdd => "wrapping_add",
        _ => unreachable!(),
    };
    if matches!(
        kind,
        BuiltinCallKind::MathSaturatingAdd
            | BuiltinCallKind::MathSaturatingSub
            | BuiltinCallKind::MathWrappingAdd
    ) && !matches!(source_kind, Some(0 | 1))
    {
        return None;
    }
    let (suffix, ret_ty) = match source_kind? {
        0 => ("i64", "i64"),
        1 => ("u64", "i64"),
        2 => ("f64", "double"),
        _ => return None,
    };
    Some((operation, suffix, ret_ty))
}
