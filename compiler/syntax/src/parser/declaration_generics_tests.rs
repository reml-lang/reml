use super::*;
use chumsky::stream::Stream;

fn before_build_generic_parameter<'src, I, T>(
    ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, (Ident, Vec<TypeAnnot>), Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(
            just(TokenKind::Colon)
                .ignore_then(
                    type_parser
                        .clone()
                        .separated_by(just(TokenKind::Plus))
                        .at_least(1),
                )
                .or_not(),
        )
        .map(|(ident, bounds)| (ident, bounds.unwrap_or_default()))
}
fn before_build_generic_parameters<'src, P>(
    generic_param: P,
) -> impl ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, (Ident, Vec<TypeAnnot>), Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_param
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
}
fn before_build_generics<'src, P>(
    generic_params: &P,
) -> impl ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_params.clone().or_not().map(|params| {
        params
            .unwrap_or_default()
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    })
}
fn before_build_function_generics<'src, P>(
    generic_params: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
       + Clone
       + 'src
where
    P: ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_params
        .clone()
        .or_not()
        .try_map(|params, span: Range<usize>| {
            let mut names = Vec::new();
            let mut predicates = Vec::new();
            for (name, bounds) in params.unwrap_or_default() {
                if !bounds.is_empty() {
                    let mut references = Vec::new();
                    for bound in bounds {
                        references.push(TraitRef::from_type_annotation(&bound).ok_or_else(
                            || Simple::custom(span.clone(), "トレイト参照が必要です"),
                        )?);
                    }
                    predicates.push(WherePredicate::TypeBound {
                        target: TypeAnnot {
                            kind: TypeKind::Ident { name: name.clone() },
                            annotation_kind: None,
                            span: name.span,
                        },
                        bounds: references,
                        span: name.span,
                    });
                }
                names.push(name);
            }
            Ok((names, predicates))
        })
}
fn before_build_trait_reference<'src, T>(
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_parser.clone().try_map(|ty, span: Range<usize>| {
        TraitRef::from_type_annotation(&ty).ok_or(Simple::custom(span, "トレイト参照が必要です"))
    })
}
fn before_build_type_bound<'src, T, R>(
    type_parser: &T,
    trait_reference: &R,
) -> impl ChumskyParser<TokenKind, WherePredicate, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_parser
        .clone()
        .then_ignore(just(TokenKind::Colon))
        .then(trait_reference.clone())
        .map_with_span(
            |(target, bound), span: Range<usize>| WherePredicate::TypeBound {
                target,
                bounds: vec![bound],
                span: range_to_span(span),
            },
        )
}
fn before_build_where_clause<'src, P>(
    where_predicate: &P,
) -> impl ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, WherePredicate, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordWhere)
        .ignore_then(
            where_predicate
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .or_not()
        .map(|predicates| predicates.unwrap_or_default())
}
fn before_normalize_function_generics(
    params: Option<GenericParameters>,
    span: Range<usize>,
) -> Result<(Vec<Ident>, Vec<WherePredicate>), Simple<TokenKind>> {
    let mut names = Vec::new();
    let mut predicates = Vec::new();
    for (name, bounds) in params.unwrap_or_default() {
        if !bounds.is_empty() {
            let mut references = Vec::new();
            for bound in bounds {
                references.push(
                    TraitRef::from_type_annotation(&bound)
                        .ok_or_else(|| Simple::custom(span.clone(), "トレイト参照が必要です"))?,
                );
            }
            predicates.push(WherePredicate::TypeBound {
                target: TypeAnnot {
                    kind: TypeKind::Ident { name: name.clone() },
                    annotation_kind: None,
                    span: name.span,
                },
                bounds: references,
                span: name.span,
            });
        }
        names.push(name);
    }
    Ok((names, predicates))
}

