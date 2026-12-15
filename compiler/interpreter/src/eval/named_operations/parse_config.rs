//! Parser configuration value operations that borrow only the diagnostic location and allocator.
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
        "std.parse.spanned" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(ParserValue::Spanned(
                Box::new(parser.clone()),
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.spanned argument mismatch",
            )),
        },
        "std.parse.config_trivia" => match args.as_slice() {
            [MirValue::Constructor { name, args }] if name == "LexProfile" => match args.first() {
                Some(MirValue::Parser(space)) => context.allocate(MirValue::Parser(space.clone())),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "LexProfile trivia parser is missing",
                )),
            },
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.config_trivia argument mismatch",
            )),
        },
        "std.parse.config_lexeme" => match args.as_slice() {
            [MirValue::Constructor { name, args }, MirValue::Parser(parser)]
                if name == "LexProfile" =>
            {
                match args.first() {
                    Some(MirValue::Parser(space)) => context.allocate(MirValue::Parser(
                        ParserValue::SkipR(Box::new(parser.clone()), Box::new(space.clone())),
                    )),
                    _ => Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "LexProfile trivia parser is missing",
                    )),
                }
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.config_lexeme argument mismatch",
            )),
        },
        "std.parse.config_symbol" => match args.as_slice() {
            [MirValue::Constructor { name, args }, MirValue::String(text)]
                if name == "LexProfile" =>
            {
                match args.first() {
                    Some(MirValue::Parser(space)) => {
                        context.allocate(MirValue::Parser(ParserValue::Symbol {
                            trailing: Box::new(space.clone()),
                            text: text.clone(),
                        }))
                    }
                    _ => Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "LexProfile trivia parser is missing",
                    )),
                }
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.config_symbol argument mismatch",
            )),
        },
        "std.parse.identifier_profile.unicode" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "IdentifierProfile.Unicode".into(),
                args: Vec::new(),
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "identifier profile argument mismatch",
            )),
        },
        "std.parse.identifier_profile.ascii_compat" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "IdentifierProfile.AsciiCompat".into(),
                args: Vec::new(),
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "identifier profile argument mismatch",
            )),
        },
        "std.parse.recovery_mode.fail_fast" | "std.parse.recovery_mode.collect" => {
            let name = if name.ends_with("collect") {
                "RecoveryMode.Collect"
            } else {
                "RecoveryMode.FailFast"
            };
            match args.as_slice() {
                [] => context.allocate(MirValue::Constructor {
                    name: name.into(),
                    args: Vec::new(),
                }),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "recovery mode argument mismatch",
                )),
            }
        }
        "std.parse.lex_profile.new" => match args.as_slice() {
            [MirValue::Parser(space), identifier @ MirValue::Constructor { .. }] => context
                .allocate(MirValue::Constructor {
                    name: "LexProfile".into(),
                    args: vec![MirValue::Parser(space.clone()), identifier.clone()],
                }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "lex profile argument mismatch",
            )),
        },
        "std.parse.recovery_profile.new" => match args.as_slice() {
            [mode @ MirValue::Constructor { .. }, MirValue::Int(max)] => {
                context.allocate(MirValue::Constructor {
                    name: "RecoveryProfile".into(),
                    args: vec![
                        mode.clone(),
                        MirValue::Int(*max),
                        MirValue::Array(Vec::new()),
                    ],
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "recovery profile argument mismatch",
            )),
        },
        "std.parse.recovery_profile.with_sync_token" => match args.as_slice() {
            [MirValue::Constructor { name, args: fields }, MirValue::String(token)]
                if name == "RecoveryProfile" =>
            {
                let mut fields = fields.clone();
                if let Some(MirValue::Array(tokens)) = fields.get_mut(2) {
                    tokens.push(MirValue::String(token.clone()));
                }
                context.allocate(MirValue::Constructor {
                    name: name.clone(),
                    args: fields,
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "recovery sync token argument mismatch",
            )),
        },
        "std.parse.parse_limits.default" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "ParseLimits".into(),
                args: Vec::new(),
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "parse limits default takes no arguments",
            )),
        },
        "std.parse.parse_limits.new" => match args.as_slice() {
            [MirValue::Int(input), MirValue::Int(depth), MirValue::Int(backtracks), MirValue::Int(memo), MirValue::Int(nodes)] => {
                context.allocate(MirValue::Constructor {
                    name: "ParseLimits".into(),
                    args: vec![
                        MirValue::Int(*input),
                        MirValue::Int(*depth),
                        MirValue::Int(*backtracks),
                        MirValue::Int(*memo),
                        MirValue::Int(*nodes),
                    ],
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "parse limits argument mismatch",
            )),
        },
        "std.parse.span" => match args.as_slice() {
            [MirValue::Int(start_byte), MirValue::Int(start_line), MirValue::Int(start_column), MirValue::Int(end_byte), MirValue::Int(end_line), MirValue::Int(end_column)] =>
            {
                let position = |byte, line, column| {
                    MirValue::Record(BTreeMap::from([
                        ("byte".into(), MirValue::Int(byte)),
                        ("column".into(), MirValue::Int(column)),
                        ("line".into(), MirValue::Int(line)),
                    ]))
                };
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("end".into(), position(*end_byte, *end_line, *end_column)),
                    (
                        "start".into(),
                        position(*start_byte, *start_line, *start_column),
                    ),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.span argument mismatch",
            )),
        },
        "std.parse.span.empty" => match args.as_slice() {
            [] => context.allocate(mir_parser_span(Some(""), 0, 0)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.span.empty argument mismatch",
            )),
        },
        "std.parse.lexer_spec.decode" => match args.as_slice() {
            [MirValue::String(encoded)] => {
                let value = match decode_lexer_spec(encoded) {
                    Ok(spec) => match CompiledLexer::compile(spec) {
                        Ok(lexer) => MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Lexer(Arc::new(lexer))],
                        },
                        Err(diagnostics) => MirValue::Constructor {
                            name: "Err".into(),
                            args: vec![MirValue::String(
                                serde_json::to_string(&diagnostics).unwrap_or_else(|_| {
                                    r#"[{"code":"parse.lexer.diagnostic_encode"}]"#.into()
                                }),
                            )],
                        },
                    },
                    Err(error) => MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::String(
                            serde_json::json!({
                                "code": "parse.lexer.spec_decode",
                                "message": error.to_string(),
                            })
                            .to_string(),
                        )],
                    },
                };
                context.allocate(value)
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "lexer specification decode argument mismatch",
            )),
        },
        "std.parse.tokenize" => {
            let mut args = args.into_iter();
            match (args.next(), args.next(), args.next(), args.next()) {
                (
                    Some(MirValue::Lexer(lexer)),
                    Some(MirValue::String(source_id)),
                    Some(MirValue::String(source)),
                    None,
                ) => context.allocate(MirValue::LexerOutput(Arc::new(
                    lexer.tokenize_owned(source_id, source),
                ))),
                (
                    Some(MirValue::Lexer(lexer)),
                    Some(MirValue::String(source_id)),
                    Some(MirValue::SharedString(source)),
                    None,
                ) => context.allocate(MirValue::LexerOutput(Arc::new(
                    lexer.tokenize_shared_source(source_id, source),
                ))),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "lexer tokenize argument mismatch",
                )),
            }
        }
        "std.parse.lexer_output.to_json" => match args.as_slice() {
            [MirValue::LexerOutput(output), MirValue::Bool(lossless)] => context.allocate(
                MirValue::String(output.projected_json(*lossless).map_err(|error| {
                    at_expr(
                        function_name,
                        expr,
                        "parse.lexer.output_encode",
                        error.to_string(),
                    )
                })?),
            ),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "lexer output projection argument mismatch",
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
