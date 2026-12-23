use super::*;
use chumsky::stream::Stream;

fn before_build_visible_declaration<'src, A, V, D>(
    attr_list: &A,
    visibility: &V,
    raw_decl: &D,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone().then(raw_decl.clone()))
        .map(|(attrs, (visibility, mut decl))| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl.visibility = visibility;
            decl
        })
}
fn before_build_attributed_declaration<'src, A, D>(
    attr_list: &A,
    raw_decl: &D,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(raw_decl.clone())
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        })
}
fn before_build_const_declaration<'src, Q, T, E>(
    qualified_ident: Q,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordConst)
        .ignore_then(qualified_ident)
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(
            |((name, type_annotation), value), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                span: range_to_span(span),
                kind: DeclKind::Const {
                    comptime: false,
                    name,
                    value,
                    type_annotation,
                },
            },
        )
}
fn before_attach_visible_metadata(
    (attrs, (visibility, mut decl)): (Vec<Attribute>, (Visibility, Decl)),
) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl.visibility = visibility;
    decl
}
fn before_attach_attributes((attrs, mut decl): (Vec<Attribute>, Decl)) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl
}
fn before_make_const_declaration(
    ((name, type_annotation), value): ((Ident, TypeAnnot), Expr),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span),
        kind: DeclKind::Const {
            comptime: false,
            name,
            value,
            type_annotation,
        },
    }
}
fn fixture_before_0<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_ident = super::super::name_paths::build_qualified_ident(ident, separator, tail);
    let raw_decl = before_build_const_declaration(qualified_ident, &type_parser, &expr);
    let visibility = super::super::declaration_leaves::build_visibility();
    before_build_visible_declaration(&attr_list, &visibility, &raw_decl)
}
fn fixture_before_1<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let raw_decl = super::super::binding_declarations::build_let_decl_parser(
        pattern,
        lower,
        params,
        type_parser,
        expr,
    );
    let visibility = super::super::declaration_leaves::build_visibility();
    before_build_visible_declaration(&attr_list, &visibility, &raw_decl)
}
fn fixture_before_2<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let raw_decl =
        super::super::binding_declarations::build_var_decl_parser(pattern, type_parser, expr);
    before_build_attributed_declaration(&attr_list, &raw_decl)
}
fn fixture_current_0<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_ident = super::super::name_paths::build_qualified_ident(ident, separator, tail);
    let raw_decl = build_const_declaration(qualified_ident, &type_parser, &expr);
    let visibility = super::super::declaration_leaves::build_visibility();
    build_visible_declaration(&attr_list, &visibility, &raw_decl)
}
fn fixture_current_1<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let raw_decl = super::super::binding_declarations::build_let_decl_parser(
        pattern,
        lower,
        params,
        type_parser,
        expr,
    );
    let visibility = super::super::declaration_leaves::build_visibility();
    build_visible_declaration(&attr_list, &visibility, &raw_decl)
}
fn fixture_current_2<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let raw_decl =
        super::super::binding_declarations::build_var_decl_parser(pattern, type_parser, expr);
    build_attributed_declaration(&attr_list, &raw_decl)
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
fn observe<P: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>>>(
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
    match (before, mode) {
        (true, 0) => observe(input, tokens, fixture_before_0(input)),
        (true, 1) => observe(input, tokens, fixture_before_1(input)),
        (true, _) => observe(input, tokens, fixture_before_2(input)),
        (false, 0) => observe(input, tokens, fixture_current_0(input)),
        (false, 1) => observe(input, tokens, fixture_current_1(input)),
        (false, _) => observe(input, tokens, fixture_current_2(input)),
    }
}
#[test]
fn value_declarations_preserve_attributes_visibility_const_cuts_and_error_spans() {
    for mode in 0..=2 {
        let inputs = if mode == 0 {
            vec![
                "const VALUE:Int=1",
                "pub const Foo::VALUE:Int=1;",
                "@tag const あ:整数=1",
                "@tag(1) pub const A:Int=1",
                "const A:",
                "const A:Int=",
                "const A:Int 1",
                "const A:Int=(1)",
                "const A:Bag<Int>=1",
                "const A::B:Int=1",
                "const :Int=1",
                "pub const A:Int=1;;",
            ]
        } else if mode == 1 {
            vec![
                "let x=1",
                "pub let x:int=1",
                "@tag let x=1",
                "@tag(1) pub let f(x:Int)->Int=1",
                "let あ:整数=1",
                "let f()=1",
                "let x:",
                "let x=",
                "let f(x:)=1",
                "let x:int=(1)",
                "let =1",
                "@tag( let x=1",
            ]
        } else {
            vec![
                "var x=1",
                "var x:Int=1",
                "@tag var x=1",
                "@tag(1) var あ:整数=1",
                "pub var x=1",
                "var x:",
                "var x=",
                "var :Int=1",
                "var x:Int=(1)",
                "var x:Bag<Int>=1",
                "@tag( var x=1",
                "var x:Int=1;",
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
                    TokenKind::At,
                    TokenKind::Colon,
                    TokenKind::Assign,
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
fn value_declaration_ast_preserves_empty_attributes_visibility_and_const_fields() {
    let name = Ident {
        name: "値".into(),
        span: super::super::Span::new(2, 5),
    };
    let ty = TypeAnnot {
        kind: super::super::TypeKind::Ident { name: name.clone() },
        span: name.span,
        annotation_kind: None,
    };
    let value = Expr::identifier(name.clone());
    let seed = Attribute {
        name: Ident {
            name: "seed".into(),
            span: name.span,
        },
        args: vec![value.clone()],
        span: name.span,
    };
    let attached = Attribute {
        name: Ident {
            name: "attached".into(),
            span: name.span,
        },
        args: vec![],
        span: name.span,
    };
    let parts = ((name.clone(), ty.clone()), value.clone());
    let expected = before_make_const_declaration(parts.clone(), 0..25);
    let const_decl =
        make_const_declaration((((false, name.clone()), ty.clone()), value.clone()), 0..25);
    assert_eq!(const_decl.span, super::super::Span::new(0, 25));
    assert_eq!(const_decl.visibility, Visibility::Private);
    assert!(const_decl.attrs.is_empty());
    assert_eq!(
        serde_json::to_value(&const_decl).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    for seed_attrs in [vec![], vec![seed.clone()]] {
        for attrs in [vec![], vec![attached.clone()]] {
            for original_visibility in [Visibility::Private, Visibility::Public] {
                let mut decl = const_decl.clone();
                decl.attrs = seed_attrs.clone();
                decl.visibility = original_visibility.clone();
                let expected = before_attach_attributes((attrs.clone(), decl.clone()));
                let actual = attach_attributes((attrs.clone(), decl.clone()));
                assert_eq!(actual.visibility, original_visibility);
                assert_eq!(
                    actual.attrs.len(),
                    if attrs.is_empty() {
                        seed_attrs.len()
                    } else {
                        attrs.len()
                    }
                );
                assert_eq!(
                    serde_json::to_value(actual).unwrap(),
                    serde_json::to_value(expected).unwrap()
                );
                for visibility in [Visibility::Private, Visibility::Public] {
                    let expected = before_attach_visible_metadata((
                        attrs.clone(),
                        (visibility.clone(), decl.clone()),
                    ));
                    let actual = attach_visible_metadata((
                        attrs.clone(),
                        (visibility.clone(), decl.clone()),
                    ));
                    assert_eq!(actual.visibility, visibility);
                    assert_eq!(actual.span, decl.span);
                    assert_eq!(
                        serde_json::to_value(actual).unwrap(),
                        serde_json::to_value(expected).unwrap()
                    );
                }
            }
        }
    }
    for (mode, input) in [
        (0, "@tag pub const A:Int=1;"),
        (1, "pub let f(x:Int)->Int=1"),
        (2, "@tag var x:Int=1"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, mode);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false, mode), expected);
    }
}
#[test]
fn recursive_value_declarations_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "const A:".to_string()
                    + &"Bag<".repeat(depth)
                    + "Int"
                    + &"> ".repeat(depth)
                    + "="
                    + &"(".repeat(depth)
                    + "1"
                    + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true, 0);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false, 0), expected);
            }
            let input = "@tag(1) pub const A:Bag<Int> = 1;";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true, 0);
            assert!(expected.0);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before, 0);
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
            eprintln!("values fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
