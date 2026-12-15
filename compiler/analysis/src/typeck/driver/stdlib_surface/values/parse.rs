//! Builds value schemes for `std.parse`.

use super::*;

pub(in super::super::super) fn apply_std_parse_cut_here(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    registry.register(
        "std.parse.cut_here",
        Scheme::simple(Type::arrow(
            Vec::new(),
            Type::app("Parser", vec![Type::builtin(BuiltinType::Unit)]),
        )),
    )
}

pub(in super::super::super) fn apply_std_parse_control_recovery(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);

    for canonical in ["std.parse.cut", "std.parse.attempt"] {
        let t = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![t],
            Type::arrow(vec![parser_of(Type::var(t))], parser_of(Type::var(t))),
        )?;
    }
    for canonical in [
        "std.parse.recover",
        "std.parse.recover_with_default",
        "std.parse.recover_until",
    ] {
        let t = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![t],
            Type::arrow(
                vec![
                    parser_of(Type::var(t)),
                    parser_of(unit.clone()),
                    Type::var(t),
                ],
                parser_of(Type::var(t)),
            ),
        )?;
    }
    for canonical in [
        "std.parse.recover_with_insert",
        "std.parse.recover_with_context",
    ] {
        let t = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![t],
            Type::arrow(
                vec![
                    parser_of(Type::var(t)),
                    parser_of(unit.clone()),
                    str_ty.clone(),
                    Type::var(t),
                ],
                parser_of(Type::var(t)),
            ),
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_std_parse_composition(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);

    let recursive_ty = registry.next_type_var();
    registry.register_poly(
        "std.parse.recursive",
        vec![recursive_ty],
        Type::arrow(
            vec![
                str_ty.clone(),
                Type::arrow(
                    vec![parser_of(Type::var(recursive_ty))],
                    parser_of(Type::var(recursive_ty)),
                ),
            ],
            parser_of(Type::var(recursive_ty)),
        ),
    )?;

    let located_ty = registry.next_type_var();
    registry.register_poly(
        "std.parse.located",
        vec![located_ty],
        Type::arrow(
            vec![parser_of(Type::var(located_ty))],
            parser_of(Type::app("Located", vec![Type::var(located_ty)])),
        ),
    )?;
    let location_a = registry.next_type_var();
    let location_b = registry.next_type_var();
    registry.register_poly(
        "std.parse.location.map",
        vec![location_a, location_b],
        Type::arrow(
            vec![
                Type::app("Located", vec![Type::var(location_a)]),
                Type::arrow(vec![Type::var(location_a)], Type::var(location_b)),
            ],
            Type::app("Located", vec![Type::var(location_b)]),
        ),
    )?;
    let location_ty = registry.next_type_var();
    registry.register_poly(
        "std.parse.location.merge",
        vec![location_ty],
        Type::arrow(
            vec![
                Type::app("Located", vec![Type::var(location_ty)]),
                Type::app("Span", Vec::new()),
            ],
            Type::app("Located", vec![Type::var(location_ty)]),
        ),
    )?;

    for canonical in [
        "std.parse.recovery.recover_missing",
        "std.parse.recovery.panic_until",
        "std.parse.recovery.panic_block",
    ] {
        let t = registry.next_type_var();
        let mut parameters = vec![parser_of(Type::var(t)), parser_of(unit.clone())];
        match canonical {
            "std.parse.recovery.recover_missing" => parameters.push(str_ty.clone()),
            "std.parse.recovery.panic_block" => parameters.push(parser_of(unit.clone())),
            _ => {}
        }
        parameters.push(Type::var(t));
        registry.register_poly(
            canonical,
            vec![t],
            Type::arrow(parameters, parser_of(Type::var(t))),
        )?;
    }
    for canonical in ["std.parse.map", "std.parse.map_with"] {
        let t = registry.next_type_var();
        let u = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![t, u],
            Type::arrow(
                vec![
                    parser_of(Type::var(t)),
                    Type::arrow(vec![Type::var(t)], Type::var(u)),
                ],
                parser_of(Type::var(u)),
            ),
        )?;
    }
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.trace",
        vec![t],
        Type::arrow(vec![parser_of(Type::var(t))], parser_of(Type::var(t))),
    )?;

    for (canonical, keep_right) in [
        ("std.parse.skip_l", true),
        ("std.parse.skip_l_with", true),
        ("std.parse.skip_r", false),
        ("std.parse.skip_r_with", false),
    ] {
        let a = registry.next_type_var();
        let b = registry.next_type_var();
        let result = if keep_right { b } else { a };
        registry.register_poly(
            canonical,
            vec![a, b],
            Type::arrow(
                vec![parser_of(Type::var(a)), parser_of(Type::var(b))],
                parser_of(Type::var(result)),
            ),
        )?;
    }
    let a = registry.next_type_var();
    let b = registry.next_type_var();
    let c = registry.next_type_var();
    registry.register_poly(
        "std.parse.between",
        vec![a, b, c],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                parser_of(Type::var(b)),
                parser_of(Type::var(c)),
            ],
            parser_of(Type::var(b)),
        ),
    )?;
    for (canonical, keep_right) in [
        ("std.parse.preceded", true),
        ("std.parse.terminated", false),
    ] {
        let a = registry.next_type_var();
        let b = registry.next_type_var();
        let result = if keep_right { b } else { a };
        registry.register_poly(
            canonical,
            vec![a, b],
            Type::arrow(
                vec![parser_of(Type::var(a)), parser_of(Type::var(b))],
                parser_of(Type::var(result)),
            ),
        )?;
    }
    let a = registry.next_type_var();
    let b = registry.next_type_var();
    let c = registry.next_type_var();
    registry.register_poly(
        "std.parse.delimited",
        vec![a, b, c],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                parser_of(Type::var(b)),
                parser_of(Type::var(c)),
            ],
            parser_of(Type::var(b)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.opt",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a))],
            parser_of(option_of(Type::var(a))),
        ),
    )?;
    registry.register(
        "std.parse.recovery.sync_to",
        Scheme::simple(Type::arrow(vec![parser_of(unit.clone())], parser_of(unit))),
    )?;

    for canonical in ["std.parse.many", "std.parse.many1"] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![parser_of(Type::var(a))],
                parser_of(list_of(Type::var(a))),
            ),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.repeat",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a)), int_ty.clone(), option_of(int_ty)],
            parser_of(list_of(Type::var(a))),
        ),
    )?;
    for canonical in [
        "std.parse.sep_by",
        "std.parse.sep_by1",
        "std.parse.many_till",
    ] {
        let a = registry.next_type_var();
        let b = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a, b],
            Type::arrow(
                vec![parser_of(Type::var(a)), parser_of(Type::var(b))],
                parser_of(list_of(Type::var(a))),
            ),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.lookahead",
        vec![a],
        Type::arrow(vec![parser_of(Type::var(a))], parser_of(Type::var(a))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.not_followed_by",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a))],
            parser_of(Type::builtin(BuiltinType::Unit)),
        ),
    )?;
    for canonical in ["std.parse.chainl1", "std.parse.chainr1"] {
        let a = registry.next_type_var();
        let op = Type::arrow(vec![Type::var(a), Type::var(a)], Type::var(a));
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![parser_of(Type::var(a)), parser_of(op)],
                parser_of(Type::var(a)),
            ),
        )?;
    }
    let a = registry.next_type_var();
    let config = registry.next_type_var();
    registry.register_poly(
        "std.parse.op.precedence",
        vec![a, config],
        Type::arrow(
            vec![parser_of(Type::var(a)), Type::var(config)],
            Type::app("PrecedenceBuilder", vec![Type::var(a)]),
        ),
    )?;
    let canonical = "std.parse.op.op_builder.new";
    let scheme = Scheme::simple(Type::arrow(Vec::new(), Type::app("OpBuilder", Vec::new())));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias("std.parse.op.OpBuilder.new", canonical, scheme)
}

