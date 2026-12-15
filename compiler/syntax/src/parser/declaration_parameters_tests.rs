use super::*;
use chumsky::stream::Stream;

fn before_build_parameter<'src, P, T, E>(
    param_pattern: &P,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    param_pattern
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
}
fn before_build_parameters<'src, P>(
    param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        param
            .clone()
            .map(|((pattern, ty), default)| Param {
                external_label: None,
                span: pattern.span,
                pattern,
                type_annotation: ty,
                default,
            })
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
}
fn before_build_params_with_varargs<'src, P>(
    params: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
{
    params.clone().map(|params| (params, false))
}
fn before_build_extern_parameters<'src, P>(
    param: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    let extern_param = param.clone().map(|((pattern, ty), default)| Param {
        external_label: None,
        span: pattern.span,
        pattern,
        type_annotation: ty,
        default,
    });
    let params_no_trailing = extern_param.clone().separated_by(just(TokenKind::Comma));
    let params_with_variadic = params_no_trailing
        .clone()
        .then(
            just(TokenKind::Comma)
                .ignore_then(just(TokenKind::Ellipsis))
                .to(true)
                .or_not(),
        )
        .map(|(params, varargs)| (params, varargs.unwrap_or(false)));
    let params_with_trailing = extern_param
        .clone()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .map(|params| (params, false));
    let variadic_only = just(TokenKind::Ellipsis).to((Vec::new(), true));
    delimited_with_cut(
        TokenKind::LParen,
        choice((variadic_only, params_with_variadic, params_with_trailing)),
        TokenKind::RParen,
    )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    before_build_parameter(&pattern, &ty, &expr)
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    build_parameter(&pattern, &ty, &expr)
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(
        std::ops::Range<usize>,
        String,
        Vec<String>,
        Option<TokenKind>,
        Option<&'static str>,
    )>,
);
fn token_stream(input: &str) -> Vec<(TokenKind, std::ops::Range<usize>)> {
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
fn observe<P: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>>>(
    input: &str,
    tokens: &[(TokenKind, std::ops::Range<usize>)],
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
fn outcome(
    input: &str,
    tokens: &[(TokenKind, std::ops::Range<usize>)],
    before: bool,
    external: bool,
) -> Outcome {
    if before {
        let param = fixture_before(input);
        if external {
            observe(input, tokens, before_build_extern_parameters(&param))
        } else {
            let params = before_build_parameters(&param);
            observe(input, tokens, before_build_params_with_varargs(&params))
        }
    } else {
        let param = fixture_current(input);
        if external {
            observe(input, tokens, build_extern_parameters(&param))
        } else {
            let params = build_parameters(&param);
            observe(input, tokens, build_params_with_varargs(&params))
        }
    }
}
#[test]
fn parameter_grammar_preserves_extern_cuts_varargs_and_error_spans() {
    for external in [false, true] {
        for input in [
            "()",
            "(x)",
            "(x,)",
            "(x: Int)",
            "(x=1)",
            "(x:Int=1,y)",
            "(あ:整数=1,)",
            "(...)",
            "(x,...)",
            "(x,...,)",
            "(...,x)",
            "(,)",
            "(x,,)",
            "(x:",
            "(x=)",
            "(x",
            "(x:Int, y:)",
            "(x:Int,...)",
            "(x,y,)",
            "(x=((1)))",
        ] {
            let tokens = token_stream(input);
            assert_eq!(
                outcome(input, &tokens, false, external),
                outcome(input, &tokens, true, external),
                "{external} {input}"
            );
            for n in 0..=tokens.len() {
                assert_eq!(
                    outcome(input, &tokens[..n], false, external),
                    outcome(input, &tokens[..n], true, external),
                    "{external} {input} prefix {n}"
                );
                for tag in [
                    TokenKind::Identifier,
                    TokenKind::Colon,
                    TokenKind::Ellipsis,
                    TokenKind::RParen,
                    TokenKind::Unknown,
                ] {
                    let mut altered = tokens[..n].to_vec();
                    altered.push((tag, input.len()..input.len()));
                    assert_eq!(
                        outcome(input, &altered, false, external),
                        outcome(input, &altered, true, external),
                        "{external} {input} altered {n} {tag:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn parameter_ast_preserves_fields_pattern_spans_and_varargs() {
    for (external, input, varargs) in [
        (false, "()", false),
        (false, "(x:Int=1,y,)", false),
        (true, "()", false),
        (true, "(...)", true),
        (true, "(x:Int,...)", true),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, external);
        assert!(expected.0, "{external} {input}: {expected:?}");
        assert_eq!(expected.1[1], varargs);
        assert_eq!(outcome(input, &tokens, false, external), expected);
        let param = fixture_current(input);
        let (ast, errors) = if external {
            build_extern_parameters(&param)
                .then_ignore(just(TokenKind::EndOfFile))
                .then_ignore(end())
                .parse_recovery(Stream::from_iter(
                    input.len()..input.len(),
                    tokens.into_iter(),
                ))
        } else {
            let params = build_parameters(&param);
            build_params_with_varargs(&params)
                .then_ignore(just(TokenKind::EndOfFile))
                .then_ignore(end())
                .parse_recovery(Stream::from_iter(
                    input.len()..input.len(),
                    tokens.into_iter(),
                ))
        };
        assert!(errors.is_empty(), "{input}: {errors:?}");
        assert_eq!(serde_json::to_value(ast.unwrap()).unwrap(), expected.1);
    }
    let rejected = "(x,y,)";
    let tokens = token_stream(rejected);
    let expected = outcome(rejected, &tokens, true, true);
    assert!(!expected.0);
    assert_eq!(outcome(rejected, &tokens, false, true), expected);
    let ident = super::super::Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(1, 4),
    };
    let pattern = super::super::Pattern {
        span: ident.span,
        kind: super::super::PatternKind::Var(ident),
    };
    for ty in [
        None,
        Some(TypeAnnot {
            span: pattern.span,
            kind: super::super::TypeKind::Tuple { elements: vec![] },
            annotation_kind: None,
        }),
    ] {
        for default in [
            None,
            Some(Expr::literal(
                super::super::Literal {
                    value: super::super::LiteralKind::Unit,
                },
                pattern.span,
            )),
        ] {
            let expected = Param {
                external_label: None,
                span: pattern.span,
                pattern: pattern.clone(),
                type_annotation: ty.clone(),
                default: default.clone(),
            };
            assert_eq!(
                serde_json::to_value(make_parameter(((pattern.clone(), ty.clone()), default)))
                    .unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
}
#[test]
fn recursive_parameters_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "(x=".to_string() + &"(".repeat(depth) + "1" + &")".repeat(depth) + ")";
                let tokens = token_stream(&input);
                for external in [false, true] {
                    let expected = outcome(&input, &tokens, true, external);
                    assert!(expected.0);
                    assert_eq!(outcome(&input, &tokens, false, external), expected);
                }
            }
            let input = "(x:Int=(1),y,...)";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true, true);
            assert!(expected.0);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before, true);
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
            eprintln!("parameters fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
