use super::*;
use crate::parser::delimited_with_cut;
use chumsky::stream::Stream;

#[test]
fn grouped_with_requires_calls_names_and_a_block() {
    for source in [
        "fn main() = with value as x { x }",
        "fn main() = with open() x { x }",
        "fn main() = with open() as { 1 }",
        "fn main() = with open() as x, other() as y x + y",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

fn before_build_postfix<'src, I, S, E, A>(
    source: &'src str,
    ident_for_expr: I,
    separator: S,
    expr: &E,
    atom: &A,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    #[derive(Clone)]
    enum Postfix {
        Call(Vec<Expr>, Span),
        Field(Ident, Span),
        TupleIndex(u32, Span),
        Index(Expr, Span),
    }

    let named_call_arg = ident_for_expr
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone().cut())
        .map_with_span(|(name, value), span: Range<usize>| {
            Expr::assign(Expr::identifier(name), value, range_to_span(span))
        });

    let call_args = delimited_with_cut(
        TokenKind::LParen,
        choice((named_call_arg, expr.clone()))
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|args, span: Range<usize>| (args, range_to_span(span)));

    let field_ident = choice((
        ident_for_expr,
        just(TokenKind::KeywordActor).map_with_span(|_, span: Range<usize>| Ident {
            name: "actor".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordUse).map_with_span(|_, span: Range<usize>| Ident {
            name: "use".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordNew).map_with_span(|_, span: Range<usize>| Ident {
            name: "new".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordThen).map_with_span(|_, span: Range<usize>| Ident {
            name: "then".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordMatch).map_with_span(|_, span: Range<usize>| Ident {
            name: "match".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordSpawn).map_with_span(|_, span: Range<usize>| Ident {
            name: "spawn".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(|_, span: Range<usize>| Ident {
            name: "join".to_string(),
            span: range_to_span(span),
        }),
    ));

    let tuple_index = just(TokenKind::Dot)
        .ignore_then(
            just(TokenKind::IntLiteral).try_map(|_, span: Range<usize>| {
                let raw = &source[span.start..span.end];
                let normalized = raw.replace('_', "");
                let index = normalized.parse::<u32>().map_err(|_| {
                    Simple::custom(span.clone(), "tuple indexはu32の10進数である必要があります")
                })?;
                Ok((index, range_to_span(span)))
            }),
        )
        .map(|(index, span)| Postfix::TupleIndex(index, span));

    let index_access =
        delimited_with_cut(TokenKind::LBracket, expr.clone().cut(), TokenKind::RBracket)
            .map_with_span(|index, span: Range<usize>| Postfix::Index(index, range_to_span(span)));

    let postfix = choice((
        call_args.map(|(args, span)| Postfix::Call(args, span)),
        index_access,
        tuple_index,
        separator.ignore_then(field_ident).map(|field| {
            let span = field.span;
            Postfix::Field(field, span)
        }),
    ));

    let call_core = atom
        .clone()
        .then(postfix.repeated())
        .map(|(base, postfixes)| {
            postfixes
                .into_iter()
                .fold(base, |acc, postfix| match postfix {
                    Postfix::Call(mut args, span) => {
                        let call_span = args.iter().fold(span_union(acc.span(), span), |s, arg| {
                            span_union(s, arg.span())
                        });
                        if let ExprKind::Identifier(ident) = &acc.kind {
                            if ident.name == "resume" {
                                let value = match args.len() {
                                    0 => Expr::literal(
                                        Literal {
                                            value: LiteralKind::Unit,
                                        },
                                        call_span,
                                    ),
                                    1 => args.pop().unwrap(),
                                    _ => return Expr::call(acc, args, call_span),
                                };
                                return Expr::resume(value, call_span);
                            }
                        }
                        Expr::call(acc, args, call_span)
                    }
                    Postfix::Field(field, span) => {
                        let combined = span_union(acc.span(), span);
                        Expr::field_access(acc, field, combined)
                    }
                    Postfix::TupleIndex(index, span) => {
                        let combined = span_union(acc.span(), span);
                        Expr {
                            span: combined,
                            kind: ExprKind::TupleAccess {
                                target: Box::new(acc),
                                index,
                            },
                        }
                    }
                    Postfix::Index(index, span) => {
                        let combined = span_union(acc.span(), span);
                        Expr {
                            span: combined,
                            kind: ExprKind::Index {
                                target: Box::new(acc),
                                index: Box::new(index),
                            },
                        }
                    }
                })
        })
        .boxed();

    call_core
        .clone()
        .then(
            just(TokenKind::Question)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .repeated(),
        )
        .map(|(base, propagations)| {
            propagations.into_iter().fold(base, |acc, span| {
                let combined = span_union(acc.span(), span);
                Expr {
                    span: combined,
                    kind: ExprKind::Propagate {
                        mode: crate::parser::ast::Propagation::Explicit,
                        expr: Box::new(acc),
                    },
                }
            })
        })
}
fn before_fold_postfix(base: Expr, postfixes: Vec<Postfix>) -> Expr {
    postfixes
        .into_iter()
        .fold(base, |acc, postfix| match postfix {
            Postfix::Call(mut args, span) => {
                let call_span = args.iter().fold(span_union(acc.span(), span), |s, arg| {
                    span_union(s, arg.span())
                });
                if let ExprKind::Identifier(ident) = &acc.kind {
                    if ident.name == "resume" {
                        let value = match args.len() {
                            0 => Expr::literal(
                                Literal {
                                    value: LiteralKind::Unit,
                                },
                                call_span,
                            ),
                            1 => args.pop().unwrap(),
                            _ => return Expr::call(acc, args, call_span),
                        };
                        return Expr::resume(value, call_span);
                    }
                }
                Expr::call(acc, args, call_span)
            }
            Postfix::Field { name, .. } => {
                let combined = span_union(acc.span(), name.span);
                Expr::field_access(acc, name, combined)
            }
            Postfix::TupleIndex(index, span) => {
                let combined = span_union(acc.span(), span);
                Expr {
                    span: combined,
                    kind: ExprKind::TupleAccess {
                        target: Box::new(acc),
                        index,
                    },
                }
            }
            Postfix::Index(index, span) => {
                let combined = span_union(acc.span(), span);
                Expr {
                    span: combined,
                    kind: ExprKind::Index {
                        target: Box::new(acc),
                        index: Box::new(index),
                    },
                }
            }
            Postfix::RecordUpdate(fields, span) => {
                let combined = span_union(acc.span(), span);
                Expr {
                    span: combined,
                    kind: ExprKind::RecordUpdate {
                        target: Box::new(acc),
                        fields,
                    },
                }
            }
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    recursive(move |expr| {
        let atom = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen),
        ))
        .boxed();
        before_build_postfix(source, ident, separator, &expr, &atom)
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let atom = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen),
        ))
        .boxed();
        build_postfix(source, ident, &expr, &atom, &[])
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
fn postfix_grammar_preserves_suffixes_and_resume() {
    for input in [
        "f()",
        "f(1,x:2,)",
        "f(1)[2].0.actor",
        "x.use.new.then.match.spawn.join",
        "x::field",
        "x.1_2",
        "x.4294967296",
        "x.0x10",
        "x[1]",
        "resume()",
        "resume(1)",
        "resume(1,2)",
        "あ(い)[1].う",
        "f(x:)",
        "f(,)",
        "f(1",
        "x[]",
        "x[1",
        "x.",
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
                TokenKind::Colon,
                TokenKind::RParen,
                TokenKind::RBracket,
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
fn postfix_propagation_reports_the_prefix_spelling() {
    let input = "f()??";
    let (_, _, errors) = outcome(input, &token_stream(input), false);
    assert_eq!(errors.len(), 2);
    assert!(errors.iter().all(|error| error.1.contains("`try 式`")));
}
#[test]
fn old_named_argument_separator_is_diagnosed_at_equals() {
    let input = "f(indent = 4)";
    let (ast, errors) = fixture_current(input).parse_recovery(Stream::from_iter(
        input.len()..input.len(),
        token_stream(input).into_iter(),
    ));
    assert!(ast.is_some(), "recover the call for diagnostics");
    assert!(errors.iter().any(|error| {
        error.span() == (9..10)
            && matches!(
                error.reason(),
                chumsky::error::SimpleReason::Custom(message)
                    if message.contains("`:`")
            )
    }));
}

#[test]
fn postfix_ast_preserves_resume_arities_suffix_folding_and_spans() {
    for input in [
        "f()",
        "f(1,x:2,)",
        "f(1)[2].0.actor",
        "x.use.new.then.match.spawn.join",
        "resume()",
        "resume(1)",
        "resume(1,2)",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{input}: {errors:?}");
        let ast = ast.unwrap();
        assert_eq!(ast.span, super::super::Span::new(0, input.len() as u32));
        if input == "resume(1)" {
            let ExprKind::Resume { value } = &ast.kind else {
                panic!("再開式として解析されませんでした");
            };
            assert_eq!(ast.render(), format!("resume({})", value.render()));
        }
    }
    let name = Ident {
        name: "あ".to_string(),
        span: Span::new(1, 4),
    };
    let value = Expr::identifier(name.clone());
    for base in [
        value.clone(),
        Expr::identifier(Ident {
            name: "resume".to_string(),
            span: Span::new(0, 6),
        }),
    ] {
        for postfix in [
            Postfix::Call(vec![], Span::new(4, 6)),
            Postfix::Call(vec![value.clone()], Span::new(4, 7)),
            Postfix::Call(vec![value.clone(), value.clone()], Span::new(4, 8)),
            Postfix::Field {
                name: name.clone(),
                static_access: false,
            },
            Postfix::TupleIndex(2, Span::new(4, 7)),
            Postfix::Index(value.clone(), Span::new(4, 7)),
        ] {
            let expected = before_fold_postfix(base.clone(), vec![postfix.clone()]);
            let current = fold_postfix(base.clone(), postfix);
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
}
#[test]
fn recursive_postfix_expressions_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "f(".repeat(depth) + "1" + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "f(1,x:2,)[3].0.actor";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "field_access");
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
            eprintln!("postfix fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn record_update_uses_dot_brace_and_rejects_legacy_forms() {
    for (source, accepted) in [
        ("fn f() = p.{ x: 1 }", true),
        ("fn f() = make().{ x, y: 2, }", true),
        ("fn f() = p.{ x: 1 }.x", true),
        ("fn f() = p.{ x: 1 }.{ y: 2 }", true),
        ("fn f() = p\n  .{ x: 1 }", true),
        ("fn f() = { let q = p.{ x: 1 }; q }", true),
        ("fn f() = (try get()).{ x: 1 }", true),
        ("fn f() = run() <| |x| { x }", true),
        ("fn f() = run() <| || { 1 }", true),
        ("fn f() = p.{}", false),
        ("fn f() = { ..p, x: 1 }", false),
        ("fn f() = { ..p }", false),
        ("fn f() = { x: 1, ..p }", false),
        ("fn f() = p with { x: 1 }", false),
        ("fn f() = run() with |x| { x }", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn state_writes_are_spelled_write_and_mut_is_not_a_modifier() {
    for (source, accepted) in [
        ("fn f(a: &write int[]) -> Unit !{write} = ()", true),
        ("fn f() -> Unit !{io, write} = ()", true),
        ("type T = { n: int }\nimpl T { fn set(&write self) = () }", true),
        ("type T = { n: int }\nimpl T { fn get(&self) = () }", true),
        ("fn f(a: &mut int[]) = ()", false),
        ("fn f() -> Unit !{mut} = ()", false),
        ("fn f() -> Unit !{io, mut} = ()", false),
        ("type T = { n: int }\nimpl T { fn set(&mut self) = () }", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn typed_bar_lambdas_and_omitted_delimiters_are_rejected() {
    for (source, accepted) in [
        ("fn f() = |x, y| x + y", true),
        ("fn f() = || { 1 }", true),
        ("fn f() = fn(x: int) -> int = x", true),
        ("fn f(x) = match x with | a -> a", true),
        ("fn f(xs) = for x in xs do g(x)", true),
        ("fn f<T>() -> T where T: Show !{io} = g()", true),
        ("fn f() = |x: int| x", false),
        ("fn f() = |x| -> int x", false),
        ("fn f() = || -> int 1", false),
        ("fn f(x) = match x with a -> a", false),
        ("fn f(xs) = for x in xs g(x)", false),
        ("fn f(c) = while c g()", false),
        ("fn f<T>() -> T !{io} where T: Show = g()", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}
