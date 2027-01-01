//! Duration value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let value = match args.as_slice() {
        [MirValue::Int(value)] => i64::try_from(*value).ok(),
        _ => None,
    }
    .ok_or_else(|| {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} requires an Int"),
        )
    })?;
    let (seconds, nanos) = match name {
        "std.time.duration.from_millis" => {
            (value.div_euclid(1_000), value.rem_euclid(1_000) * 1_000_000)
        }
        "std.time.duration.from_seconds" => (value, 0),
        "std.time.duration.from_micros" => (
            value.div_euclid(1_000_000),
            value.rem_euclid(1_000_000) * 1_000,
        ),
        "std.time.duration.from_nanos" => (
            value.div_euclid(1_000_000_000),
            value.rem_euclid(1_000_000_000),
        ),
        _ => {
            return Err(at_expr(
                context.function_name,
                context.expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            ))
        }
    };
    context.allocate(MirValue::Record(BTreeMap::from([
        ("seconds".into(), MirValue::Int(seconds.into())),
        ("nanos".into(), MirValue::Int(nanos.into())),
    ])))
}
