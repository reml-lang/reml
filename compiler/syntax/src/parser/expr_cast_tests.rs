use super::super::{delimited_with_cut, expr_unary};
use super::*;
use chumsky::stream::Stream;

fn before_build_cast_target<'src, U, S, Q>(
    source: &'src str,
    upper_ident: U,
    separator: S,
    qualified_tail_ident: Q,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    recursive(|cast_ty| {
        let upper_target_name = upper_ident
            .then(separator.ignore_then(qualified_tail_ident).repeated())
            .map(|(first, rest)| merge_qualified_ident(first, rest));

        // 比較用の文法にも小文字の基本型を含め、未知の小文字名は引き続き拒否する。
        let primitive = just(TokenKind::Identifier).try_map(move |_, span: Range<usize>| {
            let name = &source[span.clone()];
            match crate::primitive_names::builtin_label(name) {
                Some(_) => Ok(Ident {
                    name: name.into(),
                    span: range_to_span(span),
                }),
                None => Err(Simple::expected_input_found(
                    span,
                    [Some(TokenKind::UpperIdentifier)],
                    Some(TokenKind::Identifier),
                )),
            }
        });
        upper_target_name
            .or(primitive)
            .then(
                cast_ty
                    .clone()
                    .separated_by(just(TokenKind::Comma))
                    .allow_trailing()
                    .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
                    .or_not(),
            )
            .map_with_span(|(name, args), span: Range<usize>| {
                if let Some(args) = args {
                    TypeAnnot {
                        span: range_to_span(span),
                        kind: TypeKind::App { callee: name, args },
                        annotation_kind: None,
                    }
                } else {
                    TypeAnnot {
                        span: name.span,
                        kind: TypeKind::Ident { name },
                        annotation_kind: None,
                    }
                }
            })
    })
}
fn before_build_cast<'src, U, T>(
    unary: &U,
    cast_target: T,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    unary
        .clone()
        .then(
            just(TokenKind::KeywordAs)
                .ignore_then(cast_target.cut())
                .repeated(),
        )
        .map(|(base, casts)| {
            casts.into_iter().fold(base, |expr, target| Expr {
                span: span_union(expr.span(), target.span),
                kind: ExprKind::AsCast {
                    expr: Box::new(expr),
                    target,
                },
            })
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let upper = super::super::identifiers::build_upper_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    recursive(move |expr| {
        let unary = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .boxed();
        let target = before_build_cast_target(source, upper, separator, tail);
        before_build_cast(&expr_unary::build_unary(&unary), target)
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let upper = super::super::identifiers::build_upper_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    recursive(move |expr| {
        let unary = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .boxed();
        let target = build_cast_target(source, upper, separator, tail);
        build_power_operand(&expr_unary::build_unary(&unary), target, &[])
            .map(PowerOperand::into_expression)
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
fn cast_grammar_preserves_allowed_types_chaining_and_error_spans() {
    for input in [
        "x as Int",
        "x as Int as Float",
        "x as Std.Int",
        "x as Std::Int",
        "x as Pair<Int,Float>",
        "x as Wrap<Wrap<Int>>",
        "x as Pair<>",
        "x as Pair<Int,>",
        "あ as Int",
        "x as int",
        "x as i32",
        "x as not_a_builtin",
        "x as (Int)",
        "x as &Int",
        "x as Int | Float",
        "x as Int -> Float",
        "x as",
        "x as Pair<",
        "x as Pair<Int",
        "x as Std.",
        "x as Pair<,>",
        "x as Pair<Int,,Float>",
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
                TokenKind::UpperIdentifier,
                TokenKind::KeywordAs,
                TokenKind::Gt,
                TokenKind::Comma,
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
fn cast_ast_preserves_type_arguments_and_identifier_application_spans() {
    for input in [
        "x as Int",
        "x as Int as Float",
        "x as Std::Int",
        "x as Pair<Int,Float>",
        "x as Pair<>",
        "x as Pair<Int,>",
        "あ as Int",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "as_cast");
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
    let name = Ident {
        name: "Int".to_string(),
        span: super::super::Span::new(1, 4),
    };
    let inner = TypeAnnot {
        span: name.span,
        kind: TypeKind::Ident { name: name.clone() },
        annotation_kind: None,
    };
    for args in [
        None,
        Some(vec![]),
        Some(vec![inner.clone()]),
        Some(vec![inner.clone(), inner]),
    ] {
        let span = 0..10;
        let expected = match args.clone() {
            Some(args) => TypeAnnot {
                span: range_to_span(span.clone()),
                kind: TypeKind::App {
                    callee: name.clone(),
                    args,
                },
                annotation_kind: None,
            },
            None => TypeAnnot {
                span: name.span,
                kind: TypeKind::Ident { name: name.clone() },
                annotation_kind: None,
            },
        };
        let current = make_cast_target(name.clone(), args, span);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_cast_types_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input =
                    "x as ".to_string() + &"Wrap<".repeat(depth) + "Int" + &">".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "x as Pair<Int,Float> as Std::Value";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "as_cast");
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
            eprintln!("cast fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