pub(in super::super::super) fn apply_std_parse_execution(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let parse_result_of = |ty| Type::app("ParseResult", vec![ty]);
    let parse_result_with_rest_of = |ty| Type::app("ParseResultWithRest", vec![ty]);
    let stream_outcome_of = |ty| Type::app("StreamOutcome", vec![ty]);
    let parse_limits = Type::app("ParseLimits", Vec::new());
    let streaming_config = Type::app("StreamingConfig", Vec::new());
    let feeder = Type::app("Feeder", Vec::new());

    for (canonical, with_rest) in [
        ("std.parse.parse_all", false),
        ("std.parse.parse_prefix", true),
    ] {
        let a = registry.next_type_var();
        let result = if with_rest {
            parse_result_with_rest_of(Type::var(a))
        } else {
            parse_result_of(Type::var(a))
        };
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![
                    parser_of(Type::var(a)),
                    str_ty.clone(),
                    parse_limits.clone(),
                ],
                result,
            ),
        )?;
    }

    // 実行時の借用情報と、ソース上の引数型は区別する。
    for canonical in [
        "std.parse.run",
        "std.parse.run_partial",
        "std.parse.cst.run_with_cst",
        "std.parse.cst.run_with_cst_shared",
        "std.parse.run_tokens",
        "std.parse.observe",
        "std.parse.diagnostics_first_message",
    ] {
        let signature = reml_contracts::stdlib::v3::parse_value_signature(canonical)
            .unwrap_or_else(|| panic!("{canonical} の公開署名がありません"));
        let scheme = super::contract::scheme_from_signature(&signature, &mut registry)
            .unwrap_or_else(|reason| panic!("{canonical}: {reason}"));
        registry.register(canonical, scheme)?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.run_stream",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                feeder.clone(),
                streaming_config.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.stream.start",
        "std.parse.stream.run_stream",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                feeder.clone(),
                streaming_config.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    registry.register(
        "std.parse.stream.config",
        Scheme::simple(Type::arrow(
            vec![
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
            ],
            streaming_config.clone(),
        )),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.run_stream_v2",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                feeder.clone(),
                streaming_config.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    registry.register(
        "std.parse.stream.config_v2",
        Scheme::simple(Type::arrow(
            vec![
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Bool),
            ],
            streaming_config.clone(),
        )),
    )?;
    registry.register(
        "std.parse.stream.with_lex",
        Scheme::simple(Type::arrow(
            vec![
                streaming_config.clone(),
                Type::app("LexProfile", Vec::new()),
            ],
            streaming_config,
        )),
    )?;
    registry.register(
        "std.parse.stream.feeder",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), Type::builtin(BuiltinType::Bool)],
            feeder.clone(),
        )),
    )?;
    registry.register(
        "std.parse.stream.feeder_bytes",
        Scheme::simple(Type::arrow(
            vec![
                Type::builtin(BuiltinType::Bytes),
                Type::builtin(BuiltinType::Bool),
            ],
            feeder,
        )),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.resume",
        vec![a],
        Type::arrow(
            vec![
                Type::app("Continuation", vec![Type::var(a)]),
                str_ty.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.stream.feed",
        "std.parse.stream.resume",
        vec![a],
        Type::arrow(
            vec![
                Type::app("Continuation", vec![Type::var(a)]),
                str_ty.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.resume_bytes",
        vec![a],
        Type::arrow(
            vec![
                Type::app("Continuation", vec![Type::var(a)]),
                Type::builtin(BuiltinType::Bytes),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.resume_v2",
        vec![a],
        Type::arrow(
            vec![
                Type::app("Continuation", vec![Type::var(a)]),
                str_ty.clone(),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.resume_bytes_v2",
        vec![a],
        Type::arrow(
            vec![
                Type::app("Continuation", vec![Type::var(a)]),
                Type::builtin(BuiltinType::Bytes),
            ],
            stream_outcome_of(Type::var(a)),
        ),
    )?;
    for canonical in ["std.parse.stream.finish", "std.parse.stream.cancel"] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![Type::app("Continuation", vec![Type::var(a)])],
                stream_outcome_of(Type::var(a)),
            ),
        )?;
    }
    for canonical in [
        "std.parse.stream.finish_v2",
        "std.parse.stream.cancel_v2",
        "std.parse.stream.feeder_error_v2",
    ] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![Type::app("Continuation", vec![Type::var(a)])],
                stream_outcome_of(Type::var(a)),
            ),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.to_result",
        vec![a],
        Type::arrow(
            vec![stream_outcome_of(Type::var(a))],
            parse_result_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.to_result_v2",
        vec![a],
        Type::arrow(
            vec![stream_outcome_of(Type::var(a))],
            parse_result_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.status",
        vec![a],
        Type::arrow(vec![stream_outcome_of(Type::var(a))], str_ty.clone()),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.status_v2",
        vec![a],
        Type::arrow(vec![stream_outcome_of(Type::var(a))], str_ty.clone()),
    )?;
    for (canonical, value_type) in [
        ("std.parse.stream.state", "StreamState"),
        ("std.parse.stream.state_v2", "StreamState"),
        ("std.parse.stream.take_continuation", "Continuation"),
        ("std.parse.stream.take_continuation_v2", "Continuation"),
    ] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![stream_outcome_of(Type::var(a))],
                Type::app(
                    "Result",
                    vec![
                        Type::app(value_type, vec![Type::var(a)]),
                        Type::app("StreamAccessError", Vec::new()),
                    ],
                ),
            ),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.rest_v2",
        vec![a],
        Type::arrow(
            vec![stream_outcome_of(Type::var(a))],
            Type::builtin(BuiltinType::Bytes),
        ),
    )?;
    for canonical in [
        "std.parse.stream.received_bytes_v2",
        "std.parse.stream.reclaimed_bytes_v2",
    ] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![stream_outcome_of(Type::var(a))],
                Type::app(
                    "Result",
                    vec![
                        Type::builtin(BuiltinType::Int),
                        Type::app("StreamAccessError", Vec::new()),
                    ],
                ),
            ),
        )?;
    }
    registry.register(
        "std.parse.stream.DemandHint",
        Scheme::simple(Type::arrow(Vec::new(), Type::app("DemandHint", Vec::new()))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.stream.StreamOutcome",
        vec![a],
        Type::arrow(vec![Type::var(a)], stream_outcome_of(Type::var(a))),
    )
}

