use super::*;
use chumsky::stream::Stream;

fn before_build_type_declarations<'src, I, N, T, E, V, A>(
    ident: I,
    type_decl_name: &N,
    type_parser: &T,
    expr: &E,
    visibility: &V,
    attr_list: &A,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    N: ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
{
    enum RecordDeclItem {
        Field(Box<TypeRecordField>),
        Rest,
    }

    let record_decl_field = ident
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

    let record_decl_rest = just(TokenKind::DotDot).map(|_| RecordDeclItem::Rest);

    let record_decl_body = delimited_with_cut(
        TokenKind::LBrace,
        choice((
            record_decl_field
                .clone()
                .map(|field| RecordDeclItem::Field(Box::new(field))),
            record_decl_rest,
        ))
        .cut()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing(),
        TokenKind::RBrace,
    )
    .map(|items| {
        let mut fields = Vec::new();
        let mut has_rest = false;
        for item in items {
            match item {
                RecordDeclItem::Field(field) => fields.push(*field),
                RecordDeclItem::Rest => has_rest = true,
            }
        }
        TypeDeclVariantPayload::Record { fields, has_rest }
    })
    .boxed();

    let sum_tuple_element_labeled = ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .map(|(label, ty)| TypeTupleElement {
            label: Some(label),
            ty,
        });

    let sum_tuple_element = choice((
        sum_tuple_element_labeled,
        type_parser
            .clone()
            .map(|ty| TypeTupleElement { label: None, ty }),
    ));

    let sum_variant_tuple_payload = delimited_with_cut(
        TokenKind::LParen,
        sum_tuple_element
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map(|elements| TypeDeclVariantPayload::Tuple { elements });

    let sum_variant_payload = choice((record_decl_body.clone(), sum_variant_tuple_payload)).boxed();

    let sum_variant_no_bar = ident.then(sum_variant_payload.or_not()).map_with_span(
        |(name, payload), span: Range<usize>| TypeDeclVariant {
            name,
            payload,
            span: range_to_span(span),
        },
    );

    let sum_variant = just(TokenKind::Bar).ignore_then(sum_variant_no_bar.clone());

    let sum_body = choice((
        sum_variant.clone().repeated().at_least(1),
        sum_variant_no_bar
            .clone()
            .then(sum_variant.clone().repeated().at_least(1).map(|tail| tail))
            .map(|(head, mut tail)| {
                let mut variants = Vec::with_capacity(tail.len() + 1);
                variants.push(head);
                variants.append(&mut tail);
                variants
            }),
    ))
    .boxed();

    let type_decl_body_alias = just(TokenKind::Assign)
        .map_with_span(|_, span: Range<usize>| span)
        .then(type_parser.clone().cut())
        .map_with_span(|(assign_span, ty), span: Range<usize>| {
            (
                TypeDeclBody::Alias { ty },
                range_to_span(assign_span.start..span.end),
            )
        });

    let type_decl_body_default = just(TokenKind::Assign)
        .map_with_span(|_, span: Range<usize>| span)
        .then(choice((
            just(TokenKind::KeywordNew)
                .ignore_then(type_parser.clone().cut())
                .map(|ty| TypeDeclBody::Newtype { ty }),
            sum_body
                .clone()
                .map(|variants| TypeDeclBody::Sum { variants }),
            type_parser.clone().map(|ty| TypeDeclBody::Alias { ty }),
        )))
        .map_with_span(|(assign_span, body), span: Range<usize>| {
            (body, range_to_span(assign_span.start..span.end))
        });

    let type_alias_decl_raw = visibility
        .clone()
        .then(
            just(TokenKind::KeywordType)
                .ignore_then(just(TokenKind::KeywordAlias))
                .ignore_then(type_decl_name.clone())
                .then(type_decl_body_alias),
        )
        .map_with_span(
            |(visibility, ((name, generics), (body, body_span))), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility,
                span: range_to_span(span.clone()),
                kind: DeclKind::Type {
                    decl: TypeDecl {
                        name,
                        generics,
                        body: Some(body),
                        span: range_to_span(span),
                        body_span: Some(body_span),
                    },
                },
            },
        );

    let type_decl_raw = visibility
        .clone()
        .then(
            just(TokenKind::KeywordType)
                .ignore_then(type_decl_name.clone())
                .then(type_decl_body_default.or_not()),
        )
        .map_with_span(
            |(visibility, ((name, generics), body)), span: Range<usize>| {
                let (body, body_span) = body
                    .map(|(body, body_span)| (Some(body), Some(body_span)))
                    .unwrap_or((None, None));
                Decl {
                    attrs: Vec::new(),
                    visibility,
                    span: range_to_span(span.clone()),
                    kind: DeclKind::Type {
                        decl: TypeDecl {
                            name,
                            generics,
                            body,
                            span: range_to_span(span),
                            body_span,
                        },
                    },
                }
            },
        );

    let type_decl_raw = choice((type_alias_decl_raw, type_decl_raw))
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .boxed();

    attr_list
        .clone()
        .then(type_decl_raw.clone())
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        })
}
fn before_build_type_declaration_name<'src, I, G>(
    ident: I,
    parse_generics: &G,
) -> impl ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(parse_generics.clone())
        .map(|(name, generics)| (name, generics))
}
fn before_make_record_payload(items: Vec<RecordDeclItem>) -> TypeDeclVariantPayload {
    let mut fields = Vec::new();
    let mut has_rest = false;
    for item in items {
        match item {
            RecordDeclItem::Field(field) => fields.push(*field),
            RecordDeclItem::Rest => has_rest = true,
        }
    }
    TypeDeclVariantPayload::Record { fields, has_rest }
}

