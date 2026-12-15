use super::super::delimited_with_cut;
use super::*;
use chumsky::stream::Stream;

fn before_build_unary<'src, C>(call: &C) -> Recursive<'src, TokenKind, Expr, Simple<TokenKind>>
where
    C: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(
        |unary: Recursive<'src, TokenKind, Expr, Simple<TokenKind>>| {
            let prefix_op = choice((
                just(TokenKind::Not).to(UnaryOp::Not),
                just(TokenKind::Minus).to(UnaryOp::Neg),
                just(TokenKind::Star).to(UnaryOp::Deref),
            ))
            .map_with_span(|op, span: Range<usize>| (op, range_to_span(span)));

            let move_keyword = just(TokenKind::KeywordMove);

            let async_expr = just(TokenKind::KeywordAsync)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(move_keyword.or_not())
                .then(unary.clone())
                .map(|((async_span, is_move), inner)| Expr {
                    span: span_union(async_span, inner.span()),
                    kind: ExprKind::Async {
                        body: Box::new(inner),
                        is_move: is_move.is_some(),
                    },
                });

            let await_expr = just(TokenKind::KeywordAwait)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(unary.clone())
                .map(|(await_span, inner)| Expr {
                    span: span_union(await_span, inner.span()),
                    kind: ExprKind::Await {
                        expr: Box::new(inner),
                    },
                });

            let yield_expr = just(TokenKind::KeywordYield)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(unary.clone())
                .map(|(yield_span, inner)| Expr {
                    span: span_union(yield_span, inner.span()),
                    kind: ExprKind::Yield {
                        expr: Box::new(inner),
                    },
                });

            let spawn_expr = just(TokenKind::KeywordSpawn)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(unary.clone())
                .map(|(spawn_span, inner)| Expr {
                    span: span_union(spawn_span, inner.span()),
                    kind: ExprKind::Spawn {
                        expr: Box::new(inner),
                    },
                });

            let join_expr = just(TokenKind::KeywordJoin)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(unary.clone())
                .map(|(join_span, inner)| Expr {
                    span: span_union(join_span, inner.span()),
                    kind: ExprKind::Join {
                        expr: Box::new(inner),
                    },
                });

            let unary_expr = prefix_op.clone().then(unary.clone()).map(|(op, inner)| {
                let (operator, op_span) = op;
                let span = span_union(op_span, inner.span());
                Expr {
                    span,
                    kind: ExprKind::Unary {
                        operator,
                        expr: Box::new(inner),
                    },
                }
            });

            let rec_expr = just(TokenKind::KeywordRec)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(unary.clone())
                .map(|(rec_span, inner)| Expr {
                    span: span_union(rec_span, inner.span()),
                    kind: ExprKind::Rec {
                        expr: Box::new(inner),
                    },
                });

            choice((
                async_expr,
                await_expr,
                yield_expr,
                spawn_expr,
                join_expr,
                rec_expr,
                unary_expr,
                call.clone(),
            ))
        },
    )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let call = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .boxed();
        before_build_unary(&call)
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let call = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .boxed();
        build_unary(&call)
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
            let mut expected: Vec<_> = error
                .expected()
                // 比較対象の旧パーサーにない前置構文の候補を除く。
                .filter(|token| {
                    !matches!(
                        **token,
                        Some(TokenKind::KeywordTry | TokenKind::KeywordUnsafe | TokenKind::Power | TokenKind::Tilde)
                    )
                })
                .map(|token| format!("{token:?}"))
                .collect();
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
fn prefix_try_forms_a_propagation_expression() {
    let input = "try try value";
    let (accepted, ast, errors) = outcome(input, &token_stream(input), false);
    assert!(accepted && errors.is_empty(), "{errors:?}");
    assert_eq!(ast["kind"]["kind"], "propagate");
    assert_eq!(ast["kind"]["expr"]["kind"]["kind"], "propagate");
    assert_eq!(ast["span"]["end"], input.len());
}

#[test]
fn unary_grammar_preserves_prefixes_optional_move_and_error_spans() {
    for input in [
        "async x",
        "async move x",
        "await x",
        "yield x",
        "spawn x",
        "join x",
        "rec x",
        "!x",
        "-1",
        "*x",
        "await async move x",
        "spawn join yield x",
        "rec -!x",
        "await あ",
        "async move",
        "async",
        "await",
        "!",
        "async move move x",
        "await (yield x)",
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
                TokenKind::KeywordMove,
                TokenKind::Not,
                TokenKind::RParen,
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
fn unary_ast_preserves_operator_kind_move_boxed_operands_and_spans() {
    for (input, kind) in [
        ("async x", "async"),
        ("async move x", "async"),
        ("await x", "await"),
        ("yield x", "yield"),
        ("spawn x", "spawn"),
        ("join x", "join"),
        ("rec x", "rec"),
        ("!x", "unary"),
        ("-1", "unary"),
        ("*x", "unary"),
        ("await あ", "await"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], kind);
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
}
#[test]
fn recursive_unary_expressions_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                for prefix in [
                    "async move ",
                    "await ",
                    "yield ",
                    "spawn ",
                    "join ",
                    "rec ",
                    "!",
                ] {
                    let input = prefix.repeat(depth) + "x";
                    let tokens = token_stream(&input);
                    let expected = outcome(&input, &tokens, true);
                    assert!(expected.0);
                    assert_eq!(
                        outcome(&input, &tokens, false),
                        expected,
                        "depth {depth} {prefix}"
                    );
                }
            }
            let input = "await async move spawn join rec !x";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "await");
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
            eprintln!("unary fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