pub(in super::super::super) fn apply_std_parse_parser_namespace_aliases(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let unit = Type::builtin(BuiltinType::Unit);
    let int_ty = Type::builtin(BuiltinType::Int);

    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.parser.then",
        "std.parse.then",
        vec![t, u],
        Type::arrow(
            vec![parser_of(Type::var(t)), parser_of(Type::var(u))],
            parser_of(Type::app("Tuple", vec![Type::var(t), Type::var(u)])),
        ),
    )?;

    for (alias, canonical) in [
        ("std.parse.parser.cut", "std.parse.cut"),
        ("std.parse.parser.pure", "std.parse.ok"),
    ] {
        let t = registry.next_type_var();
        let ty = if alias.ends_with(".pure") {
            Type::arrow(vec![Type::var(t)], parser_of(Type::var(t)))
        } else {
            Type::arrow(vec![parser_of(Type::var(t))], parser_of(Type::var(t)))
        };
        registry.register_poly_public_alias(alias, canonical, vec![t], ty)?;
    }

    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.parser.map",
        "std.parse.map",
        vec![t, u],
        Type::arrow(
            vec![
                parser_of(Type::var(t)),
                Type::arrow(vec![Type::var(t)], Type::var(u)),
            ],
            parser_of(Type::var(u)),
        ),
    )?;

    let t = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.parser.or",
        "std.parse.or",
        vec![t],
        Type::arrow(
            vec![parser_of(Type::var(t)), parser_of(Type::var(t))],
            parser_of(Type::var(t)),
        ),
    )?;

    let t = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.parser.recover",
        "std.parse.recover",
        vec![t],
        Type::arrow(
            vec![parser_of(Type::var(t)), parser_of(unit), Type::var(t)],
            parser_of(Type::var(t)),
        ),
    )?;

    let t = registry.next_type_var();
    registry.register_poly_public_alias(
        "std.parse.parser.repeat",
        "std.parse.repeat",
        vec![t],
        Type::arrow(
            vec![parser_of(Type::var(t)), int_ty.clone(), option_of(int_ty)],
            parser_of(list_of(Type::var(t))),
        ),
    )
}

