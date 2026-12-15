use super::*;
use chumsky::stream::Stream;

fn before_build_nominal_declarations<'src, I, N, T, E, V, A>(
    ident: I,
    type_decl_name: &N,
    type_parser: &T,
    expr: &E,
    visibility: &V,
    attr_list: &A,
) -> (
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
)
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    N: ChumskyParser<TokenKind, DeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
{
    let struct_field = ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((label, ty), default_expr)| TypeRecordField {
            label,
            ty,
            default_expr,
        });

    let struct_body = delimited_with_cut(
        TokenKind::LBrace,
        struct_field
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .or_not()
            .map(|fields| fields.unwrap_or_default()),
        TokenKind::RBrace,
    );

    let struct_decl_body = choice((
        struct_body.clone().map(|fields| (fields, false)),
        just(TokenKind::Semicolon).to((Vec::new(), true)),
    ));

    let struct_decl_raw = visibility
        .clone()
        .then(
            just(TokenKind::KeywordStruct)
                .ignore_then(type_decl_name.clone())
                .then(struct_decl_body),
        )
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(
            |(visibility, ((name, generics), (fields, _has_semicolon))), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility,
                span: range_to_span(span.clone()),
                kind: DeclKind::Struct(StructDecl {
                    name,
                    generics,
                    fields,
                    span: range_to_span(span),
                }),
            },
        );

    let struct_decl = attr_list
        .clone()
        .then(struct_decl_raw.clone())
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        });

    let enum_tuple_element_labeled = ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone())
        .map(|(label, ty)| TypeTupleElement {
            label: Some(label),
            ty,
        });

    let enum_tuple_element = choice((
        enum_tuple_element_labeled,
        type_parser
            .clone()
            .map(|ty| TypeTupleElement { label: None, ty }),
    ));

    let enum_record_field = ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((label, ty), default_expr)| TypeRecordField {
            label,
            ty,
            default_expr,
        });

    let enum_variant_record_payload = delimited_with_cut(
        TokenKind::LBrace,
        enum_record_field
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
    .map(|fields| VariantPayload::Record { fields });

    let enum_variant_tuple_payload = delimited_with_cut(
        TokenKind::LParen,
        enum_tuple_element
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map(|elements| VariantPayload::Tuple { elements });

    let enum_variant_payload = choice((enum_variant_record_payload, enum_variant_tuple_payload));

    let enum_variant = ident
        .then(enum_variant_payload.clone().or_not())
        .map_with_span(|(name, payload), span: Range<usize>| EnumVariant {
            name,
            payload,
            span: range_to_span(span),
        });

    let enum_variant_sep = just(TokenKind::Bar).or(just(TokenKind::Comma));

    let enum_variant_list = enum_variant
        .clone()
        .separated_by(enum_variant_sep)
        .allow_trailing()
        .at_least(1);

    let enum_variants = just(TokenKind::Bar)
        .ignore_then(enum_variant_list.clone())
        .or(enum_variant_list);

    let enum_decl_raw = visibility
        .clone()
        .then(
            just(TokenKind::KeywordEnum)
                .ignore_then(type_decl_name.clone())
                .then_ignore(just(TokenKind::Assign))
                .then(enum_variants),
        )
        .map_with_span(
            |(visibility, ((name, generics), variants)), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility,
                span: range_to_span(span.clone()),
                kind: DeclKind::Enum(EnumDecl {
                    name,
                    generics,
                    variants,
                    span: range_to_span(span),
                }),
            },
        );

    let enum_decl = attr_list
        .clone()
        .then(enum_decl_raw.clone())
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        });

    (struct_decl, enum_decl)
}
fn before_make_struct_declaration(
    (visibility, ((name, generics), (fields, _has_semicolon))): (
        Visibility,
        (DeclarationName, (Vec<TypeRecordField>, bool)),
    ),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Struct(StructDecl {
            name,
            generics,
            fields,
            span: range_to_span(span),
        }),
    }
}

fn before_make_enum_declaration(
    (visibility, ((name, generics), variants)): (Visibility, (DeclarationName, Vec<EnumVariant>)),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Enum(EnumDecl {
            name,
            generics,
            variants,
            span: range_to_span(span),
        }),
    }
}

fn fixture_before<'src>(
    source: &'src str,
) -> (
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
) {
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
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let generics = super::super::declaration_generics::build_generics(&generic);
    let name = super::super::type_declarations::build_type_declaration_name(ident, &generics);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    before_build_nominal_declarations(ident, &name, &type_parser, &expr, &visibility, &attrs)
}

