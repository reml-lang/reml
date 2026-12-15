use super::*;
use chumsky::stream::Stream;

fn before_build_effect_block<'src, B>(
    source: &'src str,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let effect_tag_segment = choice((just(TokenKind::Identifier), just(TokenKind::KeywordUnsafe)))
        .map_with_span(move |_, span: Range<usize>| Ident {
            name: source[span.start..span.end].to_string(),
            span: range_to_span(span),
        });
    let effect_tag = effect_tag_segment
        .then(
            just(TokenKind::Dot)
                .ignore_then(effect_tag_segment)
                .repeated(),
        )
        .map(|(first, rest)| merge_dotted_ident(first, rest));
    let effect_tags = delimited_with_cut(
        TokenKind::LBrace,
        effect_tag
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    );

    let tagged_effect_block_expr = just(TokenKind::KeywordEffect)
        .ignore_then(effect_tags.ignore_then(block_expr.clone()))
        .map_with_span(|body, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::EffectBlock {
                body: Box::new(body),
            },
        });

    choice((
        tagged_effect_block_expr,
        just(TokenKind::KeywordEffect)
            .ignore_then(block_expr.clone())
            .map_with_span(|body, span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::EffectBlock {
                    body: Box::new(body),
                },
            }),
    ))
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    recursive(move |expr| {
        let stmt = expr
            .clone()
            .map_with_span(|expr, span: Range<usize>| super::super::Stmt {
                terminated_with_semicolon: false,
                span: range_to_span(span),
                kind: super::super::StmtKind::Expr {
                    expr: Box::new(expr),
                },
            })
            .then_ignore(just(TokenKind::Semicolon).repeated());
        let raw = super::super::expr_blocks::build_raw_block(&stmt, source);
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            before_build_effect_block(source, &block),
            block,
            super::super::scalar_literals::build_int_literal(source),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    recursive(move |expr| {
        let stmt = expr
            .clone()
            .map_with_span(|expr, span: Range<usize>| super::super::Stmt {
                terminated_with_semicolon: false,
                span: range_to_span(span),
                kind: super::super::StmtKind::Expr {
                    expr: Box::new(expr),
                },
            })
            .then_ignore(just(TokenKind::Semicolon).repeated());
        let raw = super::super::expr_blocks::build_raw_block(&stmt, source);
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            build_effect_block(source, &block),
            block,
            super::super::scalar_literals::build_int_literal(source),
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
fn effect_block_tags_preserve_unsafe_rules_dotted_names_and_choice_order() {
    for input in [
        "effect{}",
        "effect{1}",
        "effect{}{1}",
        "effect{io}{1}",
        "effect{unsafe,io.net,}{1;2}",
        "effect{あ.い}{1}",
        "effect{await}{1}",
        "effect{spawn}{1}",
        "effect{join}{1}",
        "effect{then}{1}",
        "effect{IO}{1}",
        "effect{io.}{1}",
        "effect{,}{1}",
        "effect{unsafe}{",
        "effect{io,io}{1}",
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
                TokenKind::Dot,
                TokenKind::Comma,
                TokenKind::KeywordUnsafe,
                TokenKind::KeywordAwait,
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
fn effect_block_ast_retains_owned_body_and_spans() {
    for input in ["effect{1}", "effect{}{1}", "effect{unsafe,io.net}{1}"] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{errors:?}");
        let ast = ast.unwrap();
        assert_eq!(ast.span, super::super::Span::new(0, input.len() as u32));
        let ExprKind::EffectBlock { body } = ast.kind else {
            panic!("effect block構文木")
        };
        assert_eq!(body.span.end, input.len() as u32);
        let ExprKind::Block { statements, .. } = body.kind else {
            panic!("body構文木")
        };
        assert_eq!(statements.len(), 1);
    }
}
#[test]
fn recursive_effect_blocks_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "effect{unsafe}{".repeat(depth) + "1" + &"}".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "effect{unsafe,io.net}{1;2}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "effect_block");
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
            eprintln!("effect blocks fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
