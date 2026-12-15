//! Portable Float operations and statistics over MIR iterators.
use super::super::{iteration::IterVisit, *};
use reml_analysis_model::fixed_integer_semantics::{
    div_ceil, evaluate_in_range, evaluate_with_count, modular_mul, modular_pow, ArithmeticError,
    FixedIntegerOperator, FixedIntegerType, IntegerCountOperation,
};
use reml_contracts::float_math::{self, ClampError, MomentsError};
use std::ops::ControlFlow;

pub(in crate::eval) fn call(
    machine: &mut Machine<'_>,
    function: usize,
    expr: &MirWireExpr,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    match (name, args.as_slice()) {
        ("std.math.min" | "std.math.max", [left, right]) => {
            let order = match (left, right) {
                (MirValue::Int(a), MirValue::Int(b)) => a.cmp(b),
                (MirValue::UInt(a), MirValue::UInt(b)) => a.cmp(b),
                (MirValue::Float(a), MirValue::Float(b)) => a.total_cmp(b),
                _ => return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires matching numeric types"),
                )),
            };
            let use_right = if name == "std.math.min" { order.is_gt() } else { order.is_lt() };
            Ok(if use_right { right.clone() } else { left.clone() })
        }
        ("std.math.div_ceil", [MirValue::Int(left), MirValue::Int(right)]) => {
            match div_ceil(*left as i64, *right as i64) {
                Ok(value) => Ok(MirValue::Int(i128::from(value))),
                Err(error) => Machine::value_from_flow(
                    machine.panicked(function, expr.id, error.diagnostic_message().into()),
                ),
            }
        }
        ("std.math.is_finite", [MirValue::Float(value)]) => Ok(MirValue::Bool(value.is_finite())),
        ("std.math.abs", [MirValue::Float(value)]) => Ok(MirValue::Float(value.abs())),
        ("std.math.abs", [MirValue::Int(value)]) => {
            match i64::try_from(*value).ok().and_then(i64::checked_abs) {
                Some(magnitude) => Ok(MirValue::Int(i128::from(magnitude))),
                None => Machine::value_from_flow(machine.panicked(
                    function,
                    expr.id,
                    ArithmeticError::Overflow.diagnostic_message().into(),
                )),
            }
        }
        ("std.math.sin", [MirValue::Float(value)]) => Ok(MirValue::Float(float_math::sin(*value))),
        ("std.math.cos", [MirValue::Float(value)]) => Ok(MirValue::Float(float_math::cos(*value))),
        ("std.math.sqrt", [MirValue::Float(value)]) => {
            machine.allocate(match float_math::checked_sqrt(*value) {
                Ok(root) => adt("Ok", vec![MirValue::Float(root)]),
                Err(error) => adt("Err", vec![adt(error.constructor(), Vec::new())]),
            })
        }
        ("std.math.bits.count_ones", [value])
        | ("std.math.bits.trailing_zeros", [value])
        | ("std.math.bits.lowest_one_mask", [value])
        | ("std.math.bits.is_set", [value, MirValue::Int(_)]) => {
            let ty = match &expr.kind {
                MirWireExprKind::Call { args, .. } if !args.is_empty() => {
                    FixedIntegerType::from_type_token(&machine.expr(function, args[0])?.ty)
                }
                _ => None,
            };
            let (Some(ty), Some(value)) = (ty, integer(value)) else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires a fixed-width integer argument"),
                ));
            };
            if let [_, MirValue::Int(index)] = args.as_slice() {
                evaluate_with_count(IntegerCountOperation::LogicalShiftRight, ty, value, *index)
                    .map(|shifted| MirValue::Bool(shifted & 1 != 0))
                    .map_err(|error| {
                        at_expr(
                            &machine.program.functions[function].wire.name,
                            expr,
                            "execution.program.panic",
                            error.diagnostic_message(),
                        )
                    })
            } else if name == "std.math.bits.lowest_one_mask" {
                let lowest = value & value.wrapping_neg();
                if ty.signed {
                    let sign_bit = 1_i128 << (ty.bits - 1);
                    Ok(MirValue::Int((lowest ^ sign_bit) - sign_bit))
                } else {
                    Ok(MirValue::UInt(lowest as u128))
                }
            } else if name == "std.math.bits.trailing_zeros" {
                let zeros = (value as u64).trailing_zeros().min(u32::from(ty.bits));
                Ok(MirValue::Int(i128::from(zeros)))
            } else {
                let mask = (1_u128 << ty.bits) - 1;
                Ok(MirValue::Int(i128::from(((value as u128) & mask).count_ones())))
            }
        }
        ("std.math.modular.mul" | "std.math.modular.pow", [left, right, modulus]) => {
            let as_u64 = |value| integer(value).and_then(|integer| u64::try_from(integer).ok());
            let (Some(left), Some(right), Some(modulus)) =
                (as_u64(left), as_u64(right), as_u64(modulus))
            else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "modular arithmetic requires three u64 arguments",
                ));
            };
            let result = if name == "std.math.modular.mul" {
                modular_mul(left, right, modulus)
            } else {
                modular_pow(left, right, modulus)
            };
            match result {
                Ok(value) => Ok(MirValue::UInt(u128::from(value))),
                Err(error) => Machine::value_from_flow(
                    machine.panicked(function, expr.id, error.diagnostic_message().into()),
                ),
            }
        }
        ("std.math.bits.logical_shift_right", [value, MirValue::Int(count)]) => {
            binary("lshr", value.clone(), MirValue::Int(*count), &expr.ty).map_err(|message| {
                at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.program.panic",
                    message,
                )
            })
        }
        ("std.math.round_to", [MirValue::Float(value), MirValue::Int(places)]) => {
            Ok(MirValue::Float(float_math::round_to(*value, *places)))
        }
        ("std.math.truncate_to", [MirValue::Float(value), MirValue::Int(places)]) => {
            Ok(MirValue::Float(float_math::truncate_to(*value, *places)))
        }
        ("std.math.round_to" | "std.math.truncate_to", _) => Err(at_expr(
            &machine.program.functions[function].wire.name,
            expr,
            "execution.program.panic",
            "numeric precision argument mismatch",
        )),
        (
            "std.math.clamp" | "std.math.checked.clamp",
            [MirValue::Float(value), MirValue::Float(min), MirValue::Float(max)],
        ) => {
            let result = float_math::checked_clamp(*value, *min, *max);
            if name == "std.math.clamp" {
                return result.map(MirValue::Float).map_err(|error| {
                    at_expr(
                        &machine.program.functions[function].wire.name,
                        expr,
                        "execution.program.panic",
                        error.message(),
                    )
                });
            }
            machine.allocate(match result {
                Ok(value) => adt("Ok", vec![MirValue::Float(value)]),
                Err(error) => {
                    let kind = match error {
                        ClampError::ReversedBounds => "ClampError::ReversedBounds",
                        ClampError::NaNBound => "ClampError::NaNBound",
                    };
                    adt("Err", vec![adt(kind, Vec::new())])
                }
            })
        }
        (
            "std.math.checked.add"
            | "std.math.checked.sub"
            | "std.math.checked.mul"
            | "std.math.checked.div"
            | "std.math.checked.pow"
            | "std.math.checked.shl"
            | "std.math.checked.shr",
            [left, right],
        ) => {
            let integer_type = expr
                .ty
                .strip_prefix("Result<")
                .and_then(|ty| ty.split_once(','))
                .and_then(|(ty, _)| FixedIntegerType::from_type_token(ty));
            let (Some(ty), Some(left), Some(right)) = (integer_type, integer(left), integer(right))
            else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires fixed-width integer operands and Result"),
                ));
            };
            let evaluated = match name {
                "std.math.checked.add" => {
                    evaluate_in_range(FixedIntegerOperator::Add, ty, left, right)
                }
                "std.math.checked.sub" => {
                    evaluate_in_range(FixedIntegerOperator::Subtract, ty, left, right)
                }
                "std.math.checked.mul" => {
                    evaluate_in_range(FixedIntegerOperator::Multiply, ty, left, right)
                }
                "std.math.checked.div" => {
                    evaluate_in_range(FixedIntegerOperator::Divide, ty, left, right)
                }
                "std.math.checked.pow" => {
                    evaluate_with_count(IntegerCountOperation::Power, ty, left, right)
                }
                "std.math.checked.shl" => {
                    evaluate_with_count(IntegerCountOperation::ShiftLeft, ty, left, right)
                }
                "std.math.checked.shr" => {
                    evaluate_with_count(IntegerCountOperation::ShiftRight, ty, left, right)
                }
                _ => unreachable!("operation was matched"),
            };
            let result = match evaluated {
                Ok(value) if ty.signed => adt("Ok", vec![MirValue::Int(value)]),
                Ok(value) => adt("Ok", vec![MirValue::UInt(value as u128)]),
                Err(error) => adt("Err", vec![adt(error.constructor(), Vec::new())]),
            };
            machine.allocate(result)
        }
        ("std.math.convert.try_into", [value]) => {
            use reml_mir::c_scalar::{CIntegerDataModel, CIntegerType};

            let target = expr
                .ty
                .strip_prefix("Result<")
                .and_then(|ty| ty.split_once(','))
                .and_then(|(ty, _)| {
                    FixedIntegerType::from_type_token(ty).or_else(|| {
                        let c_type = CIntegerType::from_mir_token(ty.trim())?;
                        Some(CIntegerDataModel::native()?.integer(c_type))
                    })
                });
            let (Some((target, (min, max))), Some(value)) = (
                target.and_then(|target| target.bounds().map(|bounds| (target, bounds))),
                integer(value),
            )
            else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.operation_unsupported",
                    format!("MIR engine does not implement this conversion: {}", expr.ty),
                ));
            };
            let result = if !(min..=max).contains(&value) {
                adt(
                    "Err",
                    vec![adt("NumericConversionError::OutOfRange", Vec::new())],
                )
            } else {
                let value = if target.signed {
                    MirValue::Int(value)
                } else {
                    MirValue::UInt(value as u128)
                };
                adt("Ok", vec![value])
            };
            machine.allocate(result)
        }
        (
            "std.math.z_score",
            [MirValue::Float(value), MirValue::Float(mean), MirValue::Float(stddev)],
        ) => {
            let score = float_math::z_score(*value, *mean, *stddev).map(MirValue::Float);
            machine.allocate(mir_option(score))
        }
        ("std.math.mean" | "std.math.variance", [MirValue::Iter(iter)]) => {
            let mean = name == "std.math.mean";
            machine.drain_iter(
                function,
                expr,
                iter,
                Ok(float_math::Moments::default()),
                |_, moments, value| {
                    let result = moments.and_then(|mut accumulator| {
                        let MirValue::Float(value) = value else {
                            return Err(MomentsError::InvalidParameter);
                        };
                        accumulator.push(value)?;
                        Ok(accumulator)
                    });
                    IterVisit::Complete(Ok(if result.is_ok() {
                        ControlFlow::Continue(result)
                    } else {
                        ControlFlow::Break(result)
                    }))
                },
                move |machine, output| {
                    let result = output.and_then(|moments| {
                        if mean {
                            moments.mean()
                        } else {
                            moments.variance()
                        }
                    });
                    machine.allocate(match result {
                        Ok(value) => adt("Ok", vec![MirValue::Float(value)]),
                        Err(error) => statistics_failure(
                            match error {
                                MomentsError::InsufficientData => "InsufficientData",
                                MomentsError::InvalidParameter => "InvalidParameter",
                                MomentsError::NonFiniteInput => "NonFiniteInput",
                                MomentsError::NumericalInstability => "NumericalInstability",
                            },
                            error.message(),
                        ),
                    })
                },
            )
        }
        ("std.math.quantiles", [MirValue::Iter(iter), MirValue::Array(points)]) => {
            let points = points.clone();
            machine.evaluate_iter(function, expr, iter, move |machine, samples| {
                machine.allocate(quantiles(samples, points))
            })
        }
        ("std.math.correlation", [MirValue::Iter(left), MirValue::Iter(right)]) => {
            let right = right.clone();
            let right_expr = expr.clone();
            machine.evaluate_iter(function, expr, left, move |machine, left| {
                machine.evaluate_iter(function, &right_expr, &right, move |machine, right| {
                    machine.allocate(correlation(left, right))
                })
            })
        }
        _ => Err(at_expr(
            &machine.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )),
    }
}