fn fixture_current<'src>(
    source: &'src str,
) -> (
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
) {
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
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let generics = super::super::declaration_generics::build_generics(&generic);
    let name = super::super::type_declarations::build_type_declaration_name(ident, &generics);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    build_nominal_declarations(ident, &name, &type_parser, &expr, &visibility, &attrs)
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
    if before {
        let (a, b) = fixture_before(input);
        if mode == 0 {
            observe(input, tokens, a)
        } else {
            observe(input, tokens, b)
        }
    } else {
        let (a, b) = fixture_current(input);
        if mode == 0 {
            observe(input, tokens, a)
        } else {
            observe(input, tokens, b)
        }
    }
}
#[test]
fn nominal_grammar_preserves_empty_bodies_separator_cuts_and_error_spans() {
    for mode in 0..2 {
        let inputs = if mode == 0 {
            vec![
                "struct Empty{}",
                "struct Empty;",
                "struct Empty;;",
                "pub struct Pair<T>{value:T=1,}",
                "@tag struct あ{値:整数}",
                "struct A",
                "struct A{",
                "struct A{x:",
                "struct A{x:Int=}",
                "struct A{x:Int,,}",
                "struct A{..}",
                "struct A{};",
                "struct A{x:Bag<Int>,y:Int=(1)}",
            ]
        } else {
            vec![
                "enum A=Only",
                "enum A=|Only",
                "enum A=First|Second",
                "enum A=First,Second,",
                "enum A=|First,Second|",
                "enum A=First()|Second{}",
                "pub enum A<T>=|First(T)|Second(value:T)",
                "@tag enum あ=一(整数)|二{値:整数=1}",
                "enum A=",
                "enum A=|",
                "enum A=,",
                "enum A=First(,)",
                "enum A=First(x:)",
                "enum A=First{x:}",
                "enum A=First{x:Int=}",
                "enum A=First{..}",
                "enum A=First(Int,Int,)",
                "enum A=First{x:Int,}",
                "enum A=First||Second",
                "enum A=First((Int))",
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
                    TokenKind::Bar,
                    TokenKind::Comma,
                    TokenKind::RBrace,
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
fn nominal_ast_preserves_fields_semicolon_flags_and_spans() {
    let span = super::super::Span::new(2, 5);
    let name = Ident {
        name: "値".into(),
        span,
    };
    let names = (name.clone(), vec![name.clone()]);
    let ty = TypeAnnot {
        kind: super::super::TypeKind::Ident { name: name.clone() },
        span,
        annotation_kind: None,
    };
    let field = TypeRecordField {
        label: name.clone(),
        ty: ty.clone(),
        default_expr: Some(Expr::identifier(name.clone())),
    };
    for visibility in [Visibility::Private, Visibility::Public] {
        for fields in [vec![], vec![field.clone(), field.clone()]] {
            for has_semicolon in [false, true] {
                let parts = (
                    visibility.clone(),
                    (names.clone(), (fields.clone(), has_semicolon)),
                );
                let expected = before_make_struct_declaration(parts.clone(), 0..30);
                let current = make_struct_declaration(parts, 0..30);
                assert_eq!(current.span, super::super::Span::new(0, 30));
                assert_eq!(
                    serde_json::to_value(current).unwrap(),
                    serde_json::to_value(expected).unwrap()
                );
            }
        }
        for payload in [
            None,
            Some(VariantPayload::Tuple {
                elements: vec![
                    TypeTupleElement {
                        label: Some(name.clone()),
                        ty: ty.clone(),
                    },
                    TypeTupleElement {
                        label: None,
                        ty: ty.clone(),
                    },
                ],
            }),
            Some(VariantPayload::Record {
                fields: vec![field.clone()],
            }),
        ] {
            let variants = vec![EnumVariant {
                name: name.clone(),
                payload,
                span,
            }];
            let parts = (visibility.clone(), (names.clone(), variants));
            let expected = before_make_enum_declaration(parts.clone(), 0..30);
            let current = make_enum_declaration(parts, 0..30);
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
    for (mode, input) in [
        (0, "struct Empty;"),
        (0, "@tag pub struct A<T>{value:T=1,}"),
        (1, "enum A=Only"),
        (1, "enum A=First,Second(Int),"),
        (1, "@tag enum A<T> = First(T)|Second{x:T=1}"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, mode);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false, mode), expected);
    }
}
#[test]
fn recursive_nominal_types_and_defaults_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                for (mode, prefix) in [(0, "struct A {value:"), (1, "enum A = First {value:")] {
                    let input = prefix.to_string()
                        + &"Bag<".repeat(depth)
                        + "Int"
                        + &"> ".repeat(depth)
                        + "="
                        + &"(".repeat(depth)
                        + "1"
                        + &")".repeat(depth)
                        + "}";
                    let tokens = token_stream(&input);
                    let expected = outcome(&input, &tokens, true, mode);
                    assert!(expected.0, "{input}: {expected:?}");
                    assert_eq!(outcome(&input, &tokens, false, mode), expected);
                }
            }
            let input = "@tag pub enum A<T> = First(T)|Second{value:T=1}";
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
            eprintln!(
                "nominal_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
