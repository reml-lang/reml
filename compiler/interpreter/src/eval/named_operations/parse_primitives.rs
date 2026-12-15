//! Primitive parser value operations that borrow only the diagnostic location and allocator.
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
        "std.parse.ok" => match args.as_slice() {
            [value] => context.allocate(MirValue::Parser(ParserValue::Value(Box::new(
                value.clone(),
            )))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.ok argument mismatch",
            )),
        },
        "std.parse.fail" => match args.as_slice() {
            [MirValue::String(message)] => context.allocate(MirValue::Parser(ParserValue::Fail(
                Box::new(plan_diagnostic(
                    "parse.failed",
                    message.clone(),
                    None,
                    Vec::new(),
                    BTreeMap::new(),
                )),
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.fail argument mismatch",
            )),
        },
        "std.parse.fail_with_expectations" => match args.as_slice() {
            [MirValue::String(message), MirValue::Array(expected), MirValue::String(unexpected)] => {
                let expected = expected
                    .iter()
                    .map(|value| match value {
                        MirValue::String(value) => Ok(Cow::Owned(value.clone())),
                        _ => Err(at_expr(
                            function_name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.parse.fail_with_expectations expected entries must be Str",
                        )),
                    })
                    .collect::<Result<BTreeSet<_>, _>>()?;
                let mut diagnostic = plan_diagnostic(
                    "parse.expected",
                    message.clone(),
                    None,
                    Vec::new(),
                    BTreeMap::new(),
                );
                diagnostic.expected.extend(expected);
                diagnostic.unexpected = Some(unexpected.clone());
                context.allocate(MirValue::Parser(ParserValue::Fail(Box::new(diagnostic))))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.fail_with_expectations argument mismatch",
            )),
        },
        "std.parse.fail_error" => match args.as_slice() {
            [MirValue::Record(error)] => {
                let diagnostic = mir_parse_error_to_plan_diagnostic(error).map_err(|message| {
                    at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        message,
                    )
                })?;
                context.allocate(MirValue::Parser(ParserValue::Fail(Box::new(diagnostic))))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.fail_error argument mismatch",
            )),
        },
        "std.parse.attempt" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(ParserValue::Attempt(
                Box::new(parser.clone()),
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.attempt argument mismatch",
            )),
        },
        "std.parse.cut" => match args.as_slice() {
            [MirValue::Parser(parser)] => {
                context.allocate(MirValue::Parser(ParserValue::Cut(Box::new(parser.clone()))))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.cut argument mismatch",
            )),
        },
        "std.parse.cut_here" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::CutHere)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.cut_here argument mismatch",
            )),
        },
        "std.parse.label" => match args.as_slice() {
            [MirValue::String(name), MirValue::Parser(parser)] => {
                context.allocate(MirValue::Parser(ParserValue::Label {
                    name: name.clone(),
                    parser: Box::new(parser.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.label argument mismatch",
            )),
        },
        "std.parse.label_with" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::String(name)] => {
                context.allocate(MirValue::Parser(ParserValue::Label {
                    name: name.clone(),
                    parser: Box::new(parser.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.label_with argument mismatch",
            )),
        },
        "std.parse.trace" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(parser.clone())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.trace argument mismatch",
            )),
        },
        "std.parse.eof" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Eof)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.eof argument mismatch",
            )),
        },
        "std.parse.bol" | "std.parse.eol" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Boundary(
                if name.ends_with("bol") {
                    TextBoundary::BeginningOfLine
                } else {
                    TextBoundary::EndOfLine
                },
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse bol/eol argument mismatch",
            )),
        },
        "std.parse.line_ending" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::LineEnding)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.line_ending argument mismatch",
            )),
        },
        "std.parse.column" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Column)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.column argument mismatch",
            )),
        },
        "std.parse.indent_eq" | "std.parse.indent_gt" => match args.as_slice() {
            [MirValue::Int(column)] if *column <= i128::from(u32::MAX) => {
                context.allocate(MirValue::Parser(ParserValue::Indent {
                    column: u32::try_from((*column).max(0)).unwrap_or(0),
                    relation: if name.ends_with("indent_eq") {
                        IndentRelation::Equal
                    } else {
                        IndentRelation::Greater
                    },
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.layout.column_invalid",
                "std.parse indentation column must fit u32",
            )),
        },
        "std.parse.layout" => match args.as_slice() {
            [profile] => match decode_layout_profile(profile) {
                Ok(profile) => context.allocate(MirValue::Parser(ParserValue::Layout(profile))),
                Err(message) => Err(at_expr(
                    function_name,
                    expr,
                    "parse.layout.profile_invalid",
                    message,
                )),
            },
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.layout argument mismatch",
            )),
        },
        "std.parse.layout_token" => match args.as_slice() {
            [profile, MirValue::String(token)] => match decode_layout_profile(profile) {
                Ok(profile) => context.allocate(MirValue::Parser(ParserValue::LayoutToken {
                    profile,
                    token: token.clone(),
                })),
                Err(message) => Err(at_expr(
                    function_name,
                    expr,
                    "parse.layout.profile_invalid",
                    message,
                )),
            },
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.layout_token argument mismatch",
            )),
        },
        "std.parse.peek" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Peek)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.peek argument mismatch",
            )),
        },
        "std.parse.space" | "std.parse.spaces0" | "std.parse.hspace0" | "std.parse.hspace1"
        | "std.parse.vspace0" => match args.as_slice() {
            [] => {
                let class = if name.ends_with("hspace0") || name.ends_with("hspace1") {
                    WhitespaceClass::Horizontal
                } else if name.ends_with("vspace0") {
                    WhitespaceClass::Vertical
                } else {
                    WhitespaceClass::Any
                };
                context.allocate(MirValue::Parser(ParserValue::WhitespaceClass {
                    class,
                    min: u32::from(name.ends_with("space") || name.ends_with("hspace1")),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse whitespace argument mismatch",
            )),
        },
        "std.parse.take" | "std.parse.take_codepoints" => match args.as_slice() {
            [MirValue::Int(count)] if *count <= i128::from(u32::MAX) => {
                let count = u32::try_from((*count).max(0)).unwrap_or(0);
                let parser = if name.ends_with("take_codepoints") {
                    ParserValue::TakeCodepoints(count)
                } else {
                    ParserValue::TakeText(count)
                };
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.text.length_invalid",
                "std.parse take length exceeds the supported range",
            )),
        },
        "std.parse.take_while" | "std.parse.take_while1" => match args.as_slice() {
            [MirValue::Closure(predicate)] => {
                context.allocate(MirValue::Parser(ParserValue::TakeWhile {
                    predicate: predicate.clone(),
                    min: u32::from(name.ends_with("take_while1")),
                }))
            }
            [MirValue::String(predicate)] if predicate.starts_with("@callable:") => context
                .allocate(MirValue::Parser(ParserValue::TakeWhileFunction {
                    symbol: predicate[10..].to_owned(),
                    min: u32::from(name.ends_with("take_while1")),
                })),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse take_while argument mismatch",
            )),
        },
        "std.parse.till" => match args.as_slice() {
            [MirValue::Parser(end)] => {
                context.allocate(MirValue::Parser(ParserValue::Till(Box::new(end.clone()))))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.till argument mismatch",
            )),
        },
        "std.parse.grapheme" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Grapheme)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.grapheme argument mismatch",
            )),
        },
        "std.parse.unicode_category"
        | "std.parse.unicode_script"
        | "std.parse.unicode_property" => match args.as_slice() {
            [MirValue::String(value)] => {
                let property = if name.ends_with("unicode_category") {
                    "general_category"
                } else if name.ends_with("unicode_script") {
                    "script"
                } else {
                    "binary"
                };
                let parser = canonical_unicode_ranges(property, value).map_or_else(
                    || {
                        ParserValue::Fail(Box::new(plan_diagnostic(
                            "parse.unicode.class_unknown",
                            format!("unknown Unicode {property} value: {value}"),
                            None,
                            Vec::new(),
                            BTreeMap::from([(
                                "unicode".into(),
                                serde_json::json!({"property": property, "value": value}),
                            )]),
                        )))
                    },
                    |ranges| ParserValue::UnicodeClass {
                        property: property.into(),
                        value: value.clone(),
                        ranges,
                    },
                );
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse unicode class argument mismatch",
            )),
        },
        "std.parse.forbid_bidi_controls" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::ForbidBidiControls)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.forbid_bidi_controls argument mismatch",
            )),
        },
        "std.parse.string" => match args.as_slice() {
            [MirValue::String(text)] => {
                context.allocate(MirValue::Parser(ParserValue::Literal(text.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string argument mismatch",
            )),
        },
        "std.parse.string_case_insensitive" => match args.as_slice() {
            [MirValue::String(text)] => context.allocate(MirValue::Parser(
                ParserValue::CaseInsensitiveLiteral(text.clone()),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string_case_insensitive argument mismatch",
            )),
        },
        "std.parse.char" => match args.as_slice() {
            [MirValue::Char(value)] => context.allocate(MirValue::Parser(ParserValue::CharSet {
                chars: value.to_string(),
                negated: false,
            })),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.char argument mismatch",
            )),
        },
        "std.parse.one_of" | "std.parse.none_of" => match args.as_slice() {
            [MirValue::String(chars)] => context.allocate(MirValue::Parser(ParserValue::CharSet {
                chars: chars.clone(),
                negated: name.ends_with("none_of"),
            })),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse one_of/none_of argument mismatch",
            )),
        },
        "std.parse.satisfy" | "std.parse.char_where" => match args.as_slice() {
            [MirValue::Closure(predicate)] => {
                context.allocate(MirValue::Parser(ParserValue::Satisfy(predicate.clone())))
            }
            [MirValue::String(predicate)] if predicate.starts_with("@callable:") => context
                .allocate(MirValue::Parser(ParserValue::SatisfyFunction(
                    predicate[10..].to_owned(),
                ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.satisfy argument mismatch",
            )),
        },
        "std.parse.position" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Position)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.position argument mismatch",
            )),
        },
        "std.parse.lexeme" | "std.parse.lexeme_with" => match args.as_slice() {
            [MirValue::Parser(first), MirValue::Parser(second)] => {
                let (parser, space) = if name == "std.parse.lexeme" {
                    (second, first)
                } else {
                    (first, second)
                };
                context.allocate(MirValue::Parser(ParserValue::SkipR(
                    Box::new(parser.clone()),
                    Box::new(ParserValue::Optional(Box::new(space.clone()))),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )),
        },
        "std.parse.padded" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Parser(space)] => {
                context.allocate(MirValue::Parser(ParserValue::SkipL(
                    Box::new(space.clone()),
                    Box::new(ParserValue::SkipR(
                        Box::new(parser.clone()),
                        Box::new(space.clone()),
                    )),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.padded argument mismatch",
            )),
        },
        "std.parse.leading" => match args.as_slice() {
            [MirValue::Parser(space), MirValue::Parser(parser)] => {
                context.allocate(MirValue::Parser(ParserValue::SkipL(
                    Box::new(space.clone()),
                    Box::new(parser.clone()),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.leading argument mismatch",
            )),
        },
        "std.parse.trim" | "std.parse.trim_with" => match args.as_slice() {
            [MirValue::Parser(first), MirValue::Parser(second)] => {
                let (space, parser) = if name.ends_with("trim_with") {
                    (second, first)
                } else {
                    (first, second)
                };
                context.allocate(MirValue::Parser(ParserValue::SkipL(
                    Box::new(space.clone()),
                    Box::new(ParserValue::SkipR(
                        Box::new(parser.clone()),
                        Box::new(space.clone()),
                    )),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse trim argument mismatch",
            )),
        },
        "std.parse.identifier" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Identifier)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.identifier argument mismatch",
            )),
        },
        "std.parse.int10" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Int10)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.int10 argument mismatch",
            )),
        },
        "std.parse.int" => match args.as_slice() {
            [MirValue::Int(radix)] => match u8::try_from(*radix)
                .ok()
                .filter(|radix| (2..=36).contains(radix))
            {
                Some(radix) => context.allocate(MirValue::Parser(ParserValue::Integer(radix))),
                None => context.allocate(MirValue::Parser(ParserValue::Fail(Box::new(
                    plan_diagnostic(
                        "parse.plan.invalid_radix",
                        format!("integer radix must be between 2 and 36, got {radix}"),
                        None,
                        Vec::new(),
                        BTreeMap::new(),
                    ),
                )))),
            },
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.int argument mismatch",
            )),
        },
        "std.parse.int_auto" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::IntegerAuto)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.int_auto argument mismatch",
            )),
        },
        "std.parse.float" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Float)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.float argument mismatch",
            )),
        },
        "std.parse.string_lit" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::StringLiteral(
                StringLiteralKind::Escaped,
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string_lit argument mismatch",
            )),
        },
        "std.parse.string_raw" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::StringLiteral(
                StringLiteralKind::Raw { hashes: 0 },
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string_raw argument mismatch",
            )),
        },
        "std.parse.string_raw_hash" => match args.as_slice() {
            [MirValue::Int(hashes)] => {
                match u32::try_from(*hashes).ok().filter(|hashes| *hashes <= 255) {
                    Some(hashes) => context.allocate(MirValue::Parser(ParserValue::StringLiteral(
                        StringLiteralKind::Raw { hashes },
                    ))),
                    None => context.allocate(MirValue::Parser(ParserValue::Fail(Box::new(
                        plan_diagnostic(
                            "parse.plan.literal_hash_limit_exceeded",
                            format!(
                                "raw string hash level must be between 0 and 255, got {hashes}"
                            ),
                            None,
                            Vec::new(),
                            BTreeMap::new(),
                        ),
                    )))),
                }
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string_raw_hash argument mismatch",
            )),
        },
        "std.parse.string_multiline" => match args.as_slice() {
            [MirValue::Bool(dedent)] => context.allocate(MirValue::Parser(
                ParserValue::StringLiteral(StringLiteralKind::Multiline { dedent: *dedent }),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.string_multiline argument mismatch",
            )),
        },
        "std.parse.char_lit" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::CharLiteral)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.char_lit argument mismatch",
            )),
        },
        "std.parse.whitespace" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::Whitespace)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.whitespace argument mismatch",
            )),
        },
        "std.parse.comment_line" => match args.as_slice() {
            [MirValue::String(prefix)] => {
                context.allocate(MirValue::Parser(ParserValue::CommentLine(prefix.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.comment_line argument mismatch",
            )),
        },
        "std.parse.comment_block" => match args.as_slice() {
            [MirValue::String(open), MirValue::String(close), MirValue::Bool(nested)] => context
                .allocate(MirValue::Parser(ParserValue::CommentBlock {
                    open: open.clone(),
                    close: close.clone(),
                    nested: *nested,
                })),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.comment_block argument mismatch",
            )),
        },
        "std.parse.keyword" => match args.as_slice() {
            [MirValue::Parser(trailing), MirValue::String(text)] => {
                context.allocate(MirValue::Parser(ParserValue::Keyword {
                    trailing: Box::new(trailing.clone()),
                    text: text.clone(),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.keyword argument mismatch",
            )),
        },
        "std.parse.expect_keyword" | "std.parse.expect_symbol" => match args.as_slice() {
            [MirValue::String(text)] => {
                let expected = if name.ends_with("expect_keyword") {
                    format!("keyword `{text}`")
                } else {
                    format!("symbol `{text}`")
                };
                context.allocate(MirValue::Parser(ParserValue::Label {
                    name: expected,
                    parser: Box::new(ParserValue::SkipL(
                        Box::new(ParserValue::Literal(text.clone())),
                        Box::new(ParserValue::Value(Box::new(MirValue::Unit))),
                    )),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse expect_keyword/expect_symbol argument mismatch",
            )),
        },
        "std.parse.keyword_with" => match args.as_slice() {
            [MirValue::String(text), MirValue::Parser(trailing)] => {
                context.allocate(MirValue::Parser(ParserValue::Keyword {
                    trailing: Box::new(trailing.clone()),
                    text: text.clone(),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.keyword_with argument mismatch",
            )),
        },
        "std.parse.token" => match args.as_slice() {
            [MirValue::Parser(value), MirValue::Parser(trailing)] => {
                context.allocate(MirValue::Parser(ParserValue::Token {
                    value: Box::new(value.clone()),
                    trailing: Box::new(trailing.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.token argument mismatch",
            )),
        },
        "std.parse.symbol" => match args.as_slice() {
            [MirValue::Parser(trailing), MirValue::String(text)] => {
                context.allocate(MirValue::Parser(ParserValue::Symbol {
                    trailing: Box::new(trailing.clone()),
                    text: text.clone(),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.symbol argument mismatch",
            )),
        },
        "std.parse.symbol_with" => match args.as_slice() {
            [MirValue::String(text), MirValue::Parser(trailing)] => {
                context.allocate(MirValue::Parser(ParserValue::Symbol {
                    trailing: Box::new(trailing.clone()),
                    text: text.clone(),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.symbol_with argument mismatch",
            )),
        },
        "std.parse.rule" => match args.as_slice() {
            [MirValue::String(_), MirValue::Parser(parser)] => {
                context.allocate(MirValue::Parser(parser.clone()))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.rule argument mismatch",
            )),
        },
        "std.parse.rule_with" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::String(_)] => {
                context.allocate(MirValue::Parser(parser.clone()))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.rule_with argument mismatch",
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
