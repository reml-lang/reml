//! 明示した Rng を使う乱数操作。

use super::super::*;
use super::ValueOperationContext;
use reml_runtime_core::random::{IntRange, IntRangeError, StableRng, WeightError};

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: &[MirValue],
) -> Result<MirValue, MirDiagnostic> {
    let invalid = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} の引数が乱数操作の契約に一致しません"),
        )
    };
    let denied = |error: StorageError| {
        let (reason, message) = error.diagnostic();
        at_expr(
            context.function_name,
            context.expr,
            "execution.program.panic",
            message,
        )
        .with_detail("reason", reason)
    };
    match (name, args) {
        ("std.random.seeded", [MirValue::UInt(seed), MirValue::Constructor { name, args }])
            if constructor_leaf(name) == "Stable" && args.is_empty() =>
        {
            let seed = u64::try_from(*seed).map_err(|_| invalid())?;
            context.allocate(MirValue::Rng(MirStorage::new(StableRng::new(seed))))
        }
        ("std.random.next_u64", [MirValue::Rng(rng)]) => rng
            .write(|state| MirValue::UInt(state.next_u64().into()))
            .map_err(denied),
        ("std.random.float", [MirValue::Rng(rng)]) => rng
            .write(|state| MirValue::Float(state.next_float()))
            .map_err(denied),
        ("std.random.int", [MirValue::Rng(rng), MirValue::Tuple(bounds)]) => {
            let range = match bounds.as_slice() {
                [MirValue::Int(start), MirValue::Int(end)] => i64::try_from(*start)
                    .and_then(|start| i64::try_from(*end).map(|end| (start, end)))
                    .map_err(|_| IntRangeError::Overflow)
                    .and_then(|(start, end)| IntRange::new(start, end)),
                _ => Err(IntRangeError::Overflow),
            };
            let value = match range {
                Ok(range) => adt("Ok", vec![MirValue::Int(rng.write(|state| state.int_in(range)).map_err(denied)?.into())]),
                Err(error) => {
                    let name = match error {
                        IntRangeError::Empty => "RangeError::Empty",
                        IntRangeError::Reversed => "RangeError::Reversed",
                        IntRangeError::Overflow => "RangeError::Overflow",
                    };
                    adt("Err", vec![adt(name, vec![])])
                }
            };
            context.allocate(value)
        }
        ("std.random.weighted_index", [MirValue::Rng(rng), weights]) => {
            let select = |values: &[MirValue]| {
                rng.write(|state| state.weighted_index(values.iter().map(|weight| match weight {
                    MirValue::Int(value) => i64::try_from(*value).ok(),
                    _ => None,
                })))
            };
            let selected = match weights {
                MirValue::Array(values) => select(values),
                MirValue::ArrayPlace(place) => place.read(|values| select(values)).map_err(denied)?,
                _ => return Err(invalid()),
            }.map_err(denied)?;
            let value = match selected {
                Ok(index) => adt("Ok", vec![MirValue::Int(index as i128)]),
                Err(error) => {
                    let name = match error {
                        WeightError::Empty => "WeightError::Empty",
                        WeightError::NegativeWeight => "WeightError::NegativeWeight",
                        WeightError::ZeroTotal => "WeightError::ZeroTotal",
                        WeightError::Overflow => "WeightError::Overflow",
                        WeightError::RngUnavailable => "WeightError::RngUnavailable",
                    };
                    adt("Err", vec![adt(name, vec![])])
                }
            };
            context.allocate(value)
        }
        ("std.random.split", [MirValue::Rng(rng)]) => rng
            .write(|state| {
                let mut candidate = *state;
                let seed = candidate.next_u64();
                let child = resource::allocate(
                    context.usage,
                    context.max_allocation_bytes,
                    MirValue::Rng(MirStorage::new(StableRng::new(seed))),
                )?;
                *state = candidate;
                Ok(child)
            })
            .map_err(denied)?,
        ("std.random.shuffle", [MirValue::Rng(rng), MirValue::Buffer(values)]) => {
            values
                .write(|items| rng.write(|state| state.shuffle(items)))
                .map_err(denied)?
                .map_err(denied)?;
            Ok(MirValue::Unit)
        }
        _ => Err(invalid()),
    }
}