pub(in super::super::super) fn apply_std_parse_position_tokens(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let tuple_of = |left, right| Type::app("Tuple", vec![left, right]);
    let span_ty = Type::app("Span", Vec::new());

    registry.register(
        "std.parse.position",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(span_ty.clone()))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.spanned",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a))],
            parser_of(tuple_of(Type::var(a), span_ty.clone())),
        ),
    )?;
    registry.register(
        "std.parse.span",
        Scheme::simple(Type::arrow(
            vec![
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
                Type::builtin(BuiltinType::Int),
            ],
            span_ty,
        )),
    )?;
    for canonical in [
        "std.parse.lexeme",
        "std.parse.lexeme_with",
        "std.parse.padded",
    ] {
        let a = registry.next_type_var();
        let s = registry.next_type_var();
        let parameters = if canonical == "std.parse.lexeme" {
            vec![parser_of(Type::var(s)), parser_of(Type::var(a))]
        } else if canonical == "std.parse.padded" {
            vec![parser_of(Type::var(a)), parser_of(unit.clone())]
        } else {
            vec![parser_of(Type::var(a)), parser_of(Type::var(s))]
        };
        registry.register_poly(
            canonical,
            if canonical == "std.parse.padded" {
                vec![a]
            } else {
                vec![a, s]
            },
            Type::arrow(parameters, parser_of(Type::var(a))),
        )?;
    }
    registry.register(
        "std.parse.symbol",
        Scheme::simple(Type::arrow(
            vec![parser_of(unit.clone()), str_ty.clone()],
            parser_of(unit.clone()),
        )),
    )?;
    for canonical in ["std.parse.expect_keyword", "std.parse.expect_symbol"] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(vec![str_ty.clone()], parser_of(unit.clone()))),
        )?;
    }
    for (canonical, parser_first) in [
        ("std.parse.symbol_with", false),
        ("std.parse.keyword", true),
        ("std.parse.keyword_with", false),
    ] {
        let parameters = if parser_first {
            vec![parser_of(unit.clone()), str_ty.clone()]
        } else {
            vec![str_ty.clone(), parser_of(unit.clone())]
        };
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(parameters, parser_of(unit.clone()))),
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_std_parse_bytes(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let int = Type::builtin(BuiltinType::Int);
    let bytes = Type::builtin(BuiltinType::Bytes);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let str_ty = Type::builtin(BuiltinType::Str);
    let binary_uint = Type::app("BinaryUInt", Vec::new());
    let int_list = Type::app("List", vec![int.clone()]);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    for (canonical, parameters, output) in [
        ("std.parse.bytes.any", Vec::new(), int.clone()),
        ("std.parse.bytes.byte", vec![int.clone()], int.clone()),
        (
            "std.parse.bytes.byte_range",
            vec![int.clone(), int.clone()],
            int.clone(),
        ),
        ("std.parse.bytes.take", vec![int.clone()], bytes.clone()),
        ("std.parse.bytes.u8", Vec::new(), int.clone()),
        ("std.parse.bytes.u16_be", Vec::new(), int.clone()),
        ("std.parse.bytes.u16_le", Vec::new(), int.clone()),
        ("std.parse.bytes.u32_be", Vec::new(), int.clone()),
        ("std.parse.bytes.u32_le", Vec::new(), int.clone()),
        ("std.parse.bytes.remaining", Vec::new(), int.clone()),
        (
            "std.parse.bytes.signed",
            vec![int.clone(), str_ty.clone()],
            int.clone(),
        ),
        (
            "std.parse.bytes.unsigned_wide",
            vec![int.clone(), str_ty.clone()],
            binary_uint.clone(),
        ),
        (
            "std.parse.bytes.bit_fields",
            vec![bytes.clone(), str_ty.clone(), bool_ty],
            int_list,
        ),
        (
            "std.parse.bytes.bit_pattern",
            vec![bytes.clone(), int.clone(), str_ty.clone()],
            Type::builtin(BuiltinType::Unit),
        ),
        ("std.parse.bytes.varint", vec![int.clone()], int.clone()),
        (
            "std.parse.bytes.varint_wide",
            vec![int.clone()],
            binary_uint,
        ),
        ("std.parse.bytes.zigzag", vec![int.clone()], int.clone()),
        ("std.parse.bytes.magic", vec![bytes.clone()], bytes.clone()),
        (
            "std.parse.bytes.crc32",
            vec![int.clone(), str_ty],
            bytes.clone(),
        ),
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(parameters, parser_of(output))),
        )?;
    }
    for canonical in [
        "std.parse.bytes.length_prefixed_u8",
        "std.parse.bytes.length_prefixed_u16_be",
        "std.parse.bytes.length_prefixed_u16_le",
    ] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![parser_of(Type::var(a)), int.clone()],
                parser_of(Type::var(a)),
            ),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.run_bytes",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                bytes.clone(),
                Type::app("RunConfig", Vec::new()),
            ],
            Type::app("ParseResult", vec![Type::var(a)]),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.observe_bytes",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                bytes,
                Type::app("RunConfig", Vec::new()),
            ],
            Type::builtin(BuiltinType::Str),
        ),
    )
}

