//! Text value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;
use reml_text_core::generate::{generate, GenerateError};
use reml_text_core::{float_text, join};

impl Machine<'_> {
    pub(super) fn generate_text(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let mismatch = |machine: &Self| {
            at_expr(
                &machine.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Text.generate は件数と char を返す初期化関数を受け取ります",
            )
        };
        let [MirValue::Int(count), init] = args.as_slice() else {
            return Err(mismatch(self));
        };
        let text = generate(*count, |index| {
            let value = self.invoke_callable(function, expr, init.clone(), vec![MirValue::Int(index.into())])?;
            match value {
                MirValue::Char(scalar) => Ok(scalar),
                _ => Err(mismatch(self)),
            }
        });
        self.allocate(match text {
            Ok(text) => adt("Ok", vec![MirValue::String(text)]),
            Err(GenerateError::Capacity(error)) => {
                let (kind, message) = error.collect_failure();
                adt("Err", vec![collect_error_record(kind, message, mir_none())])
            }
            Err(GenerateError::Callback(error)) => return Err(error),
        })
    }

    pub(super) fn join_text(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [parts, separator] = args.as_slice() else {
            return Err(self.join_argument_mismatch(function, expr));
        };
        let Some(separator) = separator.as_str() else {
            return Err(self.join_argument_mismatch(function, expr));
        };
        let MirValue::Iter(iter) = parts else {
            return self.allocate(join_error("InvalidRange", None, join::INVALID_ITER));
        };
        let separator = separator.to_owned();
        self.evaluate_iter(function, expr, iter, move |machine, parts| {
            let mut rendered = String::new();
            for (index, part) in parts.iter().enumerate() {
                let Some(part) = part.as_str() else {
                    return machine.allocate(join_error(
                        "InvalidRange",
                        Some(index),
                        join::INVALID_PART,
                    ));
                };
                let separator = if index == 0 { "" } else { &separator };
                if let Err(limit) = join::append_part(&mut rendered, separator, part) {
                    return machine.allocate(join_error(
                        "EncodeFailure",
                        limit.offset(),
                        join::LIMIT_MESSAGE,
                    ));
                }
            }
            machine.allocate(adt("Ok", vec![MirValue::String(rendered)]))
        })
    }

    fn join_argument_mismatch(&self, function: usize, expr: &MirWireExpr) -> MirDiagnostic {
        at_expr(
            &self.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            "std.text.join argument mismatch",
        )
    }
}

