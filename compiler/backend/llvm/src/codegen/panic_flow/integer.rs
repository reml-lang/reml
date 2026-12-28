//! Emits native fixed-width arithmetic with a branch to normal panic cleanup on failure.

use super::*;

enum Failure {
    Overflow,
    DivisionByZero,
    Division { zero: String },
}

pub(super) fn lower(
    label: &str,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
) -> Option<OperandBlockLowering> {
    let MirExprKind::Binary {
        operator,
        left,
        right,
    } = &expr.kind
    else {
        return None;
    };
    let fixed = FixedIntegerType::from_type_token(&expr.ty)?;
    let ty = format!("i{}", fixed.bits);
    let (left_ty, lhs) = ssa.evaluated_operands.get(left)?;
    let (right_ty, rhs) = ssa.evaluated_operands.get(right)?;
    if left_ty != &ty || right_ty != &ty {
        return None;
    }
    let (lhs, rhs) = (lhs.clone(), rhs.clone());
    let sign = if fixed.signed { 's' } else { 'u' };
    let result = ssa.new_tmp("checked_int");
    let mut check = Vec::new();
    let mut success = Vec::new();
    let failure = match operator.as_str() {
        "+" if ssa.unchecked_increments.contains(&expr.id) => {
            let flag = if fixed.signed { "nsw" } else { "nuw" };
            success.push(LlvmInstr::BinOp {
                result: result.clone(),
                op: format!("add {flag}"),
                ty: ty.clone(),
                lhs,
                rhs,
            });
            None
        }
        "+" | "-" | "*" => {
            let op = match operator.as_str() {
                "+" => "add",
                "-" => "sub",
                _ => "mul",
            };
            let pair = ssa.new_tmp("integer_with_overflow");
            let overflow = ssa.new_tmp("integer_overflow");
            let aggregate_ty = format!("{{ {ty}, i1 }}");
            let callee = format!("@llvm.{sign}{op}.with.overflow.{ty}");
            ssa.register_decl(format!("declare {aggregate_ty} {callee}({ty}, {ty})"));
            check.extend([
                LlvmInstr::Call {
                    result: Some(pair.clone()),
                    ret_ty: aggregate_ty.clone(),
                    callee,
                    args: vec![(ty.clone(), lhs), (ty.clone(), rhs)],
                },
                LlvmInstr::ExtractValue {
                    result: overflow.clone(),
                    aggregate_ty: aggregate_ty.clone(),
                    aggregate: pair.clone(),
                    index: 1,
                },
            ]);
            success.push(LlvmInstr::ExtractValue {
                result: result.clone(),
                aggregate_ty,
                aggregate: pair,
                index: 0,
            });
            Some((overflow, Failure::Overflow))
        }
        "/" | "%" => {
            let divide = operator == "/";
            let mut divisor = rhs.clone();
            let (minimum, maximum) = fixed.bounds()?;
            let safe_constant = rhs.parse::<i128>().is_ok_and(|rhs| {
                (minimum..=maximum).contains(&rhs) && rhs != 0 && (!fixed.signed || rhs != -1)
            });
            let failure = if safe_constant {
                None
            } else {
                let zero = equal(&ty, &rhs, "0", &mut check, ssa);
                Some(if fixed.signed && divide {
                    let invalid =
                        signed_division_failure(&ty, &lhs, &rhs, minimum, &zero, &mut check, ssa);
                    (invalid, Failure::Division { zero })
                } else {
                    if fixed.signed {
                        let minus_one = equal(&ty, &rhs, "-1", &mut check, ssa);
                        // LLVM srem is undefined for MIN % -1. In Reml the result is zero.
                        divisor = ssa.new_tmp("remainder_divisor");
                        success.push(LlvmInstr::Select {
                            result: divisor.clone(),
                            cond: minus_one,
                            ty: ty.clone(),
                            then_val: "1".into(),
                            else_val: rhs,
                        });
                    }
                    (zero, Failure::DivisionByZero)
                })
            };
            success.push(LlvmInstr::BinOp {
                result: result.clone(),
                op: format!("{sign}{}", if divide { "div" } else { "rem" }),
                ty: ty.clone(),
                lhs,
                rhs: divisor,
            });
            failure
        }
        _ => return None,
    };

    let Some((invalid, failure)) = failure else {
        let blocks = vec![branch(label.into(), success, next_label.into())];
        return Some((summary(&blocks), blocks, Some((result, ty)), false));
    };
    let ok = format!("{label}.integer_ok");
    let failed = format!("{label}.integer_panic");
    let mut blocks = vec![LlvmBlock {
        label: label.into(),
        instrs: check,
        terminator: LlvmTerminator::BrCond {
            cond: invalid,
            then_bb: failed.clone(),
            else_bb: ok.clone(),
        }
        .with_debug_expr_id(expr.id),
    }];
    let raise = failure.raise(ssa);
    let mut cleanup = propagate(failed, expr_map, ssa);
    cleanup[0].instrs.splice(..0, raise);
    blocks.extend(cleanup);
    blocks.push(branch(ok, success, next_label.into()));
    Some((summary(&blocks), blocks, Some((result, ty)), false))
}

fn signed_division_failure(
    ty: &str,
    lhs: &str,
    rhs: &str,
    minimum: i128,
    zero: &str,
    check: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let minus_one = equal(ty, rhs, "-1", check, ssa);
    let is_min = equal(ty, lhs, &minimum.to_string(), check, ssa);
    let overflow = ssa.new_tmp("division_overflow");
    let invalid = ssa.new_tmp("invalid_division");
    check.extend([
        LlvmInstr::And {
            result: overflow.clone(),
            lhs: is_min,
            rhs: minus_one,
        },
        LlvmInstr::Or {
            result: invalid.clone(),
            lhs: zero.into(),
            rhs: overflow,
        },
    ]);
    invalid
}

fn equal(
    ty: &str,
    value: &str,
    constant: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let result = ssa.new_tmp("integer_eq");
    instrs.push(LlvmInstr::Icmp {
        result: result.clone(),
        pred: "eq".into(),
        ty: ty.into(),
        lhs: value.into(),
        rhs: constant.into(),
    });
    result
}

impl Failure {
    fn raise(self, ssa: &mut LlvmBuilder) -> Vec<LlvmInstr> {
        let mut instrs = Vec::new();
        let (data, len) = match self {
            Self::Overflow => ssa.intern_string_literal("integer overflow"),
            Self::DivisionByZero => ssa.intern_string_literal("division by zero"),
            Self::Division { zero } => {
                let (zero_data, zero_len) = ssa.intern_string_literal("division by zero");
                let (overflow_data, overflow_len) = ssa.intern_string_literal("integer overflow");
                let data = ssa.new_tmp("integer_panic_data");
                let len = ssa.new_tmp("integer_panic_len");
                instrs.extend([
                    LlvmInstr::Select {
                        result: data.clone(),
                        cond: zero.clone(),
                        ty: ssa.pointer_type(),
                        then_val: zero_data,
                        else_val: overflow_data,
                    },
                    LlvmInstr::Select {
                        result: len.clone(),
                        cond: zero,
                        ty: "i64".into(),
                        then_val: zero_len.to_string(),
                        else_val: overflow_len.to_string(),
                    },
                ]);
                instrs.push(raise_message(data, len, ssa));
                return instrs;
            }
        };
        instrs.push(raise_message(data, len.to_string(), ssa));
        instrs
    }
}