pub(in super::super::super) fn apply_std_parse_layout(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    canonical: &str,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let mut parameters = vec![Type::app("LayoutProfile", Vec::new())];
    if canonical == "std.parse.layout_token" {
        parameters.push(Type::builtin(BuiltinType::Str));
    }
    registry.register(
        canonical,
        Scheme::simple(Type::arrow(
            parameters,
            Type::app("Parser", vec![Type::builtin(BuiltinType::Unit)]),
        )),
    )
}

pub(in super::super::super) fn apply_std_parse_character_primitives(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let char_ty = Type::builtin(BuiltinType::Char);
    let predicate = Type::arrow(vec![char_ty.clone()], Type::builtin(BuiltinType::Bool));
    let parser_of = |ty| Type::app("Parser", vec![ty]);

    for canonical in ["std.parse.satisfy", "std.parse.char_where"] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(
                vec![predicate.clone()],
                parser_of(char_ty.clone()),
            )),
        )?;
    }
    for canonical in [
        "std.parse.string_case_insensitive",
        "std.parse.unicode_category",
        "std.parse.unicode_script",
        "std.parse.unicode_property",
        "std.parse.one_of",
        "std.parse.none_of",
    ] {
        let result = if canonical == "std.parse.string_case_insensitive" {
            str_ty.clone()
        } else {
            char_ty.clone()
        };
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(vec![str_ty.clone()], parser_of(result))),
        )?;
    }
    for canonical in ["std.parse.take_while", "std.parse.take_while1"] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(
                vec![predicate.clone()],
                parser_of(str_ty.clone()),
            )),
        )?;
    }
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.till",
        vec![a],
        Type::arrow(vec![parser_of(Type::var(a))], parser_of(str_ty.clone())),
    )?;
    for (canonical, parameter, result) in [
        ("std.parse.take", int_ty.clone(), str_ty.clone()),
        ("std.parse.take_codepoints", int_ty.clone(), str_ty.clone()),
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(vec![parameter], parser_of(result))),
        )?;
    }
    registry.register(
        "std.parse.grapheme",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(str_ty))),
    )?;
    for canonical in ["std.parse.line_ending", "std.parse.bol", "std.parse.eol"] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(Vec::new(), parser_of(unit.clone()))),
        )?;
    }
    for canonical in ["std.parse.indent_eq", "std.parse.indent_gt"] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(vec![int_ty.clone()], parser_of(unit.clone()))),
        )?;
    }
    registry.register(
        "std.parse.column",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(int_ty))),
    )?;
    registry.register(
        "std.parse.peek",
        Scheme::simple(Type::arrow(
            Vec::new(),
            parser_of(Type::app("Option", vec![char_ty])),
        )),
    )
}