fn before_make_sum_variants(
    (head, mut tail): (TypeDeclVariant, Vec<TypeDeclVariant>),
) -> Vec<TypeDeclVariant> {
    let mut variants = Vec::with_capacity(tail.len() + 1);
    variants.push(head);
    variants.append(&mut tail);
    variants
}

fn before_make_alias_declaration(
    (visibility, ((name, generics), (body, body_span))): (
        Visibility,
        (TypeDeclarationName, TypeDeclarationBody),
    ),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Type {
            decl: TypeDecl {
                name,
                generics,
                body: Some(body),
                span: range_to_span(span),
                body_span: Some(body_span),
            },
        },
    }
}

fn before_make_plain_declaration(
    (visibility, ((name, generics), body)): (
        Visibility,
        (TypeDeclarationName, Option<TypeDeclarationBody>),
    ),
    span: Range<usize>,
) -> Decl {
    let (body, body_span) = body
        .map(|(body, body_span)| (Some(body), Some(body_span)))
        .unwrap_or((None, None));
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Type {
            decl: TypeDecl {
                name,
                generics,
                body,
                span: range_to_span(span),
                body_span,
            },
        },
    }
}

fn fixture_before<'src>(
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
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let generics = super::super::declaration_generics::build_generics(&generic);
    let name = before_build_type_declaration_name(ident, &generics);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    before_build_type_declarations(ident, &name, &type_parser, &expr, &visibility, &attrs)
}

