//! Parser execution operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_parse_run_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "internal.std.parse.plan.run_json" => match args.as_slice() {
                [MirValue::String(plan), MirValue::String(input)] => {
                    let result = self.execute_shared_parse_plan(plan, input)?;
                    self.allocate(MirValue::String(result))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "internal.std.parse.plan.run_json expects (Str, Str)",
                )),
            },
            "std.parse.run_config.with_lex"
            | "std.parse.run_config.with_recovery"
            | "std.parse.run_config.with_limits" => match args.as_slice() {
                [MirValue::Constructor {
                    name,
                    args: current,
                }, profile @ MirValue::Constructor { .. }]
                    if name == "RunConfig" =>
                {
                    let mut current = current.clone();
                    current.push(profile.clone());
                    self.allocate(MirValue::Constructor {
                        name: name.clone(),
                        args: current,
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "run config typed profile argument mismatch",
                )),
            },
            "std.parse.run_config.default" => match args.as_slice() {
                [] => self.allocate(MirValue::Constructor {
                    name: "RunConfig".into(),
                    args: Vec::new(),
                }),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.run_config.default argument mismatch",
                )),
            },
            "std.parse.run_config.builder" => match args.as_slice() {
                [] => self.allocate(MirValue::Constructor {
                    name: "@RunConfigBuilder".into(),
                    args: vec![MirValue::Array(Vec::new())],
                }),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.run_config.builder argument mismatch",
                )),
            },
            "std.parse.run" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::String(source), MirValue::Constructor { name, args: config }]
                    if name == "RunConfig" =>
                {
                    let value = self.run_parser(parser, source, config)?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.run argument mismatch",
                )),
            },
            "std.parse.run_partial" | "std.parse.parse_all" | "std.parse.parse_prefix" => {
                self.call_text_runner(function, expr, name, args)
            }
            "std.parse.run_tokens" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::LexerOutput(output), MirValue::Constructor { name, args: config }]
                    if name == "RunConfig" =>
                {
                    let value = self.run_parser_tokens(parser, output, config)?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "run_tokens argument mismatch",
                )),
            },
            "std.parse.run_bytes" => match args.as_slice() {
                [MirValue::Parser(parser), input, MirValue::Constructor { name, args: config }]
                    if name == "RunConfig" =>
                {
                    let bytes = mir_bytes_input(input).map_err(|()| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.binary.byte_invalid",
                            "run_bytes input contains a value outside 0..255",
                        )
                    })?;
                    let value = self.run_parser_bytes(parser, &bytes, config)?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "run_bytes argument mismatch",
                )),
            },
            "std.parse.observe" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::String(source), MirValue::Constructor { name, args: config }]
                    if name == "RunConfig" =>
                {
                    let value = self.observe_parser_text(parser, source, config)?;
                    self.allocate(MirValue::String(value))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "observe argument mismatch",
                )),
            },
            "std.parse.observe_bytes" => match args.as_slice() {
                [MirValue::Parser(parser), input, MirValue::Constructor { name, args: config }]
                    if name == "RunConfig" =>
                {
                    let bytes = mir_bytes_input(input).map_err(|()| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.binary.byte_invalid",
                            "observe_bytes input contains a value outside 0..255",
                        )
                    })?;
                    let value = self.observe_parser_bytes(parser, &bytes, config)?;
                    self.allocate(MirValue::String(value))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "observe_bytes argument mismatch",
                )),
            },
            "std.parse.cst.run_with_cst" | "std.parse.cst.run_with_cst_shared" => {
                match args.as_slice() {
                    [MirValue::Parser(parser), MirValue::String(source), MirValue::Constructor { name, args: config }]
                        if name == "RunConfig" =>
                    {
                        let value = self.run_parser_with_cst(parser, source, config)?;
                        self.allocate(value)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.parse.cst.run_with_cst argument mismatch",
                    )),
                }
            }
            "std.parse.diagnostics_first_message" => match args.as_slice() {
                [MirValue::Record(result)] => {
                    let message = result
                        .get("diagnostics")
                        .and_then(|value| match value {
                            MirValue::Array(values) => values.first(),
                            _ => None,
                        })
                        .map(|diagnostic| match diagnostic {
                            MirValue::Record(fields) => fields
                                .get("message")
                                .map(MirValue::display)
                                .unwrap_or_else(|| diagnostic.display()),
                            _ => diagnostic.display(),
                        })
                        .unwrap_or_default();
                    self.allocate(MirValue::String(message))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.diagnostics_first_message argument mismatch",
                )),
            },
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }

    fn call_text_runner(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let argument_mismatch = || {
            at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )
        };
        let Ok([MirValue::Parser(parser), source, config]) = <[MirValue; 3]>::try_from(args) else {
            return Err(argument_mismatch());
        };
        let source = match source {
            MirValue::String(source) => Arc::new(source),
            MirValue::SharedString(source) => source,
            _ => return Err(argument_mismatch()),
        };
        let MirValue::Constructor {
            name: config_name,
            args: config_fields,
        } = &config
        else {
            return Err(argument_mismatch());
        };
        let require_eof = name == "std.parse.parse_all";
        let parsed = match name {
            "std.parse.run_partial" if config_name == "RunConfig" => {
                self.run_parser_reply_configured(&parser, &source, config_fields, false)?
            }
            "std.parse.parse_all" | "std.parse.parse_prefix" if config_name == "ParseLimits" => {
                self.run_parser_reply_configured(
                    &parser,
                    &source,
                    std::slice::from_ref(&config),
                    require_eof,
                )?
            }
            _ => return Err(argument_mismatch()),
        };
        let offset = parsed.offset.min(source.len());
        let succeeded = parsed.is_success();
        let result = self.parser_reply_to_result(parsed, &source)?;
        if require_eof {
            return self.allocate(result);
        }
        let rest = if succeeded {
            MirValue::Constructor {
                name: "Some".into(),
                args: vec![MirValue::Constructor {
                    name: "Input".into(),
                    args: vec![
                        MirValue::SharedString(source),
                        MirValue::Int(offset as i128),
                    ],
                }],
            }
        } else {
            MirValue::Constructor {
                name: "None".into(),
                args: Vec::new(),
            }
        };
        self.allocate(MirValue::Record(BTreeMap::from([
            ("rest".into(), rest),
            ("result".into(), result),
        ])))
    }
}
