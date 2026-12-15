use super::*;
use chumsky::stream::Stream;

fn before_build_test_parser<'src, I, E>(
    source: &'src str,
    lower_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let test_parser_ident = lower_ident.try_map(|ident, span| {
        if ident.name == "test_parser" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });

    let case_keyword = lower_ident.try_map(|ident, span| {
        if ident.name == "case" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });

    let case_string = just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let unescaped = parse_string_literal_value(source, span.clone());
        Expr::string(unescaped, range_to_span(span))
    });

    let case_name_and_source = case_string
        .then(
            just(TokenKind::Colon)
                .ignore_then(case_string.cut())
                .or_not(),
        )
        .map(|(first_expr, maybe_second)| match maybe_second {
            Some(second_expr) => (Some(first_expr), second_expr),
            None => (None, first_expr),
        });

    let case_entry = case_keyword
        .ignore_then(case_name_and_source)
        .then_ignore(just(TokenKind::DoubleArrow).cut())
        .then(expr.clone())
        .map_with_span(
            |((name_expr, source_expr), expect_expr), span: Range<usize>| {
                let span = range_to_span(span);
                let key_name = Ident {
                    name: "name".to_string(),
                    span,
                };
                let key_source = Ident {
                    name: "source".to_string(),
                    span,
                };
                let key_expect = Ident {
                    name: "expect".to_string(),
                    span,
                };
                let name_value = match name_expr {
                    Some(expr) => {
                        let some_ident = Ident {
                            name: "Some".to_string(),
                            span,
                        };
                        Expr::call(Expr::identifier(some_ident), vec![expr], span)
                    }
                    None => {
                        let none_ident = Ident {
                            name: "None".to_string(),
                            span,
                        };
                        Expr::identifier(none_ident)
                    }
                };
                let fields = vec![
                    RecordField {
                        key: key_name,
                        value: name_value,
                    },
                    RecordField {
                        key: key_source,
                        value: source_expr,
                    },
                    RecordField {
                        key: key_expect,
                        value: expect_expr,
                    },
                ];
                Expr::literal(
                    Literal {
                        value: LiteralKind::Record {
                            type_name: None,
                            fields,
                        },
                    },
                    span,
                )
            },
        );

    let case_block = just(TokenKind::LBrace)
        .ignore_then(
            case_entry
                .then_ignore(just(TokenKind::Semicolon).or_not())
                .repeated(),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|cases, span: Range<usize>| (cases, range_to_span(span)));

    test_parser_ident
        .then(
            delimited_with_cut(TokenKind::LParen, expr.clone().cut(), TokenKind::RParen)
                .map_with_span(|parser_expr, span: Range<usize>| {
                    (parser_expr, range_to_span(span))
                }),
        )
        .then(case_block.clone())
        .map_with_span(
            |((callee_ident, (parser_expr, _parser_span)), (cases, cases_span)),
             span: Range<usize>| {
                let callee = Expr::identifier(callee_ident);
                let cases_expr = cases_to_list_expr(cases, cases_span);
                Expr::call(callee, vec![parser_expr, cases_expr], range_to_span(span))
            },
        )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    recursive(move |expr| {
        choice((
            before_build_test_parser(source, lower, &expr),
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    recursive(move |expr| {
        choice((
            build_test_parser(source, lower, &expr),
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(
        Range<usize>,
        String,
        Vec<String>,
        Option<TokenKind>,
        Option<&'static str>,
    )>,
);
fn token_stream(input: &str) -> Vec<(TokenKind, Range<usize>)> {
    crate::lexer::lex_source(input)
        .tokens
        .into_iter()
        .map(|token| {
            (
                token.kind,
                token.span.start as usize..token.span.end as usize,
            )
        })
        .collect()
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    let stream = Stream::from_iter(input.len()..input.len(), tokens.iter().cloned());
    let (ast, errors) = if before {
        fixture_before(input).parse_recovery(stream)
    } else {
        fixture_current(input).parse_recovery(stream)
    };
    let errors = errors
        .into_iter()
        .map(|error| {
            let mut expected: Vec<_> = error.expected().map(|token| format!("{token:?}")).collect();
            expected.sort();
            (
                error.span(),
                format!("{:?}", error.reason()),
                expected,
                error.found().copied(),
                error.label(),
            )
        })
        .collect();
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}
#[test]
fn parser_test_grammar_preserves_literal_decoding_case_order_and_error_spans() {
    for input in [
        "test_parser(p){}",
        "test_parser(p){case \"src\" => 1}",
        "test_parser(p){case \"name\":\"src\" => 1; case \"other\" => 2;}",
        "test_parser(あ){case \"名\":\"源\" => あ}",
        "test_parser(p){case \"a\\n\" => 1}",
        "test_parser(p){case \"{x}\" => 1}",
        "test_parser(p){case \"\" => 1}",
        "test_parser(p){case \"name\": => 1}",
        "test_parser(p){case \"src\" 1}",
        "test_parser(p){case \"src\" =>}",
        "test_parser(p){cases \"src\" => 1}",
        "test_parser(p){case 1 => 1}",
        "test_parser(p){case \"src\" => 1;;}",
        "test_parser(p){case \"src\" => 1",
        "test_parser(p){case",
        "test_parser(){ }",
        "test_parser(p { }",
        "test_parser(p)",
        "test_parser(test_parser(p){}){case \"src\"=>1}",
        "test_parser_other(p){}",
    ] {
        let tokens = token_stream(input);
        assert_eq!(
            outcome(input, &tokens, false),
            outcome(input, &tokens, true),
            "{input}"
        );
        for n in 0..=tokens.len() {
            assert_eq!(
                outcome(input, &tokens[..n], false),
                outcome(input, &tokens[..n], true),
                "{input} prefix {n}"
            );
            for tag in [
                TokenKind::Identifier,
                TokenKind::DoubleArrow,
                TokenKind::RParen,
                TokenKind::RBrace,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_eq!(
                    outcome(input, &altered, false),
                    outcome(input, &altered, true),
                    "{input} altered {n} {tag:?}"
                );
            }
        }
    }
}
#[test]
fn parser_test_case_ast_preserves_optional_name_fields_and_spans() {
    for input in [
        "test_parser(p){}",
        "test_parser(p){case \"src\" => 1}",
        "test_parser(p){case \"name\":\"src\" => 1;case \"other\"=>2;}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "call");
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{input}: {errors:?}");
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(0, input.len() as u32)
        );
    }
    let source = Expr::identifier(Ident {
        name: "あ".to_string(),
        span: Span::new(1, 4),
    });
    for name in [None, Some(source.clone())] {
        let span = Span::new(0, 10);
        let name_value = match name.clone() {
            Some(expr) => Expr::call(
                Expr::identifier(Ident {
                    name: "Some".to_string(),
                    span,
                }),
                vec![expr],
                span,
            ),
            None => Expr::identifier(Ident {
                name: "None".to_string(),
                span,
            }),
        };
        let fields = vec![
            RecordField {
                key: Ident {
                    name: "name".to_string(),
                    span,
                },
                value: name_value,
            },
            RecordField {
                key: Ident {
                    name: "source".to_string(),
                    span,
                },
                value: source.clone(),
            },
            RecordField {
                key: Ident {
                    name: "expect".to_string(),
                    span,
                },
                value: source.clone(),
            },
        ];
        let expected = Expr::literal(
            Literal {
                value: LiteralKind::Record {
                    type_name: None,
                    fields,
                },
            },
            span,
        );
        let current = make_case_record(name, source.clone(), source.clone(), 0..10);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_parser_tests_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let mut input = "p".to_string();
                for _ in 0..depth {
                    input = format!("test_parser({input}){{case \"src\"=>1}}");
                }
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "test_parser(p){case \"name\":\"src\" => 1; case \"other\"=>2;}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "call");
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before);
                        assert_eq!(result, expected);
                        std::hint::black_box(result);
                    }
                    let nanos = start.elapsed().as_nanos();
                    if before {
                        a.push(nanos)
                    } else {
                        b.push(nanos)
                    }
                }
            }
            eprintln!("test_parser fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
