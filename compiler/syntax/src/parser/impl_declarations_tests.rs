use super::super::{Expr, FunctionSignature};
use super::*;
use crate::parser::ast::legacy_statement_shape;
use chumsky::stream::Stream;

fn fixture_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr)
}
fn fixture_function_signature<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_name = super::super::name_paths::build_qualified_name(ident, separator, tail);
    let type_parser = fixture_type(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let pattern = choice((
        super::super::declaration_leaves::build_receiver_pattern(),
        super::super::pattern_grammar::build_variable_pattern(lower),
    ));
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let params_with_varargs =
        super::super::declaration_parameters::build_params_with_varargs(&params);
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let parse_function_generics =
        super::super::declaration_generics::build_function_generics(&generic);
    let reference = super::super::declaration_generics::build_trait_reference(&type_parser);
    let bound = super::super::declaration_generics::build_type_bound(&type_parser, &reference);
    let predicate = super::super::declaration_generics::build_where_predicate(bound, &reference);
    let where_clause = super::super::declaration_generics::build_where_clause(&predicate);
    let effect_annotation = super::super::declaration_leaves::build_effect_annotation(ident);
    let async_flag = super::super::declaration_leaves::build_async_flag();
    let unsafe_flag = super::super::declaration_leaves::build_unsafe_flag();
    let prefix = super::super::declaration_signatures::build_function_prefix(
        async_flag,
        unsafe_flag,
        qualified_name,
    );
    super::super::declaration_signatures::build_function_signature(
        prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn before_make_impl_nominal_type(
    (name, args): (Ident, Option<Vec<TypeAnnot>>),
    span: Range<usize>,
) -> TypeAnnot {
    TypeAnnot {
        span: range_to_span(span),
        kind: match args {
            Some(args) => TypeKind::App { callee: name, args },
            None => TypeKind::Ident { name },
        },
        annotation_kind: None,
    }
}

fn before_make_empty_impl(
    ((generics, (head, target_opt)), where_clause): ImplHeadParts,
    span: Range<usize>,
) -> Result<Decl, Simple<TokenKind>> {
    let (trait_ref, target) = match target_opt {
        Some(target) => {
            let trait_ref = TraitRef::from_type_annotation(&head).ok_or_else(|| {
                Simple::custom(span_to_range(head.span), "トレイト参照が必要です")
            })?;
            (Some(trait_ref), target)
        }
        None => (None, head),
    };
    Ok(Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span.clone()),
        kind: DeclKind::Impl(ImplDecl {
            generics,
            trait_ref,
            target,
            where_clause,
            items: Vec::new(),
            span: range_to_span(span),
        }),
    })
}

