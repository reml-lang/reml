use super::*;
use chumsky::stream::Stream;

fn before_build_top_level_defer<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordDefer)
        .ignore_then(expr.clone().cut())
        .then_ignore(just(TokenKind::Semicolon).repeated())
        .map_with_span(|body, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Defer {
                body: Box::new(body),
            },
        })
        .map(ModuleItem::Expr)
}
fn before_build_top_level_expression<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    expr.clone()
        .then_ignore(just(TokenKind::Semicolon).repeated())
        .map(ModuleItem::Expr)
}
fn before_make_top_level_defer(body: Expr, span: Range<usize>) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::Defer {
            body: Box::new(body),
        },
    }
}
fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    choice((
        before_build_top_level_defer(&expr),
        before_build_top_level_expression(&expr),
    ))
}
fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    choice((
        build_top_level_defer(&expr),
        build_top_level_expression(&expr),
    ))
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
fn observe<P: ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>>>(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    parser: P,
) -> Outcome {
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        input.len()..input.len(),
        tokens.iter().cloned(),
    ));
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
    (
        ast.is_some(),
        serde_json::to_value(ast.map(|item| match item {
            ModuleItem::Expr(expr) => expr,
            _ => panic!("expr以外のitem"),
        }))
        .unwrap(),
        errors,
    )
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}

#[test]
fn top_level_expressions_preserve_cuts_repeated_semicolons_and_error_spans() {
    for input in [
        "1",
        "1;",
        "1;;;",
        "x;",
        "(1);",
        "defer 1",
        "defer 1;",
        "defer x;;",
        "defer (1);",
        "defer",
        "defer ;",
        "defer (",
        "defer (1",
        ";",
        "unknown 1",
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
                TokenKind::KeywordDefer,
                TokenKind::LParen,
                TokenKind::Semicolon,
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
fn top_level_defer_retains_boxed_body_and_span() {
    let ident = super::super::Ident {
        name: "値".into(),
        span: super::super::Span::new(8, 11),
    };
    let body = Expr::identifier(ident);
    let current = make_top_level_defer(body.clone(), 0..19);
    let expected = before_make_top_level_defer(body, 0..19);
    assert_eq!(
        serde_json::to_value(current).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    for input in ["1;;;", "(1);", "defer 1;", "defer x;;", "defer (1);"] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_top_level_expressions_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                for head in ["", "defer "] {
                    let input =
                        head.to_string() + &"(".repeat(depth) + "1" + &")".repeat(depth) + ";;;";
                    let tokens = token_stream(&input);
                    let expected = outcome(&input, &tokens, true);
                    assert!(expected.0, "{input}: {expected:?}");
                    assert_eq!(outcome(&input, &tokens, false), expected);
                }
            }
            let input = "defer ((1));;;";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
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
                    let n = start.elapsed().as_nanos();
                    if before {
                        a.push(n)
                    } else {
                        b.push(n)
                    }
                }
            }
            eprintln!(
                "module_expressions fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
