use super::*;
use chumsky::stream::Stream;

fn before_build_continue_expr<'src>(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::KeywordContinue).map_with_span(|_, span: Range<usize>| Expr {
        span: range_to_span(span),
        kind: ExprKind::Continue,
    })
}

fn before_build_break_expr<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordBreak)
        .ignore_then(expr.clone().or_not())
        .map_with_span(|value, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Break {
                value: value.map(Box::new),
            },
        })
}

fn before_build_return_expr<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordReturn)
        .ignore_then(expr.clone().or_not())
        .map_with_span(|value, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Return {
                value: value.map(Box::new),
            },
        })
}

fn before_build_loop_expr<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordLoop)
        .ignore_then(expr.clone())
        .map_with_span(|body, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Loop {
                body: Box::new(body),
            },
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        choice((
            before_build_continue_expr(),
            before_build_break_expr(&expr),
            before_build_return_expr(&expr),
            before_build_loop_expr(&expr),
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        choice((
            build_continue_expr(),
            build_break_expr(&expr, &[]),
            build_return_expr(&expr, &[]),
            build_loop_expr(&expr),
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
fn jump_and_loop_grammar_preserves_optional_values_required_bodies_and_errors() {
    for input in [
        "continue",
        "break",
        "break 1",
        "return",
        "return あ",
        "loop 1",
        "loop",
        "break return 1",
        "loop break 1",
        "return loop 1",
        "continue 1",
        "break ;",
        "return )",
        "loop )",
        "break 9223372036854775808",
        "return 9223372036854775808",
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
                TokenKind::KeywordBreak,
                TokenKind::KeywordReturn,
                TokenKind::KeywordLoop,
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
fn jump_ast_consumes_input_and_preserves_kind_value_and_spans() {
    for (input, kind) in [
        ("continue", "continue"),
        ("break", "break"),
        ("break 1", "break"),
        ("return", "return"),
        ("return あ", "return"),
        ("loop 1", "loop"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(expected.1["kind"]["kind"], kind);
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(0, input.len() as u32)
        );
    }
}
#[test]
fn recursive_jumps_and_loops_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6, 8] {
                let input = "loop ".repeat(depth) + "return 1";
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "loop return break 1";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "loop");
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
            eprintln!("jumps fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