fn before_make_impl_declaration(
    (((generics, (head, target_opt)), where_clause), items): (ImplHeadParts, Vec<ImplItem>),
    span: Range<usize>,
) -> Result<Decl, Simple<TokenKind>> {
    let (trait_ref, target) = match target_opt {
        Some(target) => {
            let trait_ref = TraitRef::from_type_annotation(&head).ok_or_else(|| {
                Simple::custom(span_to_range(head.span), "トレイト参照が必要です")
            })?;
            (Some(trait_ref), target)
        }
        None => (None, head),
    };
    let impl_decl = ImplDecl {
        generics,
        trait_ref,
        target,
        where_clause,
        items,
        span: range_to_span(span.clone()),
    };
    Ok(Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span),
        kind: DeclKind::Impl(impl_decl),
    })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_ident = super::super::name_paths::build_qualified_ident(ident, separator, tail);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser = fixture_type(source);
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let block = super::super::function_bodies::build_block_body(
        source,
        &[],
        super::super::expr_assignment::build_assign_target(
            ident,
            ident.map(super::super::Expr::identifier),
            separator,
        ),
        &expr,
        &pattern,
        lower,
        &params,
        &type_parser,
    );
    let body = super::super::function_bodies::build_function_body(&expr, &block);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let signature = fixture_function_signature(source);
    let fn_core = super::super::function_declarations::build_function_core(
        &visibility,
        &signature,
        &body,
        super::super::StreamingState::default(),
    );
    let function =
        super::super::function_declarations::build_attributed_function(&attr_list, &fn_core);
    let const_raw = super::super::value_declarations::build_const_declaration(
        qualified_ident,
        &type_parser,
        &expr,
    );
    let const_decl = super::super::value_declarations::build_visible_declaration(
        &attr_list,
        &visibility,
        &const_raw,
    );
    let let_raw = super::super::build_let_decl_parser(
        pattern,
        lower,
        params.clone(),
        type_parser.clone(),
        expr.clone(),
    );
    let let_decl = super::super::value_declarations::build_visible_declaration(
        &attr_list,
        &visibility,
        &let_raw,
    );
    let var_raw = super::super::build_var_decl_parser(pattern, type_parser.clone(), expr.clone());
    let var_decl =
        super::super::value_declarations::build_attributed_declaration(&attr_list, &var_raw);
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let parse_generics = super::super::declaration_generics::build_generics(&generic);
    let name = super::super::type_declarations::build_type_declaration_name(ident, &parse_generics);
    let type_decl = super::super::type_declarations::build_type_declarations(
        ident,
        &name,
        &type_parser,
        &expr,
        &visibility,
        &attr_list,
    );
    let reference = super::super::declaration_generics::build_trait_reference(&type_parser);
    let bound = super::super::declaration_generics::build_type_bound(&type_parser, &reference);
    let predicate = super::super::declaration_generics::build_where_predicate(bound, &reference);
    let where_clause = super::super::declaration_generics::build_where_clause(&predicate);
    let impl_item = choice((
        function
            .clone()
            .then_ignore(just(TokenKind::Semicolon).or_not())
            .map(ImplItem::Function),
        const_decl.clone().map(ImplItem::Decl),
        type_decl.clone().map(ImplItem::Decl),
        let_decl.clone().map(ImplItem::Decl),
        var_decl.clone().map(ImplItem::Decl),
    ));

    // Marker trait implementations and implementations using only default items require empty impl bodies.
    // If the enclosing type or declaration parser backtracks over an empty match from `repeated()`,
    // it can treat the next top-level item as a continuation of the impl header. Recognize the empty body first.
    let impl_body = just(TokenKind::LBrace)
        .ignore_then(impl_item.repeated().at_least(1).or_not())
        .then_ignore(just(TokenKind::RBrace))
        .map(|items| items.unwrap_or_default());

    // The general type parser can read `Target {}` as a union variant with a record payload.
    // For an empty impl body, parse a nominal type or type application before the body
    // so the target type leaves `{}` for the body. Use the general type parser for nested generic arguments.
    let impl_nominal_args = type_parser
        .clone()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt));
    let impl_nominal_type = qualified_ident
        .then(impl_nominal_args.or_not())
        .map_with_span(|(name, args), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: match args {
                Some(args) => TypeKind::App { callee: name, args },
                None => TypeKind::Ident { name },
            },
            annotation_kind: None,
        });
    // Trying nominal types and applications first leaves a following empty body intact.
    // For other targets, such as tuples and references, fall back to the general type parser.
    let impl_empty_head_type = choice((impl_nominal_type.clone(), type_parser.clone()));

    let empty_impl_decl_raw = just(TokenKind::KeywordImpl)
        .ignore_then(parse_generics.clone())
        .then(
            impl_empty_head_type.clone().then(
                just(TokenKind::KeywordFor)
                    .ignore_then(impl_empty_head_type.clone())
                    .or_not(),
            ),
        )
        .then(where_clause.clone())
        .then_ignore(just(TokenKind::LBrace))
        .then_ignore(just(TokenKind::RBrace))
        .try_map(
            |((generics, (head, target_opt)), where_clause), span: Range<usize>| {
                let (trait_ref, target) = match target_opt {
                    Some(target) => {
                        let trait_ref = TraitRef::from_type_annotation(&head).ok_or_else(|| {
                            Simple::custom(span_to_range(head.span), "トレイト参照が必要です")
                        })?;
                        (Some(trait_ref), target)
                    }
                    None => (None, head),
                };
                Ok(Decl {
                    attrs: Vec::new(),
                    visibility: Visibility::Private,
                    span: range_to_span(span.clone()),
                    kind: DeclKind::Impl(ImplDecl {
                        generics,
                        trait_ref,
                        target,
                        where_clause,
                        items: Vec::new(),
                        span: range_to_span(span),
                    }),
                })
            },
        );

    let impl_decl_raw = just(TokenKind::KeywordImpl)
        .ignore_then(parse_generics.clone())
        .then(
            type_parser.clone().then(
                just(TokenKind::KeywordFor)
                    .ignore_then(type_parser.clone())
                    .or_not(),
            ),
        )
        .then(where_clause.clone())
        .then(impl_body)
        .try_map(
            |(((generics, (head, target_opt)), where_clause), items), span: Range<usize>| {
                let (trait_ref, target) = match target_opt {
                    Some(target) => {
                        let trait_ref = TraitRef::from_type_annotation(&head).ok_or_else(|| {
                            Simple::custom(span_to_range(head.span), "トレイト参照が必要です")
                        })?;
                        (Some(trait_ref), target)
                    }
                    None => (None, head),
                };
                let impl_decl = ImplDecl {
                    generics,
                    trait_ref,
                    target,
                    where_clause,
                    items,
                    span: range_to_span(span.clone()),
                };
                Ok(Decl {
                    attrs: Vec::new(),
                    visibility: Visibility::Private,
                    span: range_to_span(span),
                    kind: DeclKind::Impl(impl_decl),
                })
            },
        );

    attr_list
        .clone()
        .then(choice((empty_impl_decl_raw, impl_decl_raw.clone())))
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_ident = super::super::name_paths::build_qualified_ident(ident, separator, tail);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let type_parser = fixture_type(source);
    let pattern = super::super::pattern_grammar::build_variable_pattern(lower);
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let block = super::super::function_bodies::build_block_body(
        source,
        &[],
        super::super::expr_assignment::build_assign_target(
            ident,
            ident.map(super::super::Expr::identifier),
            separator,
        ),
        &expr,
        &pattern,
        lower,
        &params,
        &type_parser,
    );
    let body = super::super::function_bodies::build_function_body(&expr, &block);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let signature = fixture_function_signature(source);
    let fn_core = super::super::function_declarations::build_function_core(
        &visibility,
        &signature,
        &body,
        super::super::StreamingState::default(),
    );
    let function =
        super::super::function_declarations::build_attributed_function(&attr_list, &fn_core);
    let const_raw = super::super::value_declarations::build_const_declaration(
        qualified_ident,
        &type_parser,
        &expr,
    );
    let const_decl = super::super::value_declarations::build_visible_declaration(
        &attr_list,
        &visibility,
        &const_raw,
    );
    let let_raw = super::super::build_let_decl_parser(
        pattern,
        lower,
        params.clone(),
        type_parser.clone(),
        expr.clone(),
    );
    let let_decl = super::super::value_declarations::build_visible_declaration(
        &attr_list,
        &visibility,
        &let_raw,
    );
    let var_raw = super::super::build_var_decl_parser(pattern, type_parser.clone(), expr.clone());
    let var_decl =
        super::super::value_declarations::build_attributed_declaration(&attr_list, &var_raw);
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let parse_generics = super::super::declaration_generics::build_generics(&generic);
    let name = super::super::type_declarations::build_type_declaration_name(ident, &parse_generics);
    let type_decl = super::super::type_declarations::build_type_declarations(
        ident,
        &name,
        &type_parser,
        &expr,
        &visibility,
        &attr_list,
    );
    let reference = super::super::declaration_generics::build_trait_reference(&type_parser);
    let bound = super::super::declaration_generics::build_type_bound(&type_parser, &reference);
    let predicate = super::super::declaration_generics::build_where_predicate(bound, &reference);
    let where_clause = super::super::declaration_generics::build_where_clause(&predicate);
    let impl_item = build_impl_item(&function, &const_decl, &type_decl, &let_decl, &var_decl);
    let impl_body = build_impl_body(impl_item);
    let impl_nominal_args = build_impl_nominal_arguments(&type_parser);
    let impl_nominal_type = build_impl_nominal_type(qualified_ident, impl_nominal_args);
    let impl_empty_head_type = build_impl_empty_head_type(&impl_nominal_type, &type_parser);
    let empty_impl_decl_raw =
        build_empty_impl(&parse_generics, &impl_empty_head_type, &where_clause);
    let impl_decl_raw =
        build_impl_declaration(&parse_generics, &type_parser, &where_clause, impl_body);
    build_attributed_impl(&attr_list, empty_impl_decl_raw, &impl_decl_raw)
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
    (ast.is_some(), legacy_statement_shape(ast), errors)
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}
#[test]
fn impl_grammar_preserves_empty_body_precedence_nominal_fallback_and_errors() {
    for input in [
        "impl Int{}",
        "impl Label<Int> for Int{}",
        "@tag impl Int{}",
        "impl<T> Label<T> for T {fn f(x:T)->T=x;}",
        "impl Int {const X:Int=1;type A=Int;let x=1;var y=2;fn f()=1;}",
        "impl Int {fn f(){} fn g()=1}",
        "impl あ{}",
        "impl module.Target<Int>{}",
        "impl (Int,Int) {}",
        "impl &Int {}",
        "impl (Int,Int) for Int {}",
        "impl Int where Int:Eq {}",
        "impl",
        "impl Int",
        "impl Int{",
        "impl Int for",
        "impl Label<Int> for Int {fn f()=}",
        "impl Int{fn}",
        "impl Int {const X:Int=}",
        "impl Int {type A=}",
        "impl Int {pub fn f()=1}",
        "pub impl Int{}",
        "impl Int {} fn after()=1",
        "impl Int {;}",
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
                TokenKind::KeywordFor,
                TokenKind::Semicolon,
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
fn impl_ast_preserves_fields_invalid_header_spans_and_empty_items() {
    for input in [
        "impl Int{}",
        "impl Label<Int> for Int{}",
        "@tag impl Int{}",
        "impl<T> Label<T> for T {fn f(x:T)->T=x;}",
        "impl Int {fn f(){} fn g()=1}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
    let span = super::super::Span::new(2, 5);
    let name = Ident {
        name: "値".into(),
        span,
    };
    let ty = TypeAnnot {
        kind: TypeKind::Ident { name: name.clone() },
        span,
        annotation_kind: None,
    };
    for target in [None, Some(ty.clone())] {
        let head = ((vec![name.clone()], (ty.clone(), target)), vec![]);
        let a =
            make_empty_impl(head.clone(), 0..30).map(|decl| serde_json::to_value(decl).unwrap());
        let b = before_make_empty_impl(head.clone(), 0..30)
            .map(|decl| serde_json::to_value(decl).unwrap());
        assert_eq!(a, b);
        let full = (head, vec![]);
        assert_eq!(
            make_impl_declaration(full.clone(), 0..30)
                .map(|decl| serde_json::to_value(decl).unwrap()),
            before_make_impl_declaration(full, 0..30)
                .map(|decl| serde_json::to_value(decl).unwrap())
        );
    }
    for args in [None, Some(vec![ty])] {
        assert_eq!(
            serde_json::to_value(make_impl_nominal_type((name.clone(), args.clone()), 0..30))
                .unwrap(),
            serde_json::to_value(before_make_impl_nominal_type((name.clone(), args), 0..30))
                .unwrap()
        );
    }
}
#[test]
fn recursive_impl_types_and_bodies_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let ty = "Ptr<".repeat(depth) + "Int" + &"> ".repeat(depth);
                for body in ["{}", "{fn f()=1}"] {
                    let input = "impl ".to_string() + &ty + body;
                    let tokens = token_stream(&input);
                    let expected = outcome(&input, &tokens, true);
                    assert!(expected.0, "{input}: {expected:?}");
                    assert_eq!(outcome(&input, &tokens, false), expected);
                }
            }
            let input = "@tag impl Label<Int> for Int {const X:Int=1;fn f(x:Int)->Int=x;}";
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
                "impl_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn impl_statement_branches_match_legacy_ast_and_construction_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let tokenize = |input: &str| {
                let mut tokens = token_stream(input);
                assert_eq!(tokens.last().map(|token| token.0), Some(TokenKind::EndOfFile));
                tokens.pop();
                tokens
            };
            // End adapters belong only to this extra harness. Original grammar/tests stay intact.
            let parse_raw = |input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool| {
                let stream = Stream::from_iter(input.len()..input.len(), tokens.iter().cloned());
                if before {
                    fixture_before(input).then_ignore(end()).parse_recovery(stream)
                } else {
                    fixture_current(input).then_ignore(end()).parse_recovery(stream)
                }
            };
            let parse = |input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool| {
                let (ast, errors) = parse_raw(input, tokens, before);
                let errors: Vec<_> = errors.into_iter().map(|error| {
                    let mut expected: Vec<_> = error.expected().map(|token| format!("{token:?}")).collect();
                    expected.sort();
                    (error.span(), format!("{:?}", error.reason()), expected, error.found().copied(), error.label())
                }).collect();
                (ast.is_some(), legacy_statement_shape(ast), errors)
            };
            let controls: serde_json::Value = serde_json::from_str(r####"[{"label":"impl/let","source":"impl Int {fn probe() {let x=1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}}],"defers":[]},"span":{"start":21,"end":31}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":31},"attrs":[]}],"span":{"start":0,"end":32}},"span":{"start":0,"end":32}}},{"label":"impl/var","source":"impl Int {fn probe() {var y=2;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}}],"defers":[]},"span":{"start":21,"end":31}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":31},"attrs":[]}],"span":{"start":0,"end":32}},"span":{"start":0,"end":32}}},{"label":"impl/typed-let","source":"impl Int {fn probe() {let x:Int=1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":32,"end":33}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":28,"end":31}}},"span":{"start":28,"end":31}}},"span":{"start":22,"end":33}}},"span":{"start":22,"end":33}}],"defers":[]},"span":{"start":21,"end":35}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":35},"attrs":[]}],"span":{"start":0,"end":36}},"span":{"start":0,"end":36}}},{"label":"impl/typed-var","source":"impl Int {fn probe() {var y:Int=2;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":32,"end":33}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":28,"end":31}}},"span":{"start":28,"end":31}}},"span":{"start":22,"end":33}}},"span":{"start":22,"end":33}}],"defers":[]},"span":{"start":21,"end":35}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":35},"attrs":[]}],"span":{"start":0,"end":36}},"span":{"start":0,"end":36}}},{"label":"impl/local-function","source":"impl Int {fn probe() {let f()=1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":30,"end":31}}},"span":{"start":26,"end":31}},"type_annotation":null},"span":{"start":22,"end":31}}},"span":{"start":22,"end":31}}],"defers":[]},"span":{"start":21,"end":33}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":33},"attrs":[]}],"span":{"start":0,"end":34}},"span":{"start":0,"end":34}}},{"label":"impl/typed-local-function","source":"impl Int {fn probe() {let f()->Int=1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":31,"end":34}}},"span":{"start":31,"end":34}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":35,"end":36}}},"span":{"start":26,"end":36}},"type_annotation":null},"span":{"start":22,"end":36}}},"span":{"start":22,"end":36}}],"defers":[]},"span":{"start":21,"end":38}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":38},"attrs":[]}],"span":{"start":0,"end":39}},"span":{"start":0,"end":39}}},{"label":"impl/expect","source":"impl Int {fn probe() {expect 1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":29,"end":30}}},"span":{"start":22,"end":30}}],"defers":[]},"span":{"start":21,"end":32}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":32},"attrs":[]}],"span":{"start":0,"end":33}},"span":{"start":0,"end":33}}},{"label":"impl/require","source":"impl Int {fn probe() {require 値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":30,"end":33}},"span":{"start":30,"end":33}}},"span":{"start":22,"end":33}}],"defers":[]},"span":{"start":21,"end":35}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":35},"attrs":[]}],"span":{"start":0,"end":36}},"span":{"start":0,"end":36}}},{"label":"impl/defer-assignment","source":"impl Int {fn probe() {defer x= 1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":28,"end":29}},"span":{"start":28,"end":29}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":31,"end":32}}},"span":{"start":28,"end":32}}},"span":{"start":22,"end":32}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":28,"end":29}},"span":{"start":28,"end":29}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":31,"end":32}}},"span":{"start":28,"end":32}}]},"span":{"start":21,"end":34}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":34},"attrs":[]}],"span":{"start":0,"end":35}},"span":{"start":0,"end":35}}},{"label":"impl/defer-expression","source":"impl Int {fn probe() {defer 値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":28,"end":31}},"span":{"start":28,"end":31}}},"span":{"start":22,"end":31}}],"defers":[{"kind":{"kind":"identifier","name":"値","span":{"start":28,"end":31}},"span":{"start":28,"end":31}}]},"span":{"start":21,"end":33}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":33},"attrs":[]}],"span":{"start":0,"end":34}},"span":{"start":0,"end":34}}},{"label":"impl/assignment","source":"impl Int {fn probe() {x= 1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":22,"end":23}},"span":{"start":22,"end":23}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":25,"end":26}}},"span":{"start":22,"end":26}}],"defers":[]},"span":{"start":21,"end":28}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":28},"attrs":[]}],"span":{"start":0,"end":29}},"span":{"start":0,"end":29}}},{"label":"impl/field-assignment","source":"impl Int {fn probe() {x.new.then= 2;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":22,"end":23}},"span":{"start":22,"end":23}},"field":{"name":"new","span":{"start":24,"end":27}}},"span":{"start":22,"end":27}},"field":{"name":"then","span":{"start":28,"end":32}}},"span":{"start":22,"end":32}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":34,"end":35}}},"span":{"start":22,"end":35}}],"defers":[]},"span":{"start":21,"end":37}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":37},"attrs":[]}],"span":{"start":0,"end":38}},"span":{"start":0,"end":38}}},{"label":"impl/qualified-field-assignment","source":"impl Int {fn probe() {x::new::then= 1;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":22,"end":23}},"span":{"start":22,"end":23}},"field":{"name":"new","span":{"start":25,"end":28}}},"span":{"start":22,"end":28}},"field":{"name":"then","span":{"start":30,"end":34}}},"span":{"start":22,"end":34}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":36,"end":37}}},"span":{"start":22,"end":37}}],"defers":[]},"span":{"start":21,"end":39}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":39},"attrs":[]}],"span":{"start":0,"end":40}},"span":{"start":0,"end":40}}},{"label":"impl/expression","source":"impl Int {fn probe() {値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":22,"end":25}},"span":{"start":22,"end":25}}},"span":{"start":22,"end":25}}],"defers":[]},"span":{"start":21,"end":27}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":27},"attrs":[]}],"span":{"start":0,"end":28}},"span":{"start":0,"end":28}}},{"label":"impl/empty","source":"impl Int {fn probe() {}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[],"defers":[]},"span":{"start":21,"end":23}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":23},"attrs":[]}],"span":{"start":0,"end":24}},"span":{"start":0,"end":24}}},{"label":"impl/mixed-ordered","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":34,"end":35}},"span":{"start":34,"end":35}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":36,"end":37}},"type_annotation":null},"span":{"start":30,"end":37}}},"span":{"start":30,"end":37}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":42,"end":43}},"span":{"start":42,"end":43}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":48,"end":49}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":44,"end":47}}},"span":{"start":44,"end":47}}},"span":{"start":38,"end":49}}},"span":{"start":38,"end":49}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":54,"end":55}},"span":{"start":54,"end":55}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":60,"end":61}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":56,"end":59}}},"span":{"start":56,"end":59}}},"span":{"start":50,"end":61}}},"span":{"start":50,"end":61}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":66,"end":67}},"span":{"start":66,"end":67}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":70,"end":71}}},"span":{"start":66,"end":71}},"type_annotation":null},"span":{"start":62,"end":71}}},"span":{"start":62,"end":71}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":76,"end":77}},"span":{"start":76,"end":77}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":81,"end":84}}},"span":{"start":81,"end":84}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":85,"end":86}}},"span":{"start":76,"end":86}},"type_annotation":null},"span":{"start":72,"end":86}}},"span":{"start":72,"end":86}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":94,"end":95}}},"span":{"start":87,"end":95}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":104,"end":107}},"span":{"start":104,"end":107}}},"span":{"start":96,"end":107}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}}},"span":{"start":108,"end":118}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}},"span":{"start":119,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":129,"end":130}},"span":{"start":129,"end":130}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":132,"end":133}}},"span":{"start":129,"end":133}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":134,"end":135}},"span":{"start":134,"end":135}},"field":{"name":"new","span":{"start":136,"end":139}}},"span":{"start":134,"end":139}},"field":{"name":"then","span":{"start":140,"end":144}}},"span":{"start":134,"end":144}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":146,"end":147}}},"span":{"start":134,"end":147}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":148,"end":149}},"span":{"start":148,"end":149}},"field":{"name":"new","span":{"start":151,"end":154}}},"span":{"start":148,"end":154}},"field":{"name":"then","span":{"start":156,"end":160}}},"span":{"start":148,"end":160}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":162,"end":163}}},"span":{"start":148,"end":163}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":164,"end":167}},"span":{"start":164,"end":167}}},"span":{"start":164,"end":167}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}},{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}]},"span":{"start":21,"end":169}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":169},"attrs":[]}],"span":{"start":0,"end":170}},"span":{"start":0,"end":170}}},{"label":"impl/unicode","source":"impl Int {fn probe() {let 値=1;var 次:Int=2;値= 次;defer 次= 値;expect 値;require 次;値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"値","span":{"start":26,"end":29}},"span":{"start":26,"end":29}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":30,"end":31}},"type_annotation":null},"span":{"start":22,"end":31}}},"span":{"start":22,"end":31}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"次","span":{"start":36,"end":39}},"span":{"start":36,"end":39}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":44,"end":45}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":40,"end":43}}},"span":{"start":40,"end":43}}},"span":{"start":32,"end":45}}},"span":{"start":32,"end":45}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"値","span":{"start":46,"end":49}},"span":{"start":46,"end":49}},"value":{"kind":{"kind":"identifier","name":"次","span":{"start":51,"end":54}},"span":{"start":51,"end":54}}},"span":{"start":46,"end":54}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"次","span":{"start":61,"end":64}},"span":{"start":61,"end":64}},"value":{"kind":{"kind":"identifier","name":"値","span":{"start":66,"end":69}},"span":{"start":66,"end":69}}},"span":{"start":61,"end":69}}},"span":{"start":55,"end":69}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":77,"end":80}},"span":{"start":77,"end":80}}},"span":{"start":70,"end":80}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"次","span":{"start":89,"end":92}},"span":{"start":89,"end":92}}},"span":{"start":81,"end":92}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":93,"end":96}},"span":{"start":93,"end":96}}},"span":{"start":93,"end":96}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"次","span":{"start":61,"end":64}},"span":{"start":61,"end":64}},"value":{"kind":{"kind":"identifier","name":"値","span":{"start":66,"end":69}},"span":{"start":66,"end":69}}},"span":{"start":61,"end":69}}]},"span":{"start":21,"end":98}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":98},"attrs":[]}],"span":{"start":0,"end":99}},"span":{"start":0,"end":99}}},{"label":"impl/recursive-1","source":"impl Int {fn probe() {expect (値);defer (1);}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":30,"end":33}},"span":{"start":30,"end":33}}},"span":{"start":22,"end":34}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":42,"end":43}}},"span":{"start":35,"end":44}}],"defers":[{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":42,"end":43}}]},"span":{"start":21,"end":46}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":46},"attrs":[]}],"span":{"start":0,"end":47}},"span":{"start":0,"end":47}}},{"label":"impl/recursive-2","source":"impl Int {fn probe() {expect ((値));defer ((1));}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":31,"end":34}},"span":{"start":31,"end":34}}},"span":{"start":22,"end":36}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":45,"end":46}}},"span":{"start":37,"end":48}}],"defers":[{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":45,"end":46}}]},"span":{"start":21,"end":50}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":50},"attrs":[]}],"span":{"start":0,"end":51}},"span":{"start":0,"end":51}}},{"label":"impl/recursive-4","source":"impl Int {fn probe() {expect ((((値))));defer ((((1))));}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":33,"end":36}},"span":{"start":33,"end":36}}},"span":{"start":22,"end":40}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":51,"end":52}}},"span":{"start":41,"end":56}}],"defers":[{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":51,"end":52}}]},"span":{"start":21,"end":58}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":58},"attrs":[]}],"span":{"start":0,"end":59}},"span":{"start":0,"end":59}}},{"label":"impl/recursive-8","source":"impl Int {fn probe() {expect ((((((((値))))))));defer ((((((((1))))))));}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":37,"end":40}},"span":{"start":37,"end":40}}},"span":{"start":22,"end":48}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":63,"end":64}}},"span":{"start":49,"end":72}}],"defers":[{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":63,"end":64}}]},"span":{"start":21,"end":74}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":74},"attrs":[]}],"span":{"start":0,"end":75}},"span":{"start":0,"end":75}}},{"label":"impl/long-16","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":34,"end":35}},"span":{"start":34,"end":35}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":36,"end":37}},"type_annotation":null},"span":{"start":30,"end":37}}},"span":{"start":30,"end":37}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":42,"end":43}},"span":{"start":42,"end":43}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":48,"end":49}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":44,"end":47}}},"span":{"start":44,"end":47}}},"span":{"start":38,"end":49}}},"span":{"start":38,"end":49}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":54,"end":55}},"span":{"start":54,"end":55}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":60,"end":61}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":56,"end":59}}},"span":{"start":56,"end":59}}},"span":{"start":50,"end":61}}},"span":{"start":50,"end":61}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":66,"end":67}},"span":{"start":66,"end":67}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":70,"end":71}}},"span":{"start":66,"end":71}},"type_annotation":null},"span":{"start":62,"end":71}}},"span":{"start":62,"end":71}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":76,"end":77}},"span":{"start":76,"end":77}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":81,"end":84}}},"span":{"start":81,"end":84}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":85,"end":86}}},"span":{"start":76,"end":86}},"type_annotation":null},"span":{"start":72,"end":86}}},"span":{"start":72,"end":86}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":94,"end":95}}},"span":{"start":87,"end":95}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":104,"end":107}},"span":{"start":104,"end":107}}},"span":{"start":96,"end":107}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}}},"span":{"start":108,"end":118}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}},"span":{"start":119,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":129,"end":130}},"span":{"start":129,"end":130}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":132,"end":133}}},"span":{"start":129,"end":133}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":134,"end":135}},"span":{"start":134,"end":135}},"field":{"name":"new","span":{"start":136,"end":139}}},"span":{"start":134,"end":139}},"field":{"name":"then","span":{"start":140,"end":144}}},"span":{"start":134,"end":144}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":146,"end":147}}},"span":{"start":134,"end":147}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":148,"end":149}},"span":{"start":148,"end":149}},"field":{"name":"new","span":{"start":151,"end":154}}},"span":{"start":148,"end":154}},"field":{"name":"then","span":{"start":156,"end":160}}},"span":{"start":148,"end":160}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":162,"end":163}}},"span":{"start":148,"end":163}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":164,"end":167}},"span":{"start":164,"end":167}}},"span":{"start":164,"end":167}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":172,"end":173}},"span":{"start":172,"end":173}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":174,"end":175}},"type_annotation":null},"span":{"start":168,"end":175}}},"span":{"start":168,"end":175}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":180,"end":181}},"span":{"start":180,"end":181}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":182,"end":183}},"type_annotation":null},"span":{"start":176,"end":183}}},"span":{"start":176,"end":183}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}},{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}]},"span":{"start":21,"end":185}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":185},"attrs":[]}],"span":{"start":0,"end":186}},"span":{"start":0,"end":186}}},{"label":"impl/long-32","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":34,"end":35}},"span":{"start":34,"end":35}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":36,"end":37}},"type_annotation":null},"span":{"start":30,"end":37}}},"span":{"start":30,"end":37}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":42,"end":43}},"span":{"start":42,"end":43}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":48,"end":49}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":44,"end":47}}},"span":{"start":44,"end":47}}},"span":{"start":38,"end":49}}},"span":{"start":38,"end":49}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":54,"end":55}},"span":{"start":54,"end":55}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":60,"end":61}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":56,"end":59}}},"span":{"start":56,"end":59}}},"span":{"start":50,"end":61}}},"span":{"start":50,"end":61}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":66,"end":67}},"span":{"start":66,"end":67}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":70,"end":71}}},"span":{"start":66,"end":71}},"type_annotation":null},"span":{"start":62,"end":71}}},"span":{"start":62,"end":71}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":76,"end":77}},"span":{"start":76,"end":77}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":81,"end":84}}},"span":{"start":81,"end":84}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":85,"end":86}}},"span":{"start":76,"end":86}},"type_annotation":null},"span":{"start":72,"end":86}}},"span":{"start":72,"end":86}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":94,"end":95}}},"span":{"start":87,"end":95}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":104,"end":107}},"span":{"start":104,"end":107}}},"span":{"start":96,"end":107}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}}},"span":{"start":108,"end":118}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}},"span":{"start":119,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":129,"end":130}},"span":{"start":129,"end":130}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":132,"end":133}}},"span":{"start":129,"end":133}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":134,"end":135}},"span":{"start":134,"end":135}},"field":{"name":"new","span":{"start":136,"end":139}}},"span":{"start":134,"end":139}},"field":{"name":"then","span":{"start":140,"end":144}}},"span":{"start":134,"end":144}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":146,"end":147}}},"span":{"start":134,"end":147}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":148,"end":149}},"span":{"start":148,"end":149}},"field":{"name":"new","span":{"start":151,"end":154}}},"span":{"start":148,"end":154}},"field":{"name":"then","span":{"start":156,"end":160}}},"span":{"start":148,"end":160}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":162,"end":163}}},"span":{"start":148,"end":163}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":164,"end":167}},"span":{"start":164,"end":167}}},"span":{"start":164,"end":167}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":172,"end":173}},"span":{"start":172,"end":173}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":174,"end":175}},"type_annotation":null},"span":{"start":168,"end":175}}},"span":{"start":168,"end":175}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":180,"end":181}},"span":{"start":180,"end":181}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":182,"end":183}},"type_annotation":null},"span":{"start":176,"end":183}}},"span":{"start":176,"end":183}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":188,"end":189}},"span":{"start":188,"end":189}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":194,"end":195}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":190,"end":193}}},"span":{"start":190,"end":193}}},"span":{"start":184,"end":195}}},"span":{"start":184,"end":195}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":200,"end":201}},"span":{"start":200,"end":201}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":206,"end":207}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":202,"end":205}}},"span":{"start":202,"end":205}}},"span":{"start":196,"end":207}}},"span":{"start":196,"end":207}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":212,"end":213}},"span":{"start":212,"end":213}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":216,"end":217}}},"span":{"start":212,"end":217}},"type_annotation":null},"span":{"start":208,"end":217}}},"span":{"start":208,"end":217}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":222,"end":223}},"span":{"start":222,"end":223}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":227,"end":230}}},"span":{"start":227,"end":230}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":231,"end":232}}},"span":{"start":222,"end":232}},"type_annotation":null},"span":{"start":218,"end":232}}},"span":{"start":218,"end":232}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":240,"end":241}}},"span":{"start":233,"end":241}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":250,"end":253}},"span":{"start":250,"end":253}}},"span":{"start":242,"end":253}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":260,"end":261}},"span":{"start":260,"end":261}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":263,"end":264}}},"span":{"start":260,"end":264}}},"span":{"start":254,"end":264}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":271,"end":274}},"span":{"start":271,"end":274}}},"span":{"start":265,"end":274}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":275,"end":276}},"span":{"start":275,"end":276}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":278,"end":279}}},"span":{"start":275,"end":279}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":280,"end":281}},"span":{"start":280,"end":281}},"field":{"name":"new","span":{"start":282,"end":285}}},"span":{"start":280,"end":285}},"field":{"name":"then","span":{"start":286,"end":290}}},"span":{"start":280,"end":290}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":292,"end":293}}},"span":{"start":280,"end":293}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":294,"end":295}},"span":{"start":294,"end":295}},"field":{"name":"new","span":{"start":297,"end":300}}},"span":{"start":294,"end":300}},"field":{"name":"then","span":{"start":302,"end":306}}},"span":{"start":294,"end":306}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":308,"end":309}}},"span":{"start":294,"end":309}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":310,"end":313}},"span":{"start":310,"end":313}}},"span":{"start":310,"end":313}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":318,"end":319}},"span":{"start":318,"end":319}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":320,"end":321}},"type_annotation":null},"span":{"start":314,"end":321}}},"span":{"start":314,"end":321}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":326,"end":327}},"span":{"start":326,"end":327}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":328,"end":329}},"type_annotation":null},"span":{"start":322,"end":329}}},"span":{"start":322,"end":329}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":334,"end":335}},"span":{"start":334,"end":335}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":340,"end":341}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":336,"end":339}}},"span":{"start":336,"end":339}}},"span":{"start":330,"end":341}}},"span":{"start":330,"end":341}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":346,"end":347}},"span":{"start":346,"end":347}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":352,"end":353}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":348,"end":351}}},"span":{"start":348,"end":351}}},"span":{"start":342,"end":353}}},"span":{"start":342,"end":353}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}},{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":260,"end":261}},"span":{"start":260,"end":261}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":263,"end":264}}},"span":{"start":260,"end":264}},{"kind":{"kind":"identifier","name":"値","span":{"start":271,"end":274}},"span":{"start":271,"end":274}}]},"span":{"start":21,"end":355}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":355},"attrs":[]}],"span":{"start":0,"end":356}},"span":{"start":0,"end":356}}},{"label":"impl/long-64","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;}}","expected_ast":{"attrs":[],"visibility":"private","kind":{"kind":"impl","generics":[],"target":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":5,"end":8}}},"span":{"start":5,"end":8}},"where_clause":[],"items":[{"kind":"function","name":{"name":"probe","span":{"start":13,"end":18}},"visibility":"private","generics":[],"params":[],"body":{"kind":{"kind":"block","attrs":[],"statements":[{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":26,"end":27}},"span":{"start":26,"end":27}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":28,"end":29}},"type_annotation":null},"span":{"start":22,"end":29}}},"span":{"start":22,"end":29}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":34,"end":35}},"span":{"start":34,"end":35}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":36,"end":37}},"type_annotation":null},"span":{"start":30,"end":37}}},"span":{"start":30,"end":37}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":42,"end":43}},"span":{"start":42,"end":43}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":48,"end":49}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":44,"end":47}}},"span":{"start":44,"end":47}}},"span":{"start":38,"end":49}}},"span":{"start":38,"end":49}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":54,"end":55}},"span":{"start":54,"end":55}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":60,"end":61}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":56,"end":59}}},"span":{"start":56,"end":59}}},"span":{"start":50,"end":61}}},"span":{"start":50,"end":61}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":66,"end":67}},"span":{"start":66,"end":67}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":70,"end":71}}},"span":{"start":66,"end":71}},"type_annotation":null},"span":{"start":62,"end":71}}},"span":{"start":62,"end":71}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":76,"end":77}},"span":{"start":76,"end":77}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":81,"end":84}}},"span":{"start":81,"end":84}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":85,"end":86}}},"span":{"start":76,"end":86}},"type_annotation":null},"span":{"start":72,"end":86}}},"span":{"start":72,"end":86}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":94,"end":95}}},"span":{"start":87,"end":95}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":104,"end":107}},"span":{"start":104,"end":107}}},"span":{"start":96,"end":107}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}}},"span":{"start":108,"end":118}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}}},"span":{"start":119,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":129,"end":130}},"span":{"start":129,"end":130}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":132,"end":133}}},"span":{"start":129,"end":133}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":134,"end":135}},"span":{"start":134,"end":135}},"field":{"name":"new","span":{"start":136,"end":139}}},"span":{"start":134,"end":139}},"field":{"name":"then","span":{"start":140,"end":144}}},"span":{"start":134,"end":144}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":146,"end":147}}},"span":{"start":134,"end":147}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":148,"end":149}},"span":{"start":148,"end":149}},"field":{"name":"new","span":{"start":151,"end":154}}},"span":{"start":148,"end":154}},"field":{"name":"then","span":{"start":156,"end":160}}},"span":{"start":148,"end":160}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":162,"end":163}}},"span":{"start":148,"end":163}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":164,"end":167}},"span":{"start":164,"end":167}}},"span":{"start":164,"end":167}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":172,"end":173}},"span":{"start":172,"end":173}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":174,"end":175}},"type_annotation":null},"span":{"start":168,"end":175}}},"span":{"start":168,"end":175}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":180,"end":181}},"span":{"start":180,"end":181}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":182,"end":183}},"type_annotation":null},"span":{"start":176,"end":183}}},"span":{"start":176,"end":183}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":188,"end":189}},"span":{"start":188,"end":189}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":194,"end":195}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":190,"end":193}}},"span":{"start":190,"end":193}}},"span":{"start":184,"end":195}}},"span":{"start":184,"end":195}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":200,"end":201}},"span":{"start":200,"end":201}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":206,"end":207}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":202,"end":205}}},"span":{"start":202,"end":205}}},"span":{"start":196,"end":207}}},"span":{"start":196,"end":207}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":212,"end":213}},"span":{"start":212,"end":213}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":216,"end":217}}},"span":{"start":212,"end":217}},"type_annotation":null},"span":{"start":208,"end":217}}},"span":{"start":208,"end":217}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":222,"end":223}},"span":{"start":222,"end":223}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":227,"end":230}}},"span":{"start":227,"end":230}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":231,"end":232}}},"span":{"start":222,"end":232}},"type_annotation":null},"span":{"start":218,"end":232}}},"span":{"start":218,"end":232}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":240,"end":241}}},"span":{"start":233,"end":241}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":250,"end":253}},"span":{"start":250,"end":253}}},"span":{"start":242,"end":253}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":260,"end":261}},"span":{"start":260,"end":261}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":263,"end":264}}},"span":{"start":260,"end":264}}},"span":{"start":254,"end":264}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":271,"end":274}},"span":{"start":271,"end":274}}},"span":{"start":265,"end":274}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":275,"end":276}},"span":{"start":275,"end":276}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":278,"end":279}}},"span":{"start":275,"end":279}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":280,"end":281}},"span":{"start":280,"end":281}},"field":{"name":"new","span":{"start":282,"end":285}}},"span":{"start":280,"end":285}},"field":{"name":"then","span":{"start":286,"end":290}}},"span":{"start":280,"end":290}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":292,"end":293}}},"span":{"start":280,"end":293}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":294,"end":295}},"span":{"start":294,"end":295}},"field":{"name":"new","span":{"start":297,"end":300}}},"span":{"start":294,"end":300}},"field":{"name":"then","span":{"start":302,"end":306}}},"span":{"start":294,"end":306}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":308,"end":309}}},"span":{"start":294,"end":309}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":310,"end":313}},"span":{"start":310,"end":313}}},"span":{"start":310,"end":313}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":318,"end":319}},"span":{"start":318,"end":319}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":320,"end":321}},"type_annotation":null},"span":{"start":314,"end":321}}},"span":{"start":314,"end":321}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":326,"end":327}},"span":{"start":326,"end":327}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":328,"end":329}},"type_annotation":null},"span":{"start":322,"end":329}}},"span":{"start":322,"end":329}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":334,"end":335}},"span":{"start":334,"end":335}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":340,"end":341}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":336,"end":339}}},"span":{"start":336,"end":339}}},"span":{"start":330,"end":341}}},"span":{"start":330,"end":341}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":346,"end":347}},"span":{"start":346,"end":347}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":352,"end":353}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":348,"end":351}}},"span":{"start":348,"end":351}}},"span":{"start":342,"end":353}}},"span":{"start":342,"end":353}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":358,"end":359}},"span":{"start":358,"end":359}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":362,"end":363}}},"span":{"start":358,"end":363}},"type_annotation":null},"span":{"start":354,"end":363}}},"span":{"start":354,"end":363}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":368,"end":369}},"span":{"start":368,"end":369}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":373,"end":376}}},"span":{"start":373,"end":376}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":377,"end":378}}},"span":{"start":368,"end":378}},"type_annotation":null},"span":{"start":364,"end":378}}},"span":{"start":364,"end":378}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":386,"end":387}}},"span":{"start":379,"end":387}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":396,"end":399}},"span":{"start":396,"end":399}}},"span":{"start":388,"end":399}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":406,"end":407}},"span":{"start":406,"end":407}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":409,"end":410}}},"span":{"start":406,"end":410}}},"span":{"start":400,"end":410}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":417,"end":420}},"span":{"start":417,"end":420}}},"span":{"start":411,"end":420}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":421,"end":422}},"span":{"start":421,"end":422}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":424,"end":425}}},"span":{"start":421,"end":425}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":426,"end":427}},"span":{"start":426,"end":427}},"field":{"name":"new","span":{"start":428,"end":431}}},"span":{"start":426,"end":431}},"field":{"name":"then","span":{"start":432,"end":436}}},"span":{"start":426,"end":436}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":438,"end":439}}},"span":{"start":426,"end":439}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":440,"end":441}},"span":{"start":440,"end":441}},"field":{"name":"new","span":{"start":443,"end":446}}},"span":{"start":440,"end":446}},"field":{"name":"then","span":{"start":448,"end":452}}},"span":{"start":440,"end":452}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":454,"end":455}}},"span":{"start":440,"end":455}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":456,"end":459}},"span":{"start":456,"end":459}}},"span":{"start":456,"end":459}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":464,"end":465}},"span":{"start":464,"end":465}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":466,"end":467}},"type_annotation":null},"span":{"start":460,"end":467}}},"span":{"start":460,"end":467}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":472,"end":473}},"span":{"start":472,"end":473}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":474,"end":475}},"type_annotation":null},"span":{"start":468,"end":475}}},"span":{"start":468,"end":475}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":480,"end":481}},"span":{"start":480,"end":481}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":486,"end":487}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":482,"end":485}}},"span":{"start":482,"end":485}}},"span":{"start":476,"end":487}}},"span":{"start":476,"end":487}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":492,"end":493}},"span":{"start":492,"end":493}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":498,"end":499}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":494,"end":497}}},"span":{"start":494,"end":497}}},"span":{"start":488,"end":499}}},"span":{"start":488,"end":499}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":504,"end":505}},"span":{"start":504,"end":505}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":508,"end":509}}},"span":{"start":504,"end":509}},"type_annotation":null},"span":{"start":500,"end":509}}},"span":{"start":500,"end":509}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":514,"end":515}},"span":{"start":514,"end":515}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":519,"end":522}}},"span":{"start":519,"end":522}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":523,"end":524}}},"span":{"start":514,"end":524}},"type_annotation":null},"span":{"start":510,"end":524}}},"span":{"start":510,"end":524}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":532,"end":533}}},"span":{"start":525,"end":533}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":542,"end":545}},"span":{"start":542,"end":545}}},"span":{"start":534,"end":545}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":552,"end":553}},"span":{"start":552,"end":553}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":555,"end":556}}},"span":{"start":552,"end":556}}},"span":{"start":546,"end":556}},{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":563,"end":566}},"span":{"start":563,"end":566}}},"span":{"start":557,"end":566}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":567,"end":568}},"span":{"start":567,"end":568}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":570,"end":571}}},"span":{"start":567,"end":571}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":572,"end":573}},"span":{"start":572,"end":573}},"field":{"name":"new","span":{"start":574,"end":577}}},"span":{"start":572,"end":577}},"field":{"name":"then","span":{"start":578,"end":582}}},"span":{"start":572,"end":582}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":584,"end":585}}},"span":{"start":572,"end":585}},{"kind":{"kind":"assign","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"x","span":{"start":586,"end":587}},"span":{"start":586,"end":587}},"field":{"name":"new","span":{"start":589,"end":592}}},"span":{"start":586,"end":592}},"field":{"name":"then","span":{"start":594,"end":598}}},"span":{"start":586,"end":598}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":600,"end":601}}},"span":{"start":586,"end":601}},{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":602,"end":605}},"span":{"start":602,"end":605}}},"span":{"start":602,"end":605}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":610,"end":611}},"span":{"start":610,"end":611}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":612,"end":613}},"type_annotation":null},"span":{"start":606,"end":613}}},"span":{"start":606,"end":613}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":618,"end":619}},"span":{"start":618,"end":619}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":620,"end":621}},"type_annotation":null},"span":{"start":614,"end":621}}},"span":{"start":614,"end":621}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":626,"end":627}},"span":{"start":626,"end":627}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":632,"end":633}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":628,"end":631}}},"span":{"start":628,"end":631}}},"span":{"start":622,"end":633}}},"span":{"start":622,"end":633}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":638,"end":639}},"span":{"start":638,"end":639}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":644,"end":645}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":640,"end":643}}},"span":{"start":640,"end":643}}},"span":{"start":634,"end":645}}},"span":{"start":634,"end":645}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":650,"end":651}},"span":{"start":650,"end":651}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":654,"end":655}}},"span":{"start":650,"end":655}},"type_annotation":null},"span":{"start":646,"end":655}}},"span":{"start":646,"end":655}},{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":660,"end":661}},"span":{"start":660,"end":661}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":665,"end":668}}},"span":{"start":665,"end":668}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":669,"end":670}}},"span":{"start":660,"end":670}},"type_annotation":null},"span":{"start":656,"end":670}}},"span":{"start":656,"end":670}},{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":678,"end":679}}},"span":{"start":671,"end":679}},{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":688,"end":691}},"span":{"start":688,"end":691}}},"span":{"start":680,"end":691}}],"defers":[{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":114,"end":115}},"span":{"start":114,"end":115}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":117,"end":118}}},"span":{"start":114,"end":118}},{"kind":{"kind":"identifier","name":"値","span":{"start":125,"end":128}},"span":{"start":125,"end":128}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":260,"end":261}},"span":{"start":260,"end":261}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":263,"end":264}}},"span":{"start":260,"end":264}},{"kind":{"kind":"identifier","name":"値","span":{"start":271,"end":274}},"span":{"start":271,"end":274}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":406,"end":407}},"span":{"start":406,"end":407}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":409,"end":410}}},"span":{"start":406,"end":410}},{"kind":{"kind":"identifier","name":"値","span":{"start":417,"end":420}},"span":{"start":417,"end":420}},{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":552,"end":553}},"span":{"start":552,"end":553}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":555,"end":556}}},"span":{"start":552,"end":556}},{"kind":{"kind":"identifier","name":"値","span":{"start":563,"end":566}},"span":{"start":563,"end":566}}]},"span":{"start":21,"end":693}},"ret_type":null,"where_clause":[],"span":{"start":10,"end":693},"attrs":[]}],"span":{"start":0,"end":694}},"span":{"start":0,"end":694}}}]"####).unwrap();
            for control in controls.as_array().unwrap() {
                let input = control["source"].as_str().unwrap();
                let tokens = tokenize(input);
                let old = parse(input, &tokens, true);
                let current = parse(input, &tokens, false);
                assert!(old.0 && old.2.is_empty(), "{}: {old:?}", control["label"]);
                assert_eq!(old.1, control["expected_ast"], "{}", control["label"]);
                assert_eq!(current, old, "{}", control["label"]);
                eprintln!("PTSR_AFFECTED_CONTROL {}", serde_json::json!({"fixture":"impl-declaration","label":control["label"],"old":old.1,"current":current.1,"errors":old.2}));
            }
            let input = controls[0]["source"].as_str().unwrap();
            let original_tokens = token_stream(input);
            let original_old = outcome(input, &original_tokens, true);
            let original_current = outcome(input, &original_tokens, false);
            assert_eq!(original_old, original_current);
            eprintln!("PTSR_AFFECTED_EOF {}", serde_json::json!({"fixture":"impl-declaration","old":original_old,"current":original_current}));
            let mut extra = tokenize(input);
            extra.push((TokenKind::Unknown, input.len()..input.len()));
            let rejected = parse(input, &extra, true);
            assert!(!rejected.2.is_empty());
            assert_eq!(parse(input, &extra, false), rejected);
            eprintln!("PTSR_AFFECTED_EXTRA {}", serde_json::json!({"fixture":"impl-declaration","old":rejected}));
            let cases: serde_json::Value = serde_json::from_str(r####"[{"case":"normal","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;}}","valid":true},{"case":"invalid","source":"impl Int {fn probe() {let x=1;defer x= ;expect 1;require 値;}}","valid":false},{"case":"long","source":"impl Int {fn probe() {let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;defer x= 1;defer 値;x= 1;x.new.then= 2;x::new::then= 1;値;let x=1;var y=2;let x:Int=1;var y:Int=2;let f()=1;let f()->Int=1;expect 1;require 値;}}","valid":true}]"####).unwrap();
            for case in cases.as_array().unwrap() {
                let label = case["case"].as_str().unwrap();
                let input = case["source"].as_str().unwrap();
                let valid = case["valid"].as_bool().unwrap();
                let tokens = tokenize(input);
                let expected = parse(input, &tokens, true);
                assert_eq!(parse(input, &tokens, false), expected, "{label}");
                if valid { assert!(expected.0 && expected.2.is_empty(), "{label}: {expected:?}"); }
                else { assert!(!expected.2.is_empty(), "{label}"); }
                let mut before_ns = Vec::new();
                let mut current_ns = Vec::new();
                let mut before_checksum = 0usize;
                let mut current_checksum = 0usize;
                let mut before_parse_count = 0usize;
                let mut current_parse_count = 0usize;
                for before in [true, false] { std::hint::black_box(parse_raw(input, &tokens, before)); }
                for round in 0..5 {
                    for before in [round % 2 == 0, round % 2 != 0] {
                        let start = std::time::Instant::now();
                        let mut checksum = 0usize;
                        for _ in 0..20 {
                            let (ast, errors) = parse_raw(input, &tokens, before);
                            checksum += 1 + errors.len() + ast.as_ref().map_or(0, |ast| 1 + ast.span.end as usize);
                            std::hint::black_box((ast, errors));
                        }
                        let nanos = start.elapsed().as_nanos();
                        if before { before_ns.push(nanos); before_checksum += checksum; before_parse_count += 20; }
                        else { current_ns.push(nanos); current_checksum += checksum; current_parse_count += 20; }
                    }
                }
                assert_eq!(before_checksum, current_checksum);
                assert!(before_checksum > 0);
                eprintln!("PTSR_AFFECTED_TIMING {}", serde_json::json!({"fixture":"impl-declaration","case":label,"iterations":20,"rounds":5,"before_ns":before_ns,"current_ns":current_ns,"before_parse_count":before_parse_count,"current_parse_count":current_parse_count,"before_checksum":before_checksum,"current_checksum":current_checksum,"has_ast":expected.0,"errors":expected.2.len(),"input_bytes":input.len(),"input_tokens":tokens.len(),"json_and_full_assertions_outside_clock":true,"affected_measurement":"before_ns"}));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