fn statistics_failure(kind: &str, message: &str) -> MirValue {
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            (
                "kind".into(),
                adt(&format!("StatisticsErrorKind::{kind}"), Vec::new()),
            ),
            ("message".into(), MirValue::String(message.into())),
        ]))],
    )
}

fn quantiles(samples: Vec<MirValue>, points: Vec<MirValue>) -> MirValue {
    if samples.is_empty() {
        return statistics_failure("InsufficientData", "quantiles requires at least one sample");
    }
    let mut values = Vec::with_capacity(samples.len());
    for sample in samples {
        match sample {
            MirValue::Float(value) if value.is_finite() => values.push(value),
            MirValue::Float(_) => {
                return statistics_failure("NonFiniteInput", "quantiles input must be finite")
            }
            _ => return statistics_failure("InvalidParameter", "expected a Float sample"),
        }
    }
    if points.is_empty() {
        return statistics_failure(
            "InvalidParameter",
            "quantiles requires at least one percentile point",
        );
    }
    let mut probabilities = Vec::with_capacity(points.len());
    for point in points {
        match point {
            MirValue::Float(value) if float_math::is_quantile_probability(value) => {
                probabilities.push(value)
            }
            _ => {
                return statistics_failure(
                    "InvalidParameter",
                    "percentile point must be finite and within [0, 1]",
                )
            }
        }
    }
    values.sort_by(f64::total_cmp);
    probabilities.sort_by(f64::total_cmp);
    probabilities.dedup();
    let entries = probabilities
        .into_iter()
        .map(|point| {
            (
                MirValue::Float(point),
                MirValue::Float(float_math::sorted_linear_quantile(&values, point)),
            )
        })
        .collect();
    adt("Ok", vec![MirValue::Map(entries)])
}