pub(in super::super::super) fn apply_std_parse_trivia(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);

    for canonical in [
        "std.parse.whitespace",
        "std.parse.spaces0",
        "std.parse.hspace0",
        "std.parse.hspace1",
        "std.parse.vspace0",
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(Vec::new(), parser_of(unit.clone()))),
        )?;
    }
    registry.register(
        "std.parse.comment_line",
        Scheme::simple(Type::arrow(vec![str_ty.clone()], parser_of(unit.clone()))),
    )?;
    registry.register(
        "std.parse.comment_block",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), str_ty, Type::builtin(BuiltinType::Bool)],
            parser_of(unit),
        )),
    )
}

pub(in super::super::super) fn apply_std_parse_skip_many(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let element = registry.next_type_var();
    registry.register_poly(
        "std.parse.skip_many",
        vec![element],
        Type::arrow(vec![parser_of(Type::var(element))], parser_of(unit)),
    )
}

pub(in super::super::super) fn apply_std_parse_config(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let profile = Type::app("ConfigTriviaProfile", Vec::new());

    registry.register(
        "std.parse.config_trivia",
        Scheme::simple(Type::arrow(vec![profile.clone()], parser_of(unit.clone()))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.config_lexeme",
        vec![a],
        Type::arrow(
            vec![profile.clone(), parser_of(Type::var(a))],
            parser_of(Type::var(a)),
        ),
    )?;
    registry.register(
        "std.parse.config_symbol",
        Scheme::simple(Type::arrow(vec![profile, str_ty], parser_of(unit))),
    )
}

pub(in super::super::super) fn apply_std_parse_token_wrappers(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let parser_of = |ty| Type::app("Parser", vec![ty]);

    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.leading",
        vec![a],
        Type::arrow(
            vec![parser_of(unit.clone()), parser_of(Type::var(a))],
            parser_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.parse.token",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a)), parser_of(unit.clone())],
            parser_of(Type::app(
                "Tuple",
                vec![Type::var(a), Type::app("Span", Vec::new())],
            )),
        ),
    )?;
    for (canonical, unit_first) in [("std.parse.trim", true), ("std.parse.trim_with", false)] {
        let a = registry.next_type_var();
        let parameters = if unit_first {
            vec![parser_of(unit.clone()), parser_of(Type::var(a))]
        } else {
            vec![parser_of(Type::var(a)), parser_of(unit.clone())]
        };
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(parameters, parser_of(Type::var(a))),
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_std_parse_identifier_security(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);

    registry.register(
        "std.parse.identifier",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(str_ty.clone()))),
    )?;
    registry.register(
        "std.parse.forbid_bidi_controls",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(unit.clone()))),
    )?;
    Ok(())
}

