//! Parser composition value operations. Callbacks and host state are handled separately.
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
        "std.parse.do_notation" => match args.as_slice() {
            [MirValue::Closure(build)] => {
                context.allocate(MirValue::Parser(ParserValue::DoNotation(build.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.do_notation argument mismatch",
            )),
        },
        "std.parse.then" | "std.parse.then_with" => match args.as_slice() {
            [MirValue::Parser(left), MirValue::Parser(right)] => {
                context.allocate(MirValue::Parser(ParserValue::Then(
                    Box::new(left.clone()),
                    Box::new(right.clone()),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.then argument mismatch",
            )),
        },
        "std.parse.or" | "std.parse.or_with" => match args.as_slice() {
            [MirValue::Parser(left), MirValue::Parser(right)] => {
                context.allocate(MirValue::Parser(ParserValue::Or(
                    Box::new(left.clone()),
                    Box::new(right.clone()),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.or argument mismatch",
            )),
        },
        "std.parse.preceded" | "std.parse.terminated" => match args.as_slice() {
            [MirValue::Parser(left), MirValue::Parser(right)] => {
                let parser = if name.ends_with("preceded") {
                    ParserValue::SkipL(Box::new(left.clone()), Box::new(right.clone()))
                } else {
                    ParserValue::SkipR(Box::new(left.clone()), Box::new(right.clone()))
                };
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse preceded/terminated argument mismatch",
            )),
        },
        "std.parse.between" | "std.parse.delimited" => match args.as_slice() {
            [MirValue::Parser(open), MirValue::Parser(parser), MirValue::Parser(close)] => context
                .allocate(MirValue::Parser(ParserValue::SkipL(
                    Box::new(open.clone()),
                    Box::new(ParserValue::SkipR(
                        Box::new(parser.clone()),
                        Box::new(close.clone()),
                    )),
                ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse between/delimited argument mismatch",
            )),
        },
        "std.parse.choice" => match args.as_slice() {
            [MirValue::Array(values)] => {
                let alternatives = values
                    .iter()
                    .map(|value| match value {
                        MirValue::Parser(parser) => Ok(parser.clone()),
                        _ => Err(at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.parse.choice requires an array of Parser values",
                        )),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                context.allocate(MirValue::Parser(ParserValue::Choice(alternatives)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.choice argument mismatch",
            )),
        },
        "std.parse.opt" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(
                ParserValue::Optional(Box::new(parser.clone())),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.opt argument mismatch",
            )),
        },
        "std.parse.lookahead" | "std.parse.not_followed_by" => match args.as_slice() {
            [MirValue::Parser(parser)] => {
                let parser = if name.ends_with("not_followed_by") {
                    ParserValue::NotFollowedBy(Box::new(parser.clone()))
                } else {
                    ParserValue::Lookahead(Box::new(parser.clone()))
                };
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse lookahead argument mismatch",
            )),
        },
        "std.parse.repeat" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Int(min), MirValue::Constructor { name, args }]
                if name == "None" || name == "Some" =>
            {
                let min = u32::try_from(*min).map_err(|_| {
                    at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.parse.repeat min is outside UInt32",
                    )
                })?;
                let max = match (name.as_str(), args.as_slice()) {
                    ("None", []) => None,
                    ("Some", [MirValue::Int(max)]) => Some(u32::try_from(*max).map_err(|_| {
                        at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.parse.repeat max is outside UInt32",
                        )
                    })?),
                    _ => {
                        return Err(at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.parse.repeat max Option is malformed",
                        ))
                    }
                };
                if max.is_some_and(|max| max < min) {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.parse.repeat max is smaller than min",
                    ));
                }
                context.allocate(MirValue::Parser(ParserValue::Repeat {
                    parser: Box::new(parser.clone()),
                    min,
                    max,
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.repeat argument mismatch",
            )),
        },
        "std.parse.map" | "std.parse.map_with" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Closure(mapper)] => context.allocate(
                MirValue::Parser(ParserValue::Map(Box::new(parser.clone()), mapper.clone())),
            ),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.map argument mismatch",
            )),
        },
        "std.parse.skip_l"
        | "std.parse.skip_l_with"
        | "std.parse.skip_r"
        | "std.parse.skip_r_with" => match args.as_slice() {
            [MirValue::Parser(left), MirValue::Parser(right)] => {
                let parser = if name.contains("skip_l") {
                    ParserValue::SkipL(Box::new(left.clone()), Box::new(right.clone()))
                } else {
                    ParserValue::SkipR(Box::new(left.clone()), Box::new(right.clone()))
                };
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse skip argument mismatch",
            )),
        },
        "std.parse.skip_many" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(
                ParserValue::SkipMany(Box::new(parser.clone())),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.skip_many argument mismatch",
            )),
        },
        "std.parse.many" | "std.parse.many1" => match args.as_slice() {
            [MirValue::Parser(parser)] => {
                context.allocate(MirValue::Parser(if name.ends_with('1') {
                    ParserValue::Repeat {
                        parser: Box::new(parser.clone()),
                        min: 1,
                        max: None,
                    }
                } else {
                    ParserValue::Many(Box::new(parser.clone()))
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.many argument mismatch",
            )),
        },
        "std.parse.many_till" => match args.as_slice() {
            [MirValue::Parser(item), MirValue::Parser(end)] => {
                context.allocate(MirValue::Parser(ParserValue::ManyTill {
                    item: Box::new(item.clone()),
                    end: Box::new(end.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.many_till argument mismatch",
            )),
        },
        "std.parse.chainl1" | "std.parse.chainr1" => match args.as_slice() {
            [MirValue::Parser(term), MirValue::Parser(operator)] => {
                context.allocate(MirValue::Parser(ParserValue::Chain {
                    term: Box::new(term.clone()),
                    operator: Box::new(operator.clone()),
                    associativity: if name.ends_with("chainl1") {
                        ChainAssociativity::Left
                    } else {
                        ChainAssociativity::Right
                    },
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse chain argument mismatch",
            )),
        },
        "std.parse.op.precedence" => match args.as_slice() {
            [MirValue::Parser(operand), _config] => context.allocate(MirValue::Constructor {
                name: "@PrecedenceBuilder".into(),
                args: vec![
                    MirValue::Parser(operand.clone()),
                    MirValue::Array(Vec::new()),
                ],
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.op.precedence argument mismatch",
            )),
        },
        "std.parse.op.op_builder.new" | "std.parse.op.OpBuilder.new" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "@OpBuilder".into(),
                args: vec![MirValue::Array(Vec::new())],
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.op.OpBuilder.new argument mismatch",
            )),
        },
        "std.parse.sep_by" | "std.parse.sep_by1" => match args.as_slice() {
            [MirValue::Parser(item), MirValue::Parser(separator)] => {
                context.allocate(MirValue::Parser(ParserValue::SepBy {
                    item: Box::new(item.clone()),
                    separator: Box::new(separator.clone()),
                    at_least_one: name.ends_with("sep_by1"),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.sep_by argument mismatch",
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
