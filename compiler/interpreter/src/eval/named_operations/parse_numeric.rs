//! Numeric parser value operations. Callbacks and host state are handled separately.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.parse.parse_f64" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(match value.parse::<f64>() {
                Ok(value) => MirValue::Constructor {
                    name: "Ok".into(),
                    args: vec![MirValue::Float(value)],
                },
                Err(error) => MirValue::Constructor {
                    name: "Err".into(),
                    args: vec![MirValue::String(error.to_string())],
                },
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.parse_f64 argument mismatch",
            )),
        },
        "std.parse.numeric_overflow_error" => match args.as_slice() {
            [MirValue::String(digits), MirValue::String(min), MirValue::String(max), MirValue::String(target), MirValue::Int(radix), MirValue::Record(span)]
                if (0..=255).contains(radix) =>
            {
                let numeric = MirValue::Record(BTreeMap::from([
                    ("max".into(), MirValue::String(max.clone())),
                    ("min".into(), MirValue::String(min.clone())),
                    ("radix".into(), MirValue::Int(*radix)),
                    ("target".into(), MirValue::String(target.clone())),
                ]));
                context.allocate(mir_parse_error_value(
                    "parser.number.overflow",
                    format!("numeric overflow: {digits}"),
                    span.clone(),
                    vec![format!("min: {min}"), format!("max: {max}")],
                    BTreeMap::from([("numeric".into(), numeric)]),
                ))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "numeric_overflow_error argument mismatch",
            )),
        },
        "std.parse.numeric_parse_error" => match args.as_slice() {
            [MirValue::String(repr), MirValue::String(cause), MirValue::Record(span)] => context
                .allocate(mir_parse_error_value(
                    "parser.number.invalid",
                    format!("invalid numeric literal: {repr}"),
                    span.clone(),
                    Vec::new(),
                    BTreeMap::from([(
                        "numeric".into(),
                        MirValue::Record(BTreeMap::from([(
                            "cause".into(),
                            MirValue::String(cause.clone()),
                        )])),
                    )]),
                )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "numeric_parse_error argument mismatch",
            )),
        },
        "std.parse.parse_i64" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(match value.parse::<i64>() {
                Ok(value) => MirValue::Constructor {
                    name: "Ok".into(),
                    args: vec![MirValue::Int(value.into())],
                },
                Err(error) => MirValue::Constructor {
                    name: "Err".into(),
                    args: vec![MirValue::String(error.to_string())],
                },
            }),
            [MirValue::String(value), MirValue::Int(radix)] => {
                let parsed = u32::try_from(*radix)
                    .ok()
                    .filter(|radix| (2..=36).contains(radix))
                    .ok_or_else(|| format!("invalid radix: {radix}"))
                    .and_then(|radix| {
                        i64::from_str_radix(value, radix).map_err(|error| error.to_string())
                    });
                context.allocate(match parsed {
                    Ok(value) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::Int(value.into())],
                    },
                    Err(error) => MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::String(error)],
                    },
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.parse_i64 argument mismatch",
            )),
        },
        "std.parse.parse_u64" => match args.as_slice() {
            [MirValue::String(value), MirValue::Int(radix)] => context.allocate(
                match reml_parse_plan::parse_unsigned_text(value, *radix) {
                    Ok(value) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::UInt(value.into())],
                    },
                    Err(error) => MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::Record(BTreeMap::from([
                            ("offset".into(), MirValue::Int(error.offset as i128)),
                            ("byte".into(), MirValue::UInt(error.byte.into())),
                            ("detail".into(), MirValue::String(error.detail)),
                        ]))],
                    },
                },
            ),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.parse_u64 argument mismatch",
            )),
        },
        "std.parse.require_nfc" => match args.as_slice() {
            [MirValue::String(value)] => {
                let normalized = value.nfc().collect::<String>();
                let result = if normalized == *value {
                    MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::String(value.clone())],
                    }
                } else {
                    MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::String("input is not NFC-normalized".into())],
                    }
                };
                context.allocate(result)
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.require_nfc argument mismatch",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
