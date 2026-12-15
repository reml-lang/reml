use super::super::{delimited_with_cut, TypeKind};
use super::*;
use chumsky::stream::Stream;

fn before_build_type_owner_selection<'src, T, I>(
    source: &'src str,
    type_parser_for_expr: &T,
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::KeywordType)
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::RParen).cut())
        .then_ignore(choice((just(TokenKind::Dot), just(TokenKind::ColonColon))).cut())
        .then(ident_for_expr.cut())
        .map_with_span(move |_, span: Range<usize>| {
            let source_span = range_to_span(span.clone());
            Expr::identifier(Ident {
                name: source[span.start..span.end].to_string(),
                span: source_span,
            })
        })
}
fn before_build_witness_owner_selection<'src, I, T, N>(
    lower_ident: I,
    type_parser_for_expr: &T,
    ident_for_expr: N,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let via_keyword = lower_ident.try_map(|ident, span| {
        if ident.name == "via" {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });
    via_keyword
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::KeywordFor).cut())
        .then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::RParen).cut())
        .then_ignore(just(TokenKind::ColonColon).cut())
        .then(ident_for_expr.cut())
        .map_with_span(|((trait_ref, self_type), item), span: Range<usize>| Expr {
            kind: ExprKind::WitnessSelection {
                trait_ref: Box::new(trait_ref),
                self_type: Box::new(self_type),
                item,
            },
            span: range_to_span(span),
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let ty = recursive(|ty| {
        choice((
            ident.map(|name| TypeAnnot {
                span: name.span,
                kind: super::super::TypeKind::Ident { name },
                annotation_kind: None,
            }),
            delimited_with_cut(
                TokenKind::LParen,
                ty.separated_by(just(TokenKind::Comma)).allow_trailing(),
                TokenKind::RParen,
            )
            .map_with_span(|types, span: Range<usize>| TypeAnnot {
                span: range_to_span(span),
                kind: super::super::TypeKind::Tuple {
                    elements: types
                        .into_iter()
                        .map(|ty| super::super::TypeTupleElement { label: None, ty })
                        .collect(),
                },
                annotation_kind: None,
            }),
        ))
    });
    choice((
        before_build_type_owner_selection(source, &ty, ident),
        before_build_witness_owner_selection(lower, &ty, ident),
    ))
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let ty = recursive(|ty| {
        choice((
            ident.map(|name| TypeAnnot {
                span: name.span,
                kind: super::super::TypeKind::Ident { name },
                annotation_kind: None,
            }),
            delimited_with_cut(
                TokenKind::LParen,
                ty.separated_by(just(TokenKind::Comma)).allow_trailing(),
                TokenKind::RParen,
            )
            .map_with_span(|types, span: Range<usize>| TypeAnnot {
                span: range_to_span(span),
                kind: super::super::TypeKind::Tuple {
                    elements: types
                        .into_iter()
                        .map(|ty| super::super::TypeTupleElement { label: None, ty })
                        .collect(),
                },
                annotation_kind: None,
            }),
        ))
    });
    choice((
        build_type_owner_selection(&ty, ident),
        build_witness_owner_selection(lower, &ty, ident),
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
fn owner_selection_preserves_compatibility_and_via_rules_and_error_spans() {
    for input in [
        "type(Int).item",
        "type(Int)::item",
        "type ( Int ) :: item",
        "type(あ)::項目",
        "type(Self)::self",
        "type()::item",
        "type(Int::item",
        "type(Int)item",
        "type(Int)::",
        "type Int)::item",
        "via(Show for Int)::show",
        "via ( Show for Int ) :: show",
        "via(示す for 整数)::項目",
        "via(Show for Self)::self",
        "via(Show Int)::show",
        "via(Show for)::show",
        "via( for Int)::show",
        "via(Show for Int)show",
        "via(Show for Int)::",
        "via_else(Show for Int)::show",
        "via(Show for Int).show",
    ] {
        let tokens = token_stream(input);
        let check_grammar = |tokens: &[_]| {
            let (before_parsed, _, before_errors) = outcome(input, tokens, false);
            let (after_parsed, _, after_errors) = outcome(input, tokens, true);
            assert_eq!((before_parsed, before_errors), (after_parsed, after_errors));
        };
        check_grammar(&tokens);
        for n in 0..=tokens.len() {
            check_grammar(&tokens[..n]);
            for tag in [
                TokenKind::Identifier,
                TokenKind::KeywordFor,
                TokenKind::RParen,
                TokenKind::ColonColon,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                check_grammar(&altered);
            }
        }
    }
}
#[test]
fn owner_selection_preserves_type_and_witness_fields_and_spans() {
    for (input, kind) in [
        ("type(Int)::item", "type_selection"),
        ("type ( Int ) . item", "type_selection"),
        ("type(あ).項目", "type_selection"),
        ("via(Show for Int)::show", "witness_selection"),
        ("via ( Show for Int ) :: show", "witness_selection"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, false);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], kind);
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
        if let ExprKind::TypeSelection { owner, item } = ast.kind {
            let TypeKind::Ident { name } = owner.kind else {
                panic!("型名が必要です: {owner:?}");
            };
            assert_eq!(
                &input[name.span.start as usize..name.span.end as usize],
                name.name
            );
            assert_eq!(
                &input[item.span.start as usize..item.span.end as usize],
                item.name
            );
        } else {
            assert_eq!(outcome(input, &token_stream(input), true), expected);
        }
    }
    let ident = Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(1, 4),
    };
    let ty = TypeAnnot {
        span: ident.span,
        kind: super::super::TypeKind::Ident {
            name: ident.clone(),
        },
        annotation_kind: None,
    };
    let span = 0..10;
    let expected = Expr {
        kind: ExprKind::WitnessSelection {
            trait_ref: Box::new(ty.clone()),
            self_type: Box::new(ty.clone()),
            item: ident.clone(),
        },
        span: range_to_span(span.clone()),
    };
    let current = make_witness_owner_selection(ty.clone(), ty, ident, span);
    assert_eq!(
        serde_json::to_value(current).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}
#[test]
fn recursive_owner_selections_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = format!(
                    "via(Show for {}Int{})::show",
                    "(".repeat(depth),
                    ")".repeat(depth)
                );
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    expected,
                    "type recursion depth {depth}"
                );
            }
            let input = "via ( Show for Int ) :: show";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "witness_selection");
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
            eprintln!("owners fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
