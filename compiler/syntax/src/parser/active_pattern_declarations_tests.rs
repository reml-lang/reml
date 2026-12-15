use super::*;
use chumsky::stream::Stream;

fn before_build_active_pattern_declaration<'src, A, V, H, P, E>(
    attr_list: &A,
    visibility: &V,
    active_pattern_head: H,
    params: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, ActivePatternDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, (Ident, bool), Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then(active_pattern_head)
        .then(params.clone())
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .map_with_span(
            |((((attrs, visibility), (name, is_partial)), params), body), span: Range<usize>| {
                ActivePatternDecl {
                    name,
                    is_partial,
                    params,
                    body,
                    span: range_to_span(span),
                    attrs,
                    visibility,
                }
            },
        )
}
fn before_build_active_pattern_head<'src, P, I>(
    pattern_keyword: P,
    ident: I,
) -> impl ChumskyParser<TokenKind, (Ident, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
{
    pattern_keyword.ignore_then(
        just(TokenKind::LParen)
            .ignore_then(just(TokenKind::Bar))
            .ignore_then(ident)
            .then(
                just(TokenKind::Bar)
                    .ignore_then(just(TokenKind::Underscore))
                    .ignore_then(just(TokenKind::Bar))
                    .to(true)
                    .or(just(TokenKind::Bar).to(false)),
            )
            .then_ignore(just(TokenKind::RParen)),
    )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ActivePatternDecl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let keyword = super::super::identifiers::build_context_keyword(
        lower,
        "pattern",
        TokenKind::KeywordPattern,
    );
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let ty = ident.map(|name| super::super::TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let param = super::super::declaration_parameters::build_parameter(&pattern, &ty, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let head = before_build_active_pattern_head(keyword, ident);
    before_build_active_pattern_declaration(&attrs, &visibility, head, &params, &expr)
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ActivePatternDecl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let keyword = super::super::identifiers::build_context_keyword(
        lower,
        "pattern",
        TokenKind::KeywordPattern,
    );
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let ty = ident.map(|name| super::super::TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let param = super::super::declaration_parameters::build_parameter(&pattern, &ty, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let head = build_active_pattern_head(keyword, ident);
    build_active_pattern_declaration(&attrs, &visibility, head, &params, &expr)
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
fn observe<P: ChumskyParser<TokenKind, ActivePatternDecl, Error = Simple<TokenKind>>>(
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
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}
#[test]
fn active_pattern_full_and_partial_grammar_matches_legacy_parse() {
    for input in [
        "pattern (|Foo|)()=1",
        "pattern (|Foo|_|)(x:Int)=x",
        "@tag pub pattern (|値|_|)(x:Int=1)=x",
        "pattern (|name|)()=1",
        "pattern (|Foo|)(x)=x",
        "pattern (|Foo|_|)()=(1)",
        "pattern",
        "pattern (",
        "pattern (|",
        "pattern (|Foo",
        "pattern (|Foo|_)",
        "pattern (|Foo|_||)",
        "pattern (|Foo|)()",
        "pattern (|Foo|)()=",
        "pattern (|Foo|)(x:)=1",
        "pattern (|Foo|)(x,)=x",
        "fn (|Foo|)()=1",
        "@tag pattern (|Foo|)()=1",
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
                TokenKind::Underscore,
                TokenKind::Bar,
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
fn active_pattern_ast_retains_kind_and_metadata() {
    for (input, partial) in [
        ("pattern (|Foo|)()=1", false),
        ("pattern (|Foo|_|)(x:Int)=x", true),
        ("@tag pub pattern (|値|_|)(x:Int=1)=x", true),
        ("pattern (|name|)()=1", false),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["is_partial"], partial);
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_active_patterns_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "pattern (|Foo|_|)()=".to_string()
                    + &"(".repeat(depth)
                    + "1"
                    + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "@tag pub pattern (|Foo|_|)(x:Int=1)=x";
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
                "active_patterns fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
