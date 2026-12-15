use super::*;
use chumsky::stream::Stream;

fn before_build_perform<'src, I, E>(
    effect_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let effect_args = delimited_with_cut(
        TokenKind::LParen,
        expr.clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|args, span: Range<usize>| (args, range_to_span(span)));

    just(TokenKind::KeywordPerform)
        .map_with_span(move |_, span: Range<usize>| range_to_span(span))
        .then(effect_ident)
        .then(effect_args.clone())
        .map(|((perform_span, effect), (args, args_span))| {
            let argument = build_effect_argument_expr(args, args_span);
            let effect_span = effect.span;
            let span = span_union(perform_span, span_union(effect_span, args_span));
            Expr::perform(effect, argument, span)
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let segment = super::super::identifiers::build_effect_segment(source, ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let effect_ident = super::super::name_paths::build_effect_ident(segment, separator);
    recursive(move |expr| {
        choice((
            before_build_perform(effect_ident, &expr),
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let segment = super::super::identifiers::build_effect_segment(source, ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let effect_ident = super::super::name_paths::build_effect_ident(segment, separator);
    recursive(move |expr| {
        choice((
            build_perform(effect_ident, &expr),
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
fn perform_grammar_preserves_payload_forms_effect_names_and_error_spans() {
    for input in [
        "perform op()",
        "perform op(1)",
        "perform op(1,2,)",
        "perform std.io.write(1)",
        "perform std::io::write(1)",
        "perform spawn(1)",
        "perform await(1)",
        "perform あ(い)",
        "perform op(,)",
        "perform op(1",
        "perform op(",
        "perform op",
        "perform ()",
        "perform std.()",
        "perform op(1,,2)",
        "perform op(1 2)",
        "perform op(perform nested(1))",
        "perform op(1,perform nested())",
        "perform op(1=2)",
        "perform",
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
                TokenKind::Comma,
                TokenKind::RParen,
                TokenKind::ColonColon,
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
fn perform_ast_preserves_unit_single_value_tuple_and_spans() {
    for input in [
        "perform op()",
        "perform op(1)",
        "perform op(1,2,)",
        "perform std.io.write(1)",
        "perform spawn(1)",
        "perform あ(い)",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "perform_call");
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
    let value = Expr::identifier(Ident {
        name: "あ".to_string(),
        span: Span::new(1, 4),
    });
    for args in [vec![], vec![value.clone()], vec![value.clone(), value]] {
        let span = Span::new(0, 10);
        let expected = match args.len() {
            0 => Expr::literal(
                Literal {
                    value: LiteralKind::Unit,
                },
                span,
            ),
            1 => args[0].clone(),
            _ => Expr::literal(
                Literal {
                    value: LiteralKind::Tuple {
                        elements: args.clone(),
                    },
                },
                span,
            ),
        };
        let current = build_effect_argument_expr(args, span);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_perform_expressions_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "perform op(".repeat(depth) + "1" + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "perform std.io.write(1,perform nested(),)";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "perform_call");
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
            eprintln!("perform fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