fn join_error(kind: &str, offset: Option<usize>, message: &str) -> MirValue {
    adt(
        "Err",
        vec![mir_unicode_error(kind, offset, join::PHASE, Some(message))],
    )
}

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.text.convert.format_float" => match args.as_slice() {
            [MirValue::Float(value)] => {
                context.allocate(MirValue::String(float_text::format_float(*value)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.convert.format_float requires Float",
            )),
        },
        "std.text.convert.parse_float" | "std.text.convert.parse_finite_float" => {
            let [MirValue::String(source)] = args.as_slice() else {
                return Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires Str"),
                ));
            };
            let result = if name == "std.text.convert.parse_float" {
                float_text::parse_float(source)
            } else {
                float_text::parse_finite_float(source)
            };
            context.allocate(match result {
                Ok(value) => adt("Ok", vec![MirValue::Float(value)]),
                Err(error) => {
                    let MirValue::Record(span) = mir_parser_span(None, 0, 0) else {
                        unreachable!("parser span is a record");
                    };
                    adt(
                        "Err",
                        vec![mir_parse_error_value(
                            error.code(),
                            error.message().into(),
                            span,
                            Vec::new(),
                            BTreeMap::new(),
                        )],
                    )
                }
            })
        }
        "std.text.byte_len" => match args.as_slice() {
            [MirValue::String(value)] => Ok(MirValue::Int(value.len() as i128)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.byte_len argument mismatch",
            )),
        },
        "std.text.string.char_len" => match args.as_slice() {
            [MirValue::String(value)] => Ok(MirValue::Int(value.chars().count() as i128)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.string.char_len argument mismatch",
            )),
        },
        "std.text.bytes.from_list" => match args.as_slice() {
            [MirValue::Array(values)] => {
                let bytes = values
                    .iter()
                    .map(|value| match value {
                        MirValue::Int(value) => u8::try_from(*value).ok(),
                        MirValue::UInt(value) => u8::try_from(*value).ok(),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>();
                context.allocate(match bytes {
                    Some(bytes) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::ByteBuffer(bytes.into())],
                    },
                    None => MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![mir_unicode_error(
                            "InvalidRange",
                            None,
                            "bytes.from_list",
                            None,
                        )],
                    },
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.bytes.from_list argument mismatch",
            )),
        },
        "std.text.bytes.slice_by_byte" => {
            let [value, MirValue::Int(start), MirValue::Int(end)] = args.as_slice() else {
                return Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.text.bytes.slice_by_byte argument mismatch",
                ));
            };
            let bounds = usize::try_from(*start).ok().zip(usize::try_from(*end).ok());
            let bytes = mir_bytes_input(value).map_err(|()| {
                at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.text.bytes.slice_by_byte byte payload mismatch",
                )
            })?;
            let slice = bounds.and_then(|(start, end)| bytes.get(start..end));
            context.allocate(match slice {
                Some(slice) => adt("Ok", vec![MirValue::ByteBuffer(slice.into())]),
                None => adt(
                    "Err",
                    vec![mir_unicode_error(
                        "InvalidRange",
                        None,
                        name,
                        Some("バイトの切り出し範囲がバイト列の外にあります"),
                    )],
                ),
            })
        }
        "std.text.append" => match args.as_slice() {
            [MirValue::String(left), MirValue::String(right)] => {
                context.allocate(MirValue::String(format!("{left}{right}")))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.append argument mismatch",
            )),
        },
        "std.text.char_at" | "std.text.string.char_at" => match args.as_slice() {
            [MirValue::String(value), MirValue::Int(index)] => {
                let index = usize::try_from(*index).ok();
                match index.and_then(|index| value.chars().nth(index)) {
                    Some(ch) => Ok(MirValue::Char(ch)),
                    None => Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.index_out_of_bounds",
                        "string character index is outside the string",
                    )),
                }
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.char_at argument mismatch",
            )),
        },
        "std.text.empty" => match args.as_slice() {
            [] => context.allocate(MirValue::String(String::new())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.empty argument mismatch",
            )),
        },
        "std.text.from_char" => match args.as_slice() {
            [MirValue::Char(value)] => context.allocate(MirValue::String(value.to_string())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.from_char argument mismatch",
            )),
        },
        "std.text.is_empty" | "std.text.string.is_empty" => match args.as_slice() {
            [MirValue::String(value)] => Ok(MirValue::Bool(value.is_empty())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.is_empty argument mismatch",
            )),
        },
        "std.text.split" | "std.text.string.split" => match args.as_slice() {
            [MirValue::String(value), MirValue::String(separator)] => {
                let parts = if separator.is_empty() {
                    value
                        .chars()
                        .map(|scalar| MirValue::String(scalar.to_string()))
                        .collect::<Vec<_>>()
                } else {
                    value
                        .split(separator)
                        .map(|part| MirValue::String(part.to_owned()))
                        .collect::<Vec<_>>()
                };
                context.allocate(if name == "std.text.split" {
                    MirValue::Iter(IterValue::from_values(parts))
                } else {
                    MirValue::Array(parts)
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )),
        },
        "std.text.trim" | "std.text.string.trim" => match args.as_slice() {
            [MirValue::String(value)] => {
                context.allocate(MirValue::String(value.trim().to_owned()))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )),
        },
        "std.text.string.to_lowercase" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(MirValue::String(
                reml_text_core::unicode_case::to_lowercase(value),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.string.to_lowercase argument mismatch",
            )),
        },
        "std.text.string.to_uppercase" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(MirValue::String(
                reml_text_core::unicode_case::to_uppercase(value),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.string.to_uppercase argument mismatch",
            )),
        },
        "std.text.len" => match args.as_slice() {
            [MirValue::String(value)] => Ok(MirValue::Int(value.chars().count() as i128)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.len argument mismatch",
            )),
        },
        "std.text.replace" => match args.as_slice() {
            [MirValue::String(source), MirValue::Constructor {
                name,
                args: pattern,
            }, MirValue::String(replacement)]
                if constructor_leaf(name) == "Literal" =>
            {
                let Some(MirValue::String(pattern)) = pattern.first() else {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.text.replace literal pattern mismatch",
                    ));
                };
                context.allocate(if pattern.is_empty() {
                    MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::Constructor {
                            name: "InvalidRange".into(),
                            args: Vec::new(),
                        }],
                    }
                } else {
                    MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::String(source.replace(pattern, replacement))],
                    }
                })
            }
            [MirValue::String(source), MirValue::Constructor {
                name,
                args: pattern,
            }, MirValue::String(replacement)]
                if constructor_leaf(name) == "GraphemeSeq" =>
            {
                let pattern = match pattern.first() {
                    Some(MirValue::String(pattern)) => pattern.clone(),
                    Some(MirValue::Array(clusters)) => {
                        let mut pattern = String::new();
                        for cluster in clusters {
                            let MirValue::String(cluster) = cluster else {
                                return Err(at_expr(
                                    function_name,
                                    expr,
                                    "execution.mir.type_contract_missing",
                                    "std.text.replace grapheme sequence pattern mismatch",
                                ));
                            };
                            pattern.push_str(cluster);
                        }
                        pattern
                    }
                    _ => {
                        return Err(at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.text.replace grapheme sequence pattern mismatch",
                        ));
                    }
                };
                context.allocate(if pattern.is_empty() {
                    MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::Constructor {
                            name: "InvalidRange".into(),
                            args: Vec::new(),
                        }],
                    }
                } else {
                    MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::String(mir_replace_grapheme_sequence(
                            source,
                            &pattern,
                            replacement,
                        ))],
                    }
                })
            }
            [MirValue::String(_), MirValue::Constructor { name, .. }, MirValue::String(_)]
                if constructor_leaf(name) == "Regex" =>
            {
                Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.variant_unsupported",
                    "std.text.replace regex patterns are unsupported by the mir engine",
                ))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.replace argument mismatch",
            )),
        },
        "std.text.split_whitespace" => match args.as_slice() {
            [MirValue::String(value)] => context.allocate(MirValue::Array(
                value
                    .split_whitespace()
                    .map(|part| MirValue::String(part.to_owned()))
                    .collect(),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.split_whitespace argument mismatch",
            )),
        },
        "std.text.string.slice_by_scalar" => match args.as_slice() {
            [MirValue::String(value), MirValue::Int(start), MirValue::Int(end)] => {
                let start = usize::try_from(*start).unwrap_or(usize::MAX);
                let end = usize::try_from(*end).unwrap_or(usize::MAX);
                if start > end || end > value.chars().count() {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.index_out_of_bounds",
                        "std.text.string.slice_by_scalar range is outside the string",
                    ));
                }
                context.allocate(MirValue::String(
                    value.chars().skip(start).take(end - start).collect(),
                ))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.string.slice_by_scalar argument mismatch",
            )),
        },
        "std.text.string.slice_from_scalar" => match args.as_slice() {
            [MirValue::String(value), MirValue::Int(start)] => {
                let start = usize::try_from(*start).unwrap_or(usize::MAX);
                if start > value.chars().count() {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.index_out_of_bounds",
                        "string slice start is outside the string",
                    ));
                }
                context.allocate(MirValue::String(value.chars().skip(start).collect()))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.slice_from_byte argument mismatch",
            )),
        },
        "std.text.starts_with" => match args.as_slice() {
            [MirValue::String(value), MirValue::String(prefix)] => {
                Ok(MirValue::Bool(value.starts_with(prefix)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.starts_with argument mismatch",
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