fn fixture_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr)
}
fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let ty = fixture_type(source);
    let param = before_build_generic_parameter(ident, &ty);
    before_build_generic_parameters(param)
}
fn where_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src {
    let ty = fixture_type(source);
    let reference = before_build_trait_reference(&ty);
    let bound = before_build_type_bound(&ty, &reference);
    let predicate = bound;
    before_build_where_clause(&predicate)
}
fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let ty = fixture_type(source);
    let param = build_generic_parameter(ident, &ty);
    build_generic_parameters(param)
}
fn where_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src {
    let ty = fixture_type(source);
    let reference = build_trait_reference(&ty);
    let bound = build_type_bound(&ty, &reference);
    let predicate = bound;
    build_where_clause(&predicate)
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
fn observe<O: serde::Serialize, P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>>>(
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
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool, mode: u8) -> Outcome {
    if before {
        if mode == 2 {
            return observe(input, tokens, where_before(input));
        }
        let params = fixture_before(input);
        if mode == 1 {
            observe(input, tokens, before_build_function_generics(&params))
        } else {
            observe(input, tokens, before_build_generics(&params))
        }
    } else {
        if mode == 2 {
            return observe(input, tokens, where_current(input));
        }
        let params = fixture_current(input);
        if mode == 1 {
            observe(input, tokens, build_function_generics(&params))
        } else {
            observe(input, tokens, build_generics(&params))
        }
    }
}
#[test]
fn generics_and_where_clauses_preserve_choice_order_and_error_spans() {
    for mode in 0..=2 {
        let inputs = if mode == 2 {
            vec![
                "",
                "where T: Show",
                "where T: Show,Eq",
                "where Show",
                "where Show<Int>",
                "where T: Show, U: Eq",
                "where T:",
                "where T: ()",
                "where ()",
                "where T: Show,",
                "where T,,",
                "where (Int)",
                "where T: Show<",
                "where あ:表示",
            ]
        } else {
            vec![
                "",
                "<>",
                "<T>",
                "<T,>",
                "<T:Show>",
                "<T:Show+Eq,U>",
                "<あ:表示>",
                "<T:Show<Int>>",
                "<T:()>",
                "<T:1>",
                "<T:Show+>",
                "<T",
                "<T:",
                "<T,,>",
                "<T:Show,U:Eq>",
                "<T:Show+Show<Int>>",
            ]
        };
        for input in inputs {
            let tokens = token_stream(input);
            assert_eq!(
                outcome(input, &tokens, false, mode),
                outcome(input, &tokens, true, mode),
                "{mode} {input}"
            );
            for n in 0..=tokens.len() {
                assert_eq!(
                    outcome(input, &tokens[..n], false, mode),
                    outcome(input, &tokens[..n], true, mode),
                    "{mode} {input} prefix {n}"
                );
                for tag in [
                    TokenKind::Identifier,
                    TokenKind::Plus,
                    TokenKind::Comma,
                    TokenKind::Gt,
                    TokenKind::Unknown,
                ] {
                    let mut altered = tokens[..n].to_vec();
                    altered.push((tag, input.len()..input.len()));
                    assert_eq!(
                        outcome(input, &altered, false, mode),
                        outcome(input, &altered, true, mode),
                        "{mode} {input} altered {n} {tag:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn inline_bounds_preserve_names_predicates_and_error_spans() {
    let name = Ident {
        name: "あ".into(),
        span: super::super::Span::new(2, 5),
    };
    let reference = TypeAnnot {
        span: super::super::Span::new(6, 10),
        kind: TypeKind::Ident {
            name: Ident {
                name: "表示".into(),
                span: super::super::Span::new(6, 10),
            },
        },
        annotation_kind: None,
    };
    for params in [
        None,
        Some(vec![]),
        Some(vec![(name.clone(), vec![])]),
        Some(vec![
            (name.clone(), vec![reference.clone()]),
            (name.clone(), vec![]),
        ]),
    ] {
        let before = before_normalize_function_generics(params.clone(), 1..25).unwrap();
        let current = normalize_function_generics(params, 1..25).unwrap();
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }
    for kind in [
        TypeKind::Tuple { elements: vec![] },
        TypeKind::Literal {
            value: super::super::TypeLiteral::Int {
                value: 1,
                raw: "1".into(),
            },
        },
    ] {
        let rejected = TypeAnnot {
            kind,
            span: name.span,
            annotation_kind: None,
        };
        let params = Some(vec![(name.clone(), vec![reference.clone(), rejected])]);
        let before = before_normalize_function_generics(params.clone(), 1..25).unwrap_err();
        let current = normalize_function_generics(params, 1..25).unwrap_err();
        assert_eq!(current.span(), 1..25);
        assert_eq!(current.span(), before.span());
        assert_eq!(
            format!("{:?}", current.reason()),
            format!("{:?}", before.reason())
        );
        assert_eq!(current.found(), before.found());
    }
    for (input, mode) in [("<T:Show+Eq,U>", 1), ("where T: Show", 2)] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, mode);
        assert!(expected.0);
        assert_eq!(outcome(input, &tokens, false, mode), expected);
    }
}
#[test]
fn recursive_generic_bounds_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input =
                    "<T:".to_string() + &"Show<".repeat(depth) + "Int" + &"> ".repeat(depth) + ">";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true, 1);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false, 1), expected);
            }
            let input = "<T:Show+Eq,U:Show<Int>>";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true, 1);
            assert!(expected.0);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before, 1);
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
            eprintln!("generics fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn where_clause_takes_one_typed_constraint_per_entry() {
    for source in [
        "trait Base {}\nimpl<T> Base for T where T: Base {}",
        "trait Base<T> {}\nimpl<T> Base<T> for T where T: Base<T> {}",
        "fn f<T, U>(x: T, y: U) -> i64 where T: Show, U: Show { 0 }",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
    for source in [
        "fn f<T>(x: T) -> i64 where Show<T> { 0 }",
        "fn f<T>(x: T) -> i64 where Show { 0 }",
        "fn f<T>(x: T) -> i64 where T: Show, Eq { 0 }",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}
