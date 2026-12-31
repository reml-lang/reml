//! Portable Float operations and statistics over MIR iterators.
use super::super::{iteration::IterVisit, *};
use reml_analysis_model::fixed_integer_semantics::{
    div_ceil, evaluate_in_range, evaluate_with_count, integer_pow, modular_mul, modular_pow,
    ArithmeticError, FixedIntegerOperator, FixedIntegerType, IntegerCountOperation,
};
use reml_contracts::float_math::{
    self,
    scalar::Output,
    series::{self, Bucket, BucketCount, HistogramCounter, LinearRegression, SeriesError},
    ClampError, MomentsError,
};
use std::ops::ControlFlow;

/// `float` だけを受け取る関数を、ランタイムと共有する計算で評価する。
pub(in crate::eval) fn call_scalar(
    machine: &mut Machine<'_>,
    function: usize,
    expr: &MirWireExpr,
    name: &str,
    args: &[MirValue],
) -> Result<MirValue, MirDiagnostic> {
    let floats = args
        .iter()
        .map(|value| match value {
            MirValue::Float(value) => Some(*value),
            _ => None,
        })
        .collect::<Option<Vec<_>>>();
    let operation = float_math::scalar::Operation::from_path(name);
    match operation
        .zip(floats)
        .and_then(|(operation, args)| operation.evaluate(&args))
    {
        Some(Output::Single(value)) => Ok(MirValue::Float(value)),
        Some(Output::Pair(first, second)) => machine.allocate(MirValue::Tuple(vec![
            MirValue::Float(first),
            MirValue::Float(second),
        ])),
        None => Err(at_expr(
            &machine.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} requires float arguments"),
        )),
    }
}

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
        ("std.math.tan", [MirValue::Float(value)]) => Ok(MirValue::Float(float_math::tan(*value))),
        ("std.math.exp", [MirValue::Float(value)]) => Ok(MirValue::Float(float_math::exp(*value))),
        ("std.math.pow", [MirValue::Float(base), MirValue::Float(exponent)]) => {
            Ok(MirValue::Float(float_math::pow(*base, *exponent)))
        }
        ("std.math.pow", [base, exponent]) => {
            let signed = matches!(base, MirValue::Int(_));
            let ty = FixedIntegerType { bits: 64, signed };
            let (Some(base), Some(exponent)) = (integer(base), integer(exponent)) else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires matching numeric types"),
                ));
            };
            match integer_pow(ty, base, exponent) {
                Ok(value) if signed => Ok(MirValue::Int(value)),
                Ok(value) => Ok(MirValue::UInt(value as u128)),
                Err(error) => Machine::value_from_flow(machine.panicked(
                    function,
                    expr.id,
                    error.diagnostic_message().into(),
                )),
            }
        }
        ("std.math.sign", [value @ (MirValue::Int(_) | MirValue::Float(_))]) => {
            let order = match value {
                MirValue::Float(value) => value.total_cmp(&0.0),
                MirValue::Int(value) => value.cmp(&0),
                _ => unreachable!(),
            };
            Ok(ordering_value(order))
        }
        (
            "base.intrinsics.saturating.add" | "base.intrinsics.saturating.sub" | "base.intrinsics.wrapping.add",
            [MirValue::Int(left), MirValue::Int(right)],
        ) => {
            let (left, right) = (*left as i64, *right as i64);
            Ok(MirValue::Int(i128::from(match name {
                "base.intrinsics.saturating.add" => left.saturating_add(right),
                "base.intrinsics.saturating.sub" => left.saturating_sub(right),
                _ => left.wrapping_add(right),
            })))
        }
        (
            "base.intrinsics.saturating.add" | "base.intrinsics.saturating.sub" | "base.intrinsics.wrapping.add",
            [MirValue::UInt(left), MirValue::UInt(right)],
        ) => {
            let (left, right) = (*left as u64, *right as u64);
            Ok(MirValue::UInt(u128::from(match name {
                "base.intrinsics.saturating.add" => left.saturating_add(right),
                "base.intrinsics.saturating.sub" => left.saturating_sub(right),
                _ => left.wrapping_add(right),
            })))
        }
        ("std.math.sqrt" | "std.math.log", [MirValue::Float(value), base @ ..]) => {
            let result = match base {
                [MirValue::Float(base)] => float_math::checked_log(*value, *base),
                _ => float_math::checked_sqrt(*value),
            };
            machine.allocate(match result {
                Ok(root) => adt("Ok", vec![MirValue::Float(root)]),
                Err(error) => adt("Err", vec![adt(error.constructor(), Vec::new())]),
            })
        }
        ("base.intrinsics.bits.count_ones", [value])
        | ("base.intrinsics.bits.trailing_zeros", [value])
        | ("base.intrinsics.bits.lowest_one_mask", [value])
        | ("base.intrinsics.bits.is_set", [value, MirValue::Int(_)]) => {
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
            } else if name == "base.intrinsics.bits.lowest_one_mask" {
                let lowest = value & value.wrapping_neg();
                if ty.signed {
                    let sign_bit = 1_i128 << (ty.bits - 1);
                    Ok(MirValue::Int((lowest ^ sign_bit) - sign_bit))
                } else {
                    Ok(MirValue::UInt(lowest as u128))
                }
            } else if name == "base.intrinsics.bits.trailing_zeros" {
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
        ("base.intrinsics.bits.logical_shift_right", [value, MirValue::Int(count)]) => {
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
            "std.math.clamp" | "std.math.checked_clamp",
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
            "base.intrinsics.checked.add"
            | "base.intrinsics.checked.sub"
            | "base.intrinsics.checked.mul"
            | "base.intrinsics.checked.div"
            | "base.intrinsics.checked.pow"
            | "base.intrinsics.checked.shl"
            | "base.intrinsics.checked.shr",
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
                "base.intrinsics.checked.add" => {
                    evaluate_in_range(FixedIntegerOperator::Add, ty, left, right)
                }
                "base.intrinsics.checked.sub" => {
                    evaluate_in_range(FixedIntegerOperator::Subtract, ty, left, right)
                }
                "base.intrinsics.checked.mul" => {
                    evaluate_in_range(FixedIntegerOperator::Multiply, ty, left, right)
                }
                "base.intrinsics.checked.div" => {
                    evaluate_in_range(FixedIntegerOperator::Divide, ty, left, right)
                }
                "base.intrinsics.checked.pow" => {
                    evaluate_with_count(IntegerCountOperation::Power, ty, left, right)
                }
                "base.intrinsics.checked.shl" => {
                    evaluate_with_count(IntegerCountOperation::ShiftLeft, ty, left, right)
                }
                "base.intrinsics.checked.shr" => {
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
        (
            "base.intrinsics.convert.round_into",
            [MirValue::Float(value), MirValue::Constructor { name: mode, .. }],
        ) => {
            let mode = float_math::RoundingMode::ALL
                .into_iter()
                .find(|candidate| candidate.constructor() == mir_constructor_leaf(mode));
            let bounds = conversion_target(&expr.ty).and_then(FixedIntegerType::bounds);
            let (Some(mode), Some((min, max))) = (mode, bounds) else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.operation_unsupported",
                    format!("MIR engine does not implement this conversion: {}", expr.ty),
                ));
            };
            // 範囲外の値は、`i128` への変換が両端へ丸めても範囲外のまま残る。
            let rounded = mode.round(*value) as i128;
            let result = if !value.is_finite() {
                adt(
                    "Err",
                    vec![adt("NumericConversionError::NonFinite", Vec::new())],
                )
            } else if !(min..=max).contains(&rounded) {
                adt(
                    "Err",
                    vec![adt("NumericConversionError::OutOfRange", Vec::new())],
                )
            } else if min < 0 {
                adt("Ok", vec![MirValue::Int(rounded)])
            } else {
                adt("Ok", vec![MirValue::UInt(rounded as u128)])
            };
            machine.allocate(result)
        }
        ("base.intrinsics.convert.try_into", [value]) => {
            let target = conversion_target(&expr.ty);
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
        ("std.math.percentile", [MirValue::Iter(iter), MirValue::Float(percentile)]) => {
            let percentile = *percentile;
            machine.evaluate_iter(function, expr, iter, move |machine, samples| {
                let samples = samples
                    .iter()
                    .filter_map(|sample| match sample {
                        MirValue::Float(value) => Some(*value),
                        _ => None,
                    })
                    .collect();
                let value = series::percentile(samples, percentile).map(MirValue::Float);
                machine.allocate(mir_option(value))
            })
        }
        ("std.math.rolling_average", [MirValue::Int(window), MirValue::Iter(iter)]) => {
            let window = usize::try_from(*window).unwrap_or(0);
            let iter = match RollingAverage::new(window) {
                Some(average) => {
                    let mut iter = iter.clone();
                    iter.stages.push(IterStage::RollingAverage(average));
                    iter
                }
                None => IterValue::from_values(Vec::new()),
            };
            machine.allocate(MirValue::Iter(iter))
        }
        ("std.math.linear_regression", [MirValue::Iter(iter)]) => machine.drain_iter(
            function,
            expr,
            iter,
            Ok(LinearRegression::default()),
            |_, state, point| {
                let result = state.and_then(|mut regression| match point {
                    MirValue::Tuple(point) => match point.as_slice() {
                        [MirValue::Float(x), MirValue::Float(y)] => {
                            regression.push(*x, *y).map(|()| regression)
                        }
                        _ => unreachable!("型検査済みの点は2つの Float を持つ"),
                    },
                    _ => unreachable!("型検査済みの点はタプルである"),
                });
                IterVisit::Complete(Ok(if result.is_ok() {
                    ControlFlow::Continue(result)
                } else {
                    ControlFlow::Break(result)
                }))
            },
            |machine, output| {
                machine.allocate(match output.and_then(|regression| regression.finish()) {
                    Ok(model) => adt(
                        "Ok",
                        vec![MirValue::Record(BTreeMap::from([
                            ("slope".into(), MirValue::Float(model.slope)),
                            ("intercept".into(), MirValue::Float(model.intercept)),
                            ("r_squared".into(), MirValue::Float(model.r_squared)),
                        ]))],
                    ),
                    Err(error) => series_failure(&error),
                })
            },
        ),
        ("std.math.histogram", [MirValue::Iter(iter), MirValue::Array(buckets)]) => {
            let Some(buckets) = histogram_buckets(buckets.to_vec()) else {
                return Err(at_expr(
                    &machine.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires HistogramBucket records"),
                ));
            };
            machine.evaluate_iter(function, expr, iter, move |machine, samples| {
                let states = HistogramCounter::new(buckets).and_then(|mut counter| {
                    for sample in samples {
                        if let MirValue::Float(value) = sample {
                            counter.push(value)?;
                        }
                    }
                    counter.finish()
                });
                machine.allocate(match states {
                    Ok(states) => histogram_states(states),
                    Err(error) => histogram_failure(&error),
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

/// `Result<U, ...>` の `U` を、固定幅の整数として読む。
fn conversion_target(result: &str) -> Option<FixedIntegerType> {
    use reml_mir::c_scalar::{CIntegerDataModel, CIntegerType};

    let (ty, _) = result.strip_prefix("Result<")?.split_once(',')?;
    FixedIntegerType::from_type_token(ty).or_else(|| {
        let c_type = CIntegerType::from_mir_token(ty.trim())?;
        Some(CIntegerDataModel::native()?.integer(c_type))
    })
}

fn series_failure(error: &SeriesError) -> MirValue {
    statistics_failure(error.kind.constructor(), &error.message)
}

fn histogram_buckets(buckets: Vec<MirValue>) -> Option<Vec<Bucket>> {
    buckets
        .into_iter()
        .map(|bucket| {
            let MirValue::Record(fields) = bucket else {
                return None;
            };
            match (fields.get("label"), fields.get("min"), fields.get("max")) {
                (
                    Some(MirValue::String(label)),
                    Some(MirValue::Float(min)),
                    Some(MirValue::Float(max)),
                ) => Some(Bucket {
                    label: label.to_string(),
                    min: *min,
                    max: *max,
                }),
                _ => None,
            }
        })
        .collect()
}

fn histogram_states(states: Vec<BucketCount>) -> MirValue {
    let states = states
        .into_iter()
        .map(|BucketCount { bucket, count, sum }| {
            let bucket = MirValue::Record(BTreeMap::from([
                ("label".into(), MirValue::String(bucket.label.into())),
                ("min".into(), MirValue::Float(bucket.min)),
                ("max".into(), MirValue::Float(bucket.max)),
            ]));
            MirValue::Record(BTreeMap::from([
                ("bucket".into(), bucket),
                ("count".into(), MirValue::UInt(count.into())),
                ("sum".into(), mir_option(sum.map(MirValue::Float))),
            ]))
        })
        .collect();
    adt("Ok", vec![MirValue::Array(states)])
}

fn histogram_failure(error: &SeriesError) -> MirValue {
    let details = error.diagnostic();
    let map = |entries: serde_json::Map<String, serde_json::Value>| {
        MirValue::Map(
            entries
                .into_iter()
                .map(|(key, value)| (MirValue::String(key.into()), mir_json_from_serde(value)))
                .collect(),
        )
    };
    let mut diagnostic = mir_diagnostic_from_string(details.message);
    if let MirValue::Record(fields) = &mut diagnostic {
        let code = MirValue::String(details.code.into());
        fields.insert("code".into(), mir_some(code.clone()));
        fields.insert("codes".into(), MirValue::Array(vec![code]));
        fields.insert(
            "domain".into(),
            mir_some(adt("DiagnosticDomain::Runtime", Vec::new())),
        );
        fields.insert("extensions".into(), map(details.extensions));
    }
    adt("Err", vec![diagnostic])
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