pub(in super::super::super) fn apply_std_parse_run_config(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let run_config = Type::app("RunConfig", Vec::new());
    let lex_profile = Type::app("LexProfile", Vec::new());
    let recovery_profile = Type::app("RecoveryProfile", Vec::new());
    let parse_limits = Type::app("ParseLimits", Vec::new());
    let identifier_profile = Type::app("IdentifierProfile", Vec::new());
    let recovery_mode = Type::app("RecoveryMode", Vec::new());
    let parser_unit = Type::app("Parser", vec![unit]);
    registry.register(
        "std.parse.run_config.default",
        Scheme::simple(Type::arrow(Vec::new(), run_config.clone())),
    )?;
    registry.register(
        "std.parse.run_config.builder",
        Scheme::simple(Type::arrow(
            Vec::new(),
            Type::app("RunConfigBuilder", Vec::new()),
        )),
    )?;
    for canonical in [
        "std.parse.identifier_profile.unicode",
        "std.parse.identifier_profile.ascii_compat",
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(Vec::new(), identifier_profile.clone())),
        )?;
    }
    for canonical in [
        "std.parse.recovery_mode.fail_fast",
        "std.parse.recovery_mode.collect",
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(Vec::new(), recovery_mode.clone())),
        )?;
    }
    registry.register(
        "std.parse.lex_profile.new",
        Scheme::simple(Type::arrow(
            vec![parser_unit, identifier_profile],
            lex_profile.clone(),
        )),
    )?;
    registry.register(
        "std.parse.recovery_profile.new",
        Scheme::simple(Type::arrow(
            vec![recovery_mode, int_ty.clone()],
            recovery_profile.clone(),
        )),
    )?;
    registry.register(
        "std.parse.recovery_profile.with_sync_token",
        Scheme::simple(Type::arrow(
            vec![recovery_profile.clone(), str_ty],
            recovery_profile.clone(),
        )),
    )?;
    let default_limits = Scheme::simple(Type::arrow(Vec::new(), parse_limits.clone()));
    registry.register("std.parse.parse_limits.default", default_limits.clone())?;
    registry.register_prelude_alias(
        "ParseLimits.default",
        "std.parse.parse_limits.default",
        default_limits,
    )?;
    registry.register(
        "std.parse.parse_limits.new",
        Scheme::simple(Type::arrow(
            vec![
                int_ty.clone(),
                int_ty.clone(),
                int_ty.clone(),
                int_ty.clone(),
                int_ty,
            ],
            parse_limits.clone(),
        )),
    )?;
    for (canonical, profile) in [
        ("std.parse.run_config.with_lex", lex_profile),
        ("std.parse.run_config.with_recovery", recovery_profile),
        ("std.parse.run_config.with_limits", parse_limits),
    ] {
        registry.register(
            canonical,
            Scheme::simple(Type::arrow(
                vec![run_config.clone(), profile],
                run_config.clone(),
            )),
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_std_parse_lexer_literals(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let float_ty = Type::builtin(BuiltinType::Float);
    let char_ty = Type::builtin(BuiltinType::Char);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);
    let string_error = Type::app("StringError", Vec::new());
    let parse_error = Type::app("ParseError", Vec::new());
    let span = Type::app("Span", Vec::new());
    let lexer_spec = Type::app("LexerSpec", Vec::new());
    let lexer_output = Type::app("LexerOutput", Vec::new());

    registry.register(
        "std.parse.lexer_spec.decode",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(lexer_spec.clone(), str_ty.clone()),
        )),
    )?;
    registry.register(
        "std.parse.tokenize",
        Scheme::simple(Type::arrow(
            vec![lexer_spec, str_ty.clone(), str_ty.clone()],
            lexer_output.clone(),
        )),
    )?;
    registry.register(
        "std.parse.lexer_output.to_json",
        Scheme::simple(Type::arrow(
            vec![lexer_output, bool_ty.clone()],
            str_ty.clone(),
        )),
    )?;
    registry.register(
        "std.parse.token_any",
        Scheme::simple(parser_of(str_ty.clone())),
    )?;
    registry.register(
        "std.parse.token_kind",
        Scheme::simple(Type::arrow(vec![int_ty.clone()], parser_of(str_ty.clone()))),
    )?;
    registry.register(
        "std.parse.token_lexeme",
        Scheme::simple(Type::arrow(vec![str_ty.clone()], parser_of(str_ty.clone()))),
    )?;
    registry.register(
        "std.parse.token_position",
        Scheme::simple(parser_of(span.clone())),
    )?;
    let token_view = Type::app("TokenView", Vec::new());
    registry.register(
        "std.parse.token_view_any",
        Scheme::simple(parser_of(token_view.clone())),
    )?;
    registry.register(
        "std.parse.token_view_kind",
        Scheme::simple(Type::arrow(
            vec![int_ty.clone()],
            parser_of(token_view.clone()),
        )),
    )?;
    registry.register(
        "std.parse.token_view_lexeme",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            parser_of(token_view.clone()),
        )),
    )?;
    let decoded = registry.next_type_var();
    registry.register_poly(
        "std.parse.token_decode",
        vec![decoded],
        Type::arrow(
            vec![
                parser_of(token_view.clone()),
                Type::arrow(vec![token_view], Type::var(decoded)),
            ],
            parser_of(Type::app("TypedToken", vec![Type::var(decoded)])),
        ),
    )?;

    for (canonical, parameters, result) in [
        ("std.parse.int10", Vec::new(), parser_of(str_ty.clone())),
        (
            "std.parse.int",
            vec![int_ty.clone()],
            parser_of(str_ty.clone()),
        ),
        (
            "std.parse.int_auto",
            Vec::new(),
            parser_of(Type::app("Tuple", vec![int_ty.clone(), str_ty.clone()])),
        ),
        ("std.parse.float", Vec::new(), parser_of(str_ty.clone())),
    ] {
        registry.register(canonical, Scheme::simple(Type::arrow(parameters, result)))?;
    }
    registry.register(
        "std.parse.parse_u64",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), int_ty.clone()],
            result_of(Type::builtin(BuiltinType::UInt), string_error.clone()),
        )),
    )?;
    registry.register(
        "std.parse.parse_f64",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(float_ty, string_error.clone()),
        )),
    )?;
    registry.register(
        "std.parse.parse_i64",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), int_ty.clone()],
            result_of(int_ty.clone(), string_error.clone()),
        )),
    )?;
    registry.register(
        "std.parse.require_nfc",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(str_ty.clone(), string_error),
        )),
    )?;
    registry.register(
        "std.parse.warn_confusable",
        Scheme::simple(Type::arrow(vec![str_ty.clone()], unit)).with_effects(["audit"]),
    )?;
    registry.register(
        "std.parse.numeric_overflow_error",
        Scheme::simple(Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                str_ty.clone(),
                str_ty.clone(),
                int_ty.clone(),
                span.clone(),
            ],
            parse_error.clone(),
        )),
    )?;
    registry.register(
        "std.parse.numeric_parse_error",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), str_ty.clone(), span],
            parse_error,
        )),
    )?;
    for (canonical, parameters, result) in [
        (
            "std.parse.string_lit",
            Vec::new(),
            parser_of(str_ty.clone()),
        ),
        (
            "std.parse.string_raw",
            Vec::new(),
            parser_of(str_ty.clone()),
        ),
        (
            "std.parse.string_raw_hash",
            vec![int_ty],
            parser_of(str_ty.clone()),
        ),
        (
            "std.parse.string_multiline",
            vec![bool_ty],
            parser_of(str_ty.clone()),
        ),
        ("std.parse.char_lit", Vec::new(), parser_of(char_ty)),
    ] {
        registry.register(canonical, Scheme::simple(Type::arrow(parameters, result)))?;
    }
    Ok(())
}