fn fixture_current<'src>(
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
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let generics = super::super::declaration_generics::build_generics(&generic);
    let name = build_type_declaration_name(ident, &generics);
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    build_type_declarations(ident, &name, &type_parser, &expr, &visibility, &attrs)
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
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}
#[test]
fn type_grammar_preserves_alias_newtype_and_sum_precedence_and_error_spans() {
    for input in [
        "type A",
        "type A<T>",
        "type A=Int",
        "pub type A=Int;",
        "@tag type A=Int",
        "type alias A=Int",
        "type A=new Int",
        "type A=| First | Second",
        "type A=First | Second",
        "type A=Only",
        "type A=| Only",
        "type A=First(Int)|Second",
        "type A=| First(value:Int)|Second(Int,Int,)",
        "type A=| First {value:Int=1,..}|Second",
        "type A=| First {..,..}|Second",
        "type A=| First {}|Second()",
        "type あ<T>=| 一(T)|二",
        "type A=| First {あ:整数}|Second",
        "type A=Int;",
        "type alias A",
        "type A=",
        "type A=new",
        "type A=|",
        "type A=| First(Int",
        "type A=| First {x:",
        "type A=| First {..,x:Int}",
        "type A=| First(value:)",
        "type A=| First |",
        "type A=| First((Int)) | Second",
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
                TokenKind::Bar,
                TokenKind::DotDot,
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
fn named_type(name: &str, span: Span) -> TypeAnnot {
    TypeAnnot {
        kind: super::super::TypeKind::Ident {
            name: Ident {
                name: name.into(),
                span,
            },
        },
        span,
        annotation_kind: None,
    }
}
fn record_items(case: u8) -> Vec<RecordDeclItem> {
    let span = Span::new(2, 5);
    let field = TypeRecordField {
        label: Ident {
            name: "値".into(),
            span,
        },
        ty: named_type("Int", span),
        default_expr: Some(Expr::identifier(Ident {
            name: "seed".into(),
            span,
        })),
    };
    match case {
        0 => vec![],
        1 => vec![RecordDeclItem::Rest],
        2 => vec![RecordDeclItem::Field(Box::new(field))],
        3 => vec![
            RecordDeclItem::Rest,
            RecordDeclItem::Field(Box::new(field.clone())),
            RecordDeclItem::Rest,
            RecordDeclItem::Field(Box::new(field)),
        ],
        _ => unreachable!(),
    }
}
#[test]
fn type_declaration_ast_preserves_record_order_rest_sum_variants_and_spans() {
    for case in 0..4 {
        let current = make_record_payload(record_items(case));
        let expected = before_make_record_payload(record_items(case));
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    let span = Span::new(1, 4);
    let head = TypeDeclVariant {
        name: Ident {
            name: "一".into(),
            span,
        },
        payload: None,
        span,
    };
    let tail = TypeDeclVariant {
        name: Ident {
            name: "二".into(),
            span: Span::new(5, 8),
        },
        payload: Some(make_record_payload(record_items(3))),
        span: Span::new(5, 20),
    };
    for tails in [
        vec![],
        vec![tail.clone()],
        vec![tail.clone(), head.clone(), tail.clone()],
    ] {
        let current = make_sum_variants((head.clone(), tails.clone()));
        assert_eq!(current[0].name.name, "一");
        let expected = before_make_sum_variants((head.clone(), tails));
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    let name = Ident {
        name: "型".into(),
        span,
    };
    let ty = named_type("Int", Span::new(10, 13));
    let bodies = vec![
        TypeDeclBody::Alias { ty: ty.clone() },
        TypeDeclBody::Newtype { ty },
        TypeDeclBody::Sum {
            variants: vec![head, tail],
        },
    ];
    for visibility in [Visibility::Private, Visibility::Public] {
        let names = (name.clone(), vec![name.clone()]);
        let expected =
            before_make_plain_declaration((visibility.clone(), (names.clone(), None)), 0..30);
        let current = make_plain_declaration((visibility.clone(), (names.clone(), None)), 0..30);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        for body in &bodies {
            let body = (body.clone(), Span::new(8, 29));
            let expected = before_make_alias_declaration(
                (visibility.clone(), (names.clone(), body.clone())),
                0..30,
            );
            let current =
                make_alias_declaration((visibility.clone(), (names.clone(), body.clone())), 0..30);
            assert_eq!(current.span, Span::new(0, 30));
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            let expected = before_make_plain_declaration(
                (visibility.clone(), (names.clone(), Some(body.clone()))),
                0..30,
            );
            let current =
                make_plain_declaration((visibility.clone(), (names.clone(), Some(body))), 0..30);
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
    for input in [
        "type A",
        "type alias A=Int;",
        "@tag pub type A = new Int",
        "type A = First(Int) | Second {value:Int,..}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_type_declarations_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "type A = | First {value:".to_string()
                    + &"Bag<".repeat(depth)
                    + "Int"
                    + &"> ".repeat(depth)
                    + "="
                    + &"(".repeat(depth)
                    + "1"
                    + &")".repeat(depth)
                    + ",..} | Second";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "@tag pub type Sum<T> = First(T) | Second {value:T,..}";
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
                "type_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn type_declaration_branches_match_legacy_ast_and_construction_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let tokenize = |input: &str| {
                let mut tokens = token_stream(input);
                assert_eq!(tokens.last().map(|token| token.0), Some(TokenKind::EndOfFile));
                tokens.pop();
                tokens
            };
            // Complete-consumption adapter belongs to this additional harness.
            // Original fixture grammar, token_stream, observe and tests remain unchanged.
            let parse = |input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool| {
                if before {
                    observe(input, tokens, fixture_before(input).then_ignore(end()))
                } else {
                    observe(input, tokens, fixture_current(input).then_ignore(end()))
                }
            };
            let controls: serde_json::Value = serde_json::from_str(r####"[{"label":"plain","group":"branches","private_source":"type Value","source":"type Value\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[],"span":{"start":0,"end":10}},"span":{"start":0,"end":10}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[],"span":{"start":0,"end":10}},"span":{"start":0,"end":10}},"public_substitution_reason":null},{"label":"empty-generics","group":"branches","private_source":"type Value<>","source":"type Value<>\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[],"span":{"start":0,"end":12}},"span":{"start":0,"end":12}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[],"span":{"start":0,"end":12}},"span":{"start":0,"end":12}},"public_substitution_reason":null},{"label":"one-generic","group":"branches","private_source":"type Value<T>","source":"type Value<T>\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":13}},"span":{"start":0,"end":13}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":13}},"span":{"start":0,"end":13}},"public_substitution_reason":null},{"label":"multiple-trailing-generics","group":"branches","private_source":"type Value<T,U,>","source":"type Value<T,U,>\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":16}},"span":{"start":0,"end":16}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":16}},"span":{"start":0,"end":16}},"public_substitution_reason":null},{"label":"generic-bounds-name-projection","group":"branches","private_source":"type Value<T:Show+Eq>","source":"type Value<T:Show+Eq>\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":21}},"span":{"start":0,"end":21}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":21}},"span":{"start":0,"end":21}},"public_substitution_reason":null},{"label":"default-alias","group":"branches","private_source":"type Value<T> =T","source":"type Value<T> =T\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":16},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":15,"end":16}}},"span":{"start":15,"end":16}}},"body_span":{"start":14,"end":16}},"span":{"start":0,"end":16}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":16},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":15,"end":16}}},"span":{"start":15,"end":16}}},"body_span":{"start":14,"end":16}},"span":{"start":0,"end":16}},"public_substitution_reason":null},{"label":"explicit-alias","group":"branches","private_source":"type alias Value<T> =Int","source":"type alias Value<T> =Int\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":11,"end":16}},"generics":[{"name":"T","span":{"start":17,"end":18}}],"span":{"start":0,"end":24},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":21,"end":24}}},"span":{"start":21,"end":24}}},"body_span":{"start":20,"end":24}},"span":{"start":0,"end":24}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":11,"end":16}},"generics":[{"name":"T","span":{"start":17,"end":18}}],"span":{"start":0,"end":24},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":21,"end":24}}},"span":{"start":21,"end":24}}},"body_span":{"start":20,"end":24}},"span":{"start":0,"end":24}},"public_substitution_reason":null},{"label":"public-newtype-semicolon","group":"branches","private_source":"pub type Value<T> =new Int;","source":"pub type Value<T> =new Int;\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"public","kind":{"kind":"type","name":{"name":"Value","span":{"start":9,"end":14}},"generics":[{"name":"T","span":{"start":15,"end":16}}],"span":{"start":0,"end":26},"body":{"kind":"newtype","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":23,"end":26}}},"span":{"start":23,"end":26}}},"body_span":{"start":18,"end":26}},"span":{"start":0,"end":26}},"expected_public_declaration":{"attrs":[],"visibility":"public","kind":{"kind":"type","name":{"name":"Value","span":{"start":9,"end":14}},"generics":[{"name":"T","span":{"start":15,"end":16}}],"span":{"start":0,"end":26},"body":{"kind":"newtype","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":23,"end":26}}},"span":{"start":23,"end":26}}},"body_span":{"start":18,"end":26}},"span":{"start":0,"end":26}},"public_substitution_reason":null},{"label":"attribute-public-alias","group":"branches","private_source":"@tag pub type Value<T> = Int;","source":"pub type Value<T> = Int;\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[{"name":{"name":"tag","span":{"start":1,"end":4}},"args":[],"span":{"start":0,"end":4}}],"visibility":"public","kind":{"kind":"type","name":{"name":"Value","span":{"start":14,"end":19}},"generics":[{"name":"T","span":{"start":20,"end":21}}],"span":{"start":5,"end":28},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":25,"end":28}}},"span":{"start":25,"end":28}}},"body_span":{"start":23,"end":28}},"span":{"start":5,"end":28}},"expected_public_declaration":{"attrs":[],"visibility":"public","kind":{"kind":"type","name":{"name":"Value","span":{"start":9,"end":14}},"generics":[{"name":"T","span":{"start":15,"end":16}}],"span":{"start":0,"end":23},"body":{"kind":"alias","ty":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":20,"end":23}}},"span":{"start":20,"end":23}}},"body_span":{"start":18,"end":23}},"span":{"start":0,"end":23}},"public_substitution_reason":"Retain @tag for private grammar; public attribute validation rejects its target and arguments, so the public normal control omits only that attribute."},{"label":"bar-no-payload","group":"branches","private_source":"type Value<T> = | First | Second","source":"type Value<T> = | First | Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":32},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":18,"end":23}},"span":{"start":18,"end":23}},{"name":{"name":"Second","span":{"start":26,"end":32}},"span":{"start":26,"end":32}}]},"body_span":{"start":14,"end":32}},"span":{"start":0,"end":32}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":32},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":18,"end":23}},"span":{"start":18,"end":23}},{"name":{"name":"Second","span":{"start":26,"end":32}},"span":{"start":26,"end":32}}]},"body_span":{"start":14,"end":32}},"span":{"start":0,"end":32}},"public_substitution_reason":null},{"label":"unbarred-tuple","group":"branches","private_source":"type Value<T,U> =First(T,U,) | Second","source":"type Value<T,U> =First(T,U,) | Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":37},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":23,"end":24}}},"span":{"start":23,"end":24}}},{"ty":{"kind":{"kind":"ident","name":{"name":"U","span":{"start":25,"end":26}}},"span":{"start":25,"end":26}}}]},"span":{"start":17,"end":28}},{"name":{"name":"Second","span":{"start":31,"end":37}},"span":{"start":31,"end":37}}]},"body_span":{"start":16,"end":37}},"span":{"start":0,"end":37}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":37},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":23,"end":24}}},"span":{"start":23,"end":24}}},{"ty":{"kind":{"kind":"ident","name":{"name":"U","span":{"start":25,"end":26}}},"span":{"start":25,"end":26}}}]},"span":{"start":17,"end":28}},{"name":{"name":"Second","span":{"start":31,"end":37}},"span":{"start":31,"end":37}}]},"body_span":{"start":16,"end":37}},"span":{"start":0,"end":37}},"public_substitution_reason":null},{"label":"labeled-tuple","group":"branches","private_source":"type Value<T,U> =| First(value:T,U)|Second","source":"type Value<T,U> =| First(value:T,U)|Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":42},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":19,"end":24}},"payload":{"kind":"tuple","elements":[{"label":{"name":"value","span":{"start":25,"end":30}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":31,"end":32}}},"span":{"start":31,"end":32}}},{"ty":{"kind":{"kind":"ident","name":{"name":"U","span":{"start":33,"end":34}}},"span":{"start":33,"end":34}}}]},"span":{"start":19,"end":35}},{"name":{"name":"Second","span":{"start":36,"end":42}},"span":{"start":36,"end":42}}]},"body_span":{"start":16,"end":42}},"span":{"start":0,"end":42}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}},{"name":"U","span":{"start":13,"end":14}}],"span":{"start":0,"end":42},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":19,"end":24}},"payload":{"kind":"tuple","elements":[{"label":{"name":"value","span":{"start":25,"end":30}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":31,"end":32}}},"span":{"start":31,"end":32}}},{"ty":{"kind":{"kind":"ident","name":{"name":"U","span":{"start":33,"end":34}}},"span":{"start":33,"end":34}}}]},"span":{"start":19,"end":35}},{"name":{"name":"Second","span":{"start":36,"end":42}},"span":{"start":36,"end":42}}]},"body_span":{"start":16,"end":42}},"span":{"start":0,"end":42}},"public_substitution_reason":null},{"label":"record-default-rest","group":"branches","private_source":"type Value<T> =| First {value:T=1,..}|Second","source":"type Value<T> =| First {value:T=1,..}|Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":44},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"record","fields":[{"label":{"name":"value","span":{"start":24,"end":29}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":30,"end":31}}},"span":{"start":30,"end":31}},"default_expr":{"kind":{"kind":"literal","value":{"kind":"int","raw":"1","value":1,"base":"base10"}},"span":{"start":32,"end":33}}}],"has_rest":true},"span":{"start":17,"end":37}},{"name":{"name":"Second","span":{"start":38,"end":44}},"span":{"start":38,"end":44}}]},"body_span":{"start":14,"end":44}},"span":{"start":0,"end":44}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":44},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"record","fields":[{"label":{"name":"value","span":{"start":24,"end":29}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":30,"end":31}}},"span":{"start":30,"end":31}},"default_expr":{"kind":{"kind":"literal","value":{"kind":"int","raw":"1","value":1,"base":"base10"}},"span":{"start":32,"end":33}}}],"has_rest":true},"span":{"start":17,"end":37}},{"name":{"name":"Second","span":{"start":38,"end":44}},"span":{"start":38,"end":44}}]},"body_span":{"start":14,"end":44}},"span":{"start":0,"end":44}},"public_substitution_reason":null},{"label":"empty-payloads","group":"branches","private_source":"type Value<T> =| First{}|Second()","source":"type Value<T> =| First{}|Second()\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":33},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"record","fields":[]},"span":{"start":17,"end":24}},{"name":{"name":"Second","span":{"start":25,"end":31}},"payload":{"kind":"tuple","elements":[]},"span":{"start":25,"end":33}}]},"body_span":{"start":14,"end":33}},"span":{"start":0,"end":33}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":33},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":17,"end":22}},"payload":{"kind":"record","fields":[]},"span":{"start":17,"end":24}},{"name":{"name":"Second","span":{"start":25,"end":31}},"payload":{"kind":"tuple","elements":[]},"span":{"start":25,"end":33}}]},"body_span":{"start":14,"end":33}},"span":{"start":0,"end":33}},"public_substitution_reason":null},{"label":"unicode-name-generics-fields","group":"branches","private_source":"type 型<甲,乙> =| 一(甲) | 二 {値:乙,..}","source":"type 型<甲,乙> =| 一(甲) | 二 {値:乙,..}\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"型","span":{"start":5,"end":8}},"generics":[{"name":"甲","span":{"start":9,"end":12}},{"name":"乙","span":{"start":13,"end":16}}],"span":{"start":0,"end":48},"body":{"kind":"sum","variants":[{"name":{"name":"一","span":{"start":21,"end":24}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"甲","span":{"start":25,"end":28}}},"span":{"start":25,"end":28}}}]},"span":{"start":21,"end":29}},{"name":{"name":"二","span":{"start":32,"end":35}},"payload":{"kind":"record","fields":[{"label":{"name":"値","span":{"start":37,"end":40}},"ty":{"kind":{"kind":"ident","name":{"name":"乙","span":{"start":41,"end":44}}},"span":{"start":41,"end":44}}}],"has_rest":true},"span":{"start":32,"end":48}}]},"body_span":{"start":18,"end":48}},"span":{"start":0,"end":48}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"型","span":{"start":5,"end":8}},"generics":[{"name":"甲","span":{"start":9,"end":12}},{"name":"乙","span":{"start":13,"end":16}}],"span":{"start":0,"end":48},"body":{"kind":"sum","variants":[{"name":{"name":"一","span":{"start":21,"end":24}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"甲","span":{"start":25,"end":28}}},"span":{"start":25,"end":28}}}]},"span":{"start":21,"end":29}},{"name":{"name":"二","span":{"start":32,"end":35}},"payload":{"kind":"record","fields":[{"label":{"name":"値","span":{"start":37,"end":40}},"ty":{"kind":{"kind":"ident","name":{"name":"乙","span":{"start":41,"end":44}}},"span":{"start":41,"end":44}}}],"has_rest":true},"span":{"start":32,"end":48}}]},"body_span":{"start":18,"end":48}},"span":{"start":0,"end":48}},"public_substitution_reason":null},{"label":"normal-timing","group":"branches","private_source":"@tag pub type Sum<T> = First(T) | Second {value:T,..}","source":"pub type Sum<T> = First(T) | Second {value:T,..}\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[{"name":{"name":"tag","span":{"start":1,"end":4}},"args":[],"span":{"start":0,"end":4}}],"visibility":"public","kind":{"kind":"type","name":{"name":"Sum","span":{"start":14,"end":17}},"generics":[{"name":"T","span":{"start":18,"end":19}}],"span":{"start":5,"end":53},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":23,"end":28}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":29,"end":30}}},"span":{"start":29,"end":30}}}]},"span":{"start":23,"end":31}},{"name":{"name":"Second","span":{"start":34,"end":40}},"payload":{"kind":"record","fields":[{"label":{"name":"value","span":{"start":42,"end":47}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":48,"end":49}}},"span":{"start":48,"end":49}}}],"has_rest":true},"span":{"start":34,"end":53}}]},"body_span":{"start":21,"end":53}},"span":{"start":5,"end":53}},"expected_public_declaration":{"attrs":[],"visibility":"public","kind":{"kind":"type","name":{"name":"Sum","span":{"start":9,"end":12}},"generics":[{"name":"T","span":{"start":13,"end":14}}],"span":{"start":0,"end":48},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":18,"end":23}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":24,"end":25}}},"span":{"start":24,"end":25}}}]},"span":{"start":18,"end":26}},{"name":{"name":"Second","span":{"start":29,"end":35}},"payload":{"kind":"record","fields":[{"label":{"name":"value","span":{"start":37,"end":42}},"ty":{"kind":{"kind":"ident","name":{"name":"T","span":{"start":43,"end":44}}},"span":{"start":43,"end":44}}}],"has_rest":true},"span":{"start":29,"end":48}}]},"body_span":{"start":16,"end":48}},"span":{"start":0,"end":48}},"public_substitution_reason":"Retain @tag for private grammar; public attribute validation rejects its target and arguments, so the public normal control omits only that attribute."},{"label":"recursive-type-1","group":"recursive","private_source":"type Value<T> =Bag<T>","source":"type Value<T> =Bag<T>\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":21},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":19,"end":20}}},"span":{"start":19,"end":20}}]},"span":{"start":15,"end":21}}},"body_span":{"start":14,"end":21}},"span":{"start":0,"end":21}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":21},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":19,"end":20}}},"span":{"start":19,"end":20}}]},"span":{"start":15,"end":21}}},"body_span":{"start":14,"end":21}},"span":{"start":0,"end":21}},"public_substitution_reason":null},{"label":"recursive-type-2","group":"recursive","private_source":"type Value<T> =Bag<Bag<T> >","source":"type Value<T> =Bag<Bag<T> >\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":27},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":23,"end":24}}},"span":{"start":23,"end":24}}]},"span":{"start":19,"end":25}}]},"span":{"start":15,"end":27}}},"body_span":{"start":14,"end":27}},"span":{"start":0,"end":27}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":27},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":23,"end":24}}},"span":{"start":23,"end":24}}]},"span":{"start":19,"end":25}}]},"span":{"start":15,"end":27}}},"body_span":{"start":14,"end":27}},"span":{"start":0,"end":27}},"public_substitution_reason":null},{"label":"recursive-type-4","group":"recursive","private_source":"type Value<T> =Bag<Bag<Bag<Bag<T> > > >","source":"type Value<T> =Bag<Bag<Bag<Bag<T> > > >\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":39},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":23,"end":26}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":27,"end":30}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":31,"end":32}}},"span":{"start":31,"end":32}}]},"span":{"start":27,"end":33}}]},"span":{"start":23,"end":35}}]},"span":{"start":19,"end":37}}]},"span":{"start":15,"end":39}}},"body_span":{"start":14,"end":39}},"span":{"start":0,"end":39}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":39},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":23,"end":26}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":27,"end":30}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":31,"end":32}}},"span":{"start":31,"end":32}}]},"span":{"start":27,"end":33}}]},"span":{"start":23,"end":35}}]},"span":{"start":19,"end":37}}]},"span":{"start":15,"end":39}}},"body_span":{"start":14,"end":39}},"span":{"start":0,"end":39}},"public_substitution_reason":null},{"label":"recursive-type-6","group":"recursive","private_source":"type Value<T> =Bag<Bag<Bag<Bag<Bag<Bag<T> > > > > >","source":"type Value<T> =Bag<Bag<Bag<Bag<Bag<Bag<T> > > > > >\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":51},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":23,"end":26}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":27,"end":30}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":31,"end":34}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":35,"end":38}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":39,"end":40}}},"span":{"start":39,"end":40}}]},"span":{"start":35,"end":41}}]},"span":{"start":31,"end":43}}]},"span":{"start":27,"end":45}}]},"span":{"start":23,"end":47}}]},"span":{"start":19,"end":49}}]},"span":{"start":15,"end":51}}},"body_span":{"start":14,"end":51}},"span":{"start":0,"end":51}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Value","span":{"start":5,"end":10}},"generics":[{"name":"T","span":{"start":11,"end":12}}],"span":{"start":0,"end":51},"body":{"kind":"alias","ty":{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":15,"end":18}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":19,"end":22}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":23,"end":26}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":27,"end":30}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":31,"end":34}},"args":[{"kind":{"kind":"app","callee":{"name":"Bag","span":{"start":35,"end":38}},"args":[{"kind":{"kind":"ident","name":{"name":"T","span":{"start":39,"end":40}}},"span":{"start":39,"end":40}}]},"span":{"start":35,"end":41}}]},"span":{"start":31,"end":43}}]},"span":{"start":27,"end":45}}]},"span":{"start":23,"end":47}}]},"span":{"start":19,"end":49}}]},"span":{"start":15,"end":51}}},"body_span":{"start":14,"end":51}},"span":{"start":0,"end":51}},"public_substitution_reason":null},{"label":"long-generics-8","group":"long","private_source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7> =| First(T0)|Second","source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7> =| First(T0)|Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}}],"span":{"start":0,"end":54},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":38,"end":43}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":44,"end":46}}},"span":{"start":44,"end":46}}}]},"span":{"start":38,"end":47}},{"name":{"name":"Second","span":{"start":48,"end":54}},"span":{"start":48,"end":54}}]},"body_span":{"start":35,"end":54}},"span":{"start":0,"end":54}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}}],"span":{"start":0,"end":54},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":38,"end":43}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":44,"end":46}}},"span":{"start":44,"end":46}}}]},"span":{"start":38,"end":47}},{"name":{"name":"Second","span":{"start":48,"end":54}},"span":{"start":48,"end":54}}]},"body_span":{"start":35,"end":54}},"span":{"start":0,"end":54}},"public_substitution_reason":null},{"label":"long-generics-16","group":"long","private_source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15> =| First(T0)|Second","source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15> =| First(T0)|Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}},{"name":"T8","span":{"start":34,"end":36}},{"name":"T9","span":{"start":37,"end":39}},{"name":"T10","span":{"start":40,"end":43}},{"name":"T11","span":{"start":44,"end":47}},{"name":"T12","span":{"start":48,"end":51}},{"name":"T13","span":{"start":52,"end":55}},{"name":"T14","span":{"start":56,"end":59}},{"name":"T15","span":{"start":60,"end":63}}],"span":{"start":0,"end":84},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":68,"end":73}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":74,"end":76}}},"span":{"start":74,"end":76}}}]},"span":{"start":68,"end":77}},{"name":{"name":"Second","span":{"start":78,"end":84}},"span":{"start":78,"end":84}}]},"body_span":{"start":65,"end":84}},"span":{"start":0,"end":84}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}},{"name":"T8","span":{"start":34,"end":36}},{"name":"T9","span":{"start":37,"end":39}},{"name":"T10","span":{"start":40,"end":43}},{"name":"T11","span":{"start":44,"end":47}},{"name":"T12","span":{"start":48,"end":51}},{"name":"T13","span":{"start":52,"end":55}},{"name":"T14","span":{"start":56,"end":59}},{"name":"T15","span":{"start":60,"end":63}}],"span":{"start":0,"end":84},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":68,"end":73}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":74,"end":76}}},"span":{"start":74,"end":76}}}]},"span":{"start":68,"end":77}},{"name":{"name":"Second","span":{"start":78,"end":84}},"span":{"start":78,"end":84}}]},"body_span":{"start":65,"end":84}},"span":{"start":0,"end":84}},"public_substitution_reason":null},{"label":"long-generics-32","group":"long","private_source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31> =| First(T0)|Second","source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31> =| First(T0)|Second\n","counts":{"decls":1,"functions":0},"expected_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}},{"name":"T8","span":{"start":34,"end":36}},{"name":"T9","span":{"start":37,"end":39}},{"name":"T10","span":{"start":40,"end":43}},{"name":"T11","span":{"start":44,"end":47}},{"name":"T12","span":{"start":48,"end":51}},{"name":"T13","span":{"start":52,"end":55}},{"name":"T14","span":{"start":56,"end":59}},{"name":"T15","span":{"start":60,"end":63}},{"name":"T16","span":{"start":64,"end":67}},{"name":"T17","span":{"start":68,"end":71}},{"name":"T18","span":{"start":72,"end":75}},{"name":"T19","span":{"start":76,"end":79}},{"name":"T20","span":{"start":80,"end":83}},{"name":"T21","span":{"start":84,"end":87}},{"name":"T22","span":{"start":88,"end":91}},{"name":"T23","span":{"start":92,"end":95}},{"name":"T24","span":{"start":96,"end":99}},{"name":"T25","span":{"start":100,"end":103}},{"name":"T26","span":{"start":104,"end":107}},{"name":"T27","span":{"start":108,"end":111}},{"name":"T28","span":{"start":112,"end":115}},{"name":"T29","span":{"start":116,"end":119}},{"name":"T30","span":{"start":120,"end":123}},{"name":"T31","span":{"start":124,"end":127}}],"span":{"start":0,"end":148},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":132,"end":137}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":138,"end":140}}},"span":{"start":138,"end":140}}}]},"span":{"start":132,"end":141}},{"name":{"name":"Second","span":{"start":142,"end":148}},"span":{"start":142,"end":148}}]},"body_span":{"start":129,"end":148}},"span":{"start":0,"end":148}},"expected_public_declaration":{"attrs":[],"visibility":"private","kind":{"kind":"type","name":{"name":"Many","span":{"start":5,"end":9}},"generics":[{"name":"T0","span":{"start":10,"end":12}},{"name":"T1","span":{"start":13,"end":15}},{"name":"T2","span":{"start":16,"end":18}},{"name":"T3","span":{"start":19,"end":21}},{"name":"T4","span":{"start":22,"end":24}},{"name":"T5","span":{"start":25,"end":27}},{"name":"T6","span":{"start":28,"end":30}},{"name":"T7","span":{"start":31,"end":33}},{"name":"T8","span":{"start":34,"end":36}},{"name":"T9","span":{"start":37,"end":39}},{"name":"T10","span":{"start":40,"end":43}},{"name":"T11","span":{"start":44,"end":47}},{"name":"T12","span":{"start":48,"end":51}},{"name":"T13","span":{"start":52,"end":55}},{"name":"T14","span":{"start":56,"end":59}},{"name":"T15","span":{"start":60,"end":63}},{"name":"T16","span":{"start":64,"end":67}},{"name":"T17","span":{"start":68,"end":71}},{"name":"T18","span":{"start":72,"end":75}},{"name":"T19","span":{"start":76,"end":79}},{"name":"T20","span":{"start":80,"end":83}},{"name":"T21","span":{"start":84,"end":87}},{"name":"T22","span":{"start":88,"end":91}},{"name":"T23","span":{"start":92,"end":95}},{"name":"T24","span":{"start":96,"end":99}},{"name":"T25","span":{"start":100,"end":103}},{"name":"T26","span":{"start":104,"end":107}},{"name":"T27","span":{"start":108,"end":111}},{"name":"T28","span":{"start":112,"end":115}},{"name":"T29","span":{"start":116,"end":119}},{"name":"T30","span":{"start":120,"end":123}},{"name":"T31","span":{"start":124,"end":127}}],"span":{"start":0,"end":148},"body":{"kind":"sum","variants":[{"name":{"name":"First","span":{"start":132,"end":137}},"payload":{"kind":"tuple","elements":[{"ty":{"kind":{"kind":"ident","name":{"name":"T0","span":{"start":138,"end":140}}},"span":{"start":138,"end":140}}}]},"span":{"start":132,"end":141}},{"name":{"name":"Second","span":{"start":142,"end":148}},"span":{"start":142,"end":148}}]},"body_span":{"start":129,"end":148}},"span":{"start":0,"end":148}},"public_substitution_reason":null}]"####).unwrap();
            for control in controls.as_array().unwrap() {
                let input = control["private_source"].as_str().unwrap();
                let tokens = tokenize(input);
                let old = parse(input, &tokens, true);
                let current = parse(input, &tokens, false);
                assert!(old.0 && old.2.is_empty(), "{}: {old:?}", control["label"]);
                assert_eq!(old.1, control["expected_declaration"], "{}", control["label"]);
                assert_eq!(current, old, "{}", control["label"]);
                eprintln!("PTSR_TYPE_DECL_CONTROL {}", serde_json::json!({"label":control["label"],"old":old.1,"current":current.1,"errors":old.2}));
            }
            let input = "type Value";
            let original_tokens = token_stream(input);
            let original_old = outcome(input, &original_tokens, true);
            let original_current = outcome(input, &original_tokens, false);
            assert_eq!(original_old, original_current);
            eprintln!("PTSR_TYPE_DECL_EOF {}", serde_json::json!({"has_ast":original_old.0,"errors":original_old.2.len(),"old":original_old,"current":original_current}));
            let mut extra = tokenize(input);
            extra.push((TokenKind::Unknown, input.len()..input.len()));
            let rejected = parse(input, &extra, true);
            assert!(!rejected.2.is_empty());
            assert_eq!(parse(input, &extra, false), rejected);
            eprintln!("PTSR_TYPE_DECL_EXTRA {}", serde_json::json!({"has_ast":rejected.0,"errors":rejected.2.len(),"old":rejected}));
            let cases: serde_json::Value = serde_json::from_str(r####"[{"case":"normal","source":"@tag pub type Sum<T> = First(T) | Second {value:T,..}","valid":true},{"case":"invalid","source":"type Value<T, = Int","valid":false},{"case":"long","source":"type Many<T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31> =| First(T0)|Second","valid":true}]"####).unwrap();
            for case in cases.as_array().unwrap() {
                let label = case["case"].as_str().unwrap();
                let input = case["source"].as_str().unwrap();
                let valid = case["valid"].as_bool().unwrap();
                let tokens = tokenize(input);
                let expected = parse(input, &tokens, true);
                assert_eq!(parse(input, &tokens, false), expected, "{label}");
                if valid { assert!(expected.0 && expected.2.is_empty(), "{label}"); }
                else { assert!(!expected.2.is_empty(), "{label}"); }
                let mut before_ns = Vec::new();
                let mut current_ns = Vec::new();
                let mut before_checksum = 0usize;
                let mut current_checksum = 0usize;
                for round in 0..5 {
                    for before in [round % 2 == 0, round % 2 != 0] {
                        let start = std::time::Instant::now();
                        let mut checksum = 0;
                        for _ in 0..20 {
                            let actual = parse(input, &tokens, before);
                            assert_eq!(actual, expected, "{label}");
                            checksum += serde_json::to_vec(&actual).unwrap().len();
                            std::hint::black_box(actual);
                        }
                        let nanos = start.elapsed().as_nanos();
                        if before { before_ns.push(nanos); before_checksum += checksum; }
                        else { current_ns.push(nanos); current_checksum += checksum; }
                    }
                }
                assert_eq!(before_checksum, current_checksum);
                assert!(before_checksum > 0);
                eprintln!("PTSR_TYPE_DECL_TIMING {}", serde_json::json!({"case":label,"iterations":20,"rounds":5,"before_ns":before_ns,"current_ns":current_ns,"before_parse_count":100,"current_parse_count":100,"before_checksum":before_checksum,"current_checksum":current_checksum,"has_ast":expected.0,"errors":expected.2.len()}));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
