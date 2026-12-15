//! Unicode text value operations that borrow only the diagnostic location and allocator.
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
        "std.text.char.is_alphanumeric" => match args.as_slice() {
            [MirValue::Char(value)] => Ok(MirValue::Bool(value.is_alphanumeric())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.char.is_alphanumeric argument mismatch",
            )),
        },
        "std.text.contains"
        | "std.text.ends_with"
        | "std.text.unicode.eq_bytes"
        | "std.text.unicode.eq_canonical"
        | "std.text.unicode.eq_codepoint"
        | "std.text.unicode.find_canonical" => {
            let pair = match args.as_slice() {
                [left, right] => left.as_str().zip(right.as_str()),
                _ => None,
            };
            let Some((left, right)) = pair else {
                let message = match name {
                    "std.text.unicode.eq_bytes"
                    | "std.text.unicode.eq_canonical"
                    | "std.text.unicode.eq_codepoint" => {
                        "std.text.unicode equality argument mismatch".to_owned()
                    }
                    _ => format!("{name} argument mismatch"),
                };
                return Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    message,
                ));
            };
            match name {
                "std.text.contains" => Ok(MirValue::Bool(left.contains(right))),
                "std.text.ends_with" => Ok(MirValue::Bool(left.ends_with(right))),
                "std.text.unicode.eq_canonical" => Ok(MirValue::Bool(
                    left == right
                        || (!(left.is_ascii() && right.is_ascii()) && left.nfc().eq(right.nfc())),
                )),
                "std.text.unicode.find_canonical" => {
                    let payload = reml_text_core::find_canonical(left, right).map(|range| {
                        MirValue::Tuple(vec![
                            MirValue::Int(range.start as i128),
                            MirValue::Int(range.end as i128),
                        ])
                    });
                    context.allocate(option_value(payload))
                }
                _ => Ok(MirValue::Bool(left == right)),
            }
        }
        "std.text.find" => {
            let malformed = || {
                at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} argument mismatch"),
                )
            };
            let [text, MirValue::Constructor {
                name: pattern,
                args,
            }] = args.as_slice()
            else {
                return Err(malformed());
            };
            let text = text.as_str().ok_or_else(malformed)?;
            let index = match (constructor_leaf(pattern), args.as_slice()) {
                ("Literal", [needle]) => text.find(needle.as_str().ok_or_else(malformed)?),
                ("GraphemeSeq", [MirValue::Array(needle)]) => {
                    let needle = needle
                        .iter()
                        .map(MirValue::as_str)
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(malformed)?;
                    if needle.is_empty() {
                        Some(0)
                    } else {
                        let clusters: Vec<_> = text.grapheme_indices(true).collect();
                        clusters.windows(needle.len()).find_map(|window| {
                            window
                                .iter()
                                .map(|&(_, cluster)| cluster)
                                .eq(needle.iter().copied())
                                .then(|| window[0].0)
                        })
                    }
                }
                _ => return Err(malformed()),
            };
            Ok(option_value(
                index.map(|index| MirValue::Int(index as i128)),
            ))
        }
        "std.text.unicode.to_casefold" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(MirValue::Constructor {
                name: "Ok".into(),
                args: vec![MirValue::String(reml_text_core::unicode_case::to_casefold(
                    value,
                ))],
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.unicode.to_casefold argument mismatch",
            )),
        },
        "std.text.unicode.normalize" => match args.as_slice() {
            [MirValue::String(value), MirValue::Constructor { name, args }] if args.is_empty() => {
                let normalized = match constructor_leaf(name) {
                    "Nfc" | "NFC" => value.nfc().collect::<String>(),
                    "Nfd" | "NFD" => value.nfd().collect::<String>(),
                    "Nfkc" | "NFKC" => value.nfkc().collect::<String>(),
                    "Nfkd" | "NFKD" => value.nfkd().collect::<String>(),
                    _ => {
                        return Err(at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.text.unicode.normalize form mismatch",
                        ))
                    }
                };
                context.allocate(MirValue::Constructor {
                    name: "Ok".into(),
                    args: vec![MirValue::String(normalized)],
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.unicode.normalize argument mismatch",
            )),
        },
        "std.text.unicode.grapheme.slice_by_grapheme" => {
            let arguments = match args.as_slice() {
                [value, MirValue::Int(start), MirValue::Int(end)] => {
                    value.as_str().map(|value| (value, *start, *end))
                }
                _ => None,
            };
            let Some((value, start, end)) = arguments else {
                return Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.text.unicode.grapheme.slice_by_grapheme argument mismatch",
                ));
            };
            let slice = usize::try_from(start)
                .ok()
                .zip(usize::try_from(end).ok())
                .and_then(|(start, end)| {
                    reml_text_core::slice_at_boundaries(
                        value,
                        start..end,
                        value.grapheme_indices(true).map(|(offset, _)| offset),
                    )
                });
            context.allocate(match slice {
                Some(slice) => adt("Ok", vec![MirValue::String(slice.to_owned())]),
                None => adt(
                    "Err",
                    vec![mir_unicode_error(
                        "InvalidRange",
                        None,
                        name,
                        Some("書記素の切り出し範囲が文字列の外にあります"),
                    )],
                ),
            })
        }
        "std.text.unicode.grapheme.graphemes" | "std.text.unicode.Grapheme.graphemes" => {
            match args.as_slice() {
                [MirValue::String(value)] => context.allocate(MirValue::Array(
                    value
                        .graphemes(true)
                        .map(|cluster| MirValue::String(cluster.to_owned()))
                        .collect(),
                )),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.text.unicode.Grapheme.graphemes argument mismatch",
                )),
            }
        }
        "std.text.unicode.grapheme.display_width" | "std.text.unicode.Grapheme.display_width" => {
            match args.as_slice() {
                [MirValue::String(value)] => {
                    Ok(MirValue::Int(UnicodeWidthStr::width(value.as_str()) as i128))
                }
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.text.unicode.Grapheme.display_width argument mismatch",
                )),
            }
        }
        "std.text.unicode.chars" | "std.text.string.chars" => match args.as_slice() {
            [MirValue::String(value)] => {
                let scalars = value.chars().map(MirValue::Char).collect::<Vec<_>>();
                context.allocate(if name == "std.text.unicode.chars" {
                    MirValue::Iter(IterValue::from_values(scalars))
                } else {
                    MirValue::Array(scalars)
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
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

fn option_value(payload: Option<MirValue>) -> MirValue {
    match payload {
        Some(value) => adt("Some", vec![value]),
        None => adt("None", Vec::new()),
    }
}