fn correlation(left: Vec<MirValue>, right: Vec<MirValue>) -> MirValue {
    let equal_lengths = left.len() == right.len();
    let mut pairs = Vec::with_capacity(left.len().min(right.len()));
    for (x, y) in left.into_iter().zip(right) {
        match (x, y) {
            (MirValue::Float(x), MirValue::Float(y)) if x.is_finite() && y.is_finite() => {
                pairs.push((x, y))
            }
            (MirValue::Float(_), MirValue::Float(_)) => {
                return statistics_failure("NonFiniteInput", "correlation input must be finite")
            }
            _ => return statistics_failure("InvalidParameter", "expected a Float sample"),
        }
    }
    if !equal_lengths {
        return statistics_failure(
            "LengthMismatch",
            "correlation requires iterators with equal length",
        );
    }
    match float_math::pearson(&pairs) {
        Ok(value) => adt("Ok", vec![MirValue::Float(value)]),
        Err(float_math::PearsonError::InsufficientData) => statistics_failure(
            "InsufficientData",
            "correlation requires at least two pairs",
        ),
        Err(float_math::PearsonError::ZeroVariance) => statistics_failure(
            "ZeroVariance",
            "correlation requires both sequences to vary",
        ),
        Err(float_math::PearsonError::NumericalInstability) => statistics_failure(
            "NumericalInstability",
            "correlation could not produce a finite coefficient",
        ),
    }
}

fn integer(value: &MirValue) -> Option<i128> {
    match value {
        MirValue::Int(value) => Some(*value),
        MirValue::UInt(value) => i128::try_from(*value).ok(),
        _ => None,
    }
}
