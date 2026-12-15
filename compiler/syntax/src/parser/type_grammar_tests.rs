use super::*;
use chumsky::stream::Stream;

#[test]
fn canonical_type_parentheses_preserve_arrow_parameters_and_union_scope() {
    use crate::parser::ParserDriver;

    for (input, expected) in [
        ("(int)", "int"),
        ("(int,)", "(int,)"),
        ("(count: int)", "(count: int,)"),
        ("(int, bool) -> string", "fn(int, bool) -> string"),
        ("((int, bool)) -> string", "fn((int, bool)) -> string"),
        ("((int,)) -> string", "fn((int,)) -> string"),
        ("() -> int", "fn() -> int"),
        ("(()) -> int", "fn(()) -> int"),
        ("int -> (bool -> string)", "fn(int) -> fn(bool) -> string"),
        ("int -> bool | string", "fn(int) -> bool | string"),
        ("int | bool -> string", "int | (fn(bool) -> string)"),
        ("(int -> bool) | string", "(fn(int) -> bool) | string"),
        ("(int | bool) -> string", "fn(int | bool) -> string"),
        ("&(int | bool)", "&(int | bool)"),
    ] {
        let parse = |annotation: &str| {
            let result = ParserDriver::parse(&format!("fn sample(value: {annotation}) = value"));
            assert!(
                result.diagnostics.is_empty(),
                "{annotation}: {:?}",
                result.diagnostics
            );
            result.value.unwrap().functions[0].params[0]
                .type_annotation
                .as_ref()
                .unwrap()
                .render()
        };
        assert_eq!(parse(input), expected);
        assert_eq!(parse(expected), expected);
    }
}

#[test]
fn published_type_annotations_keep_their_original_parentheses_meaning() {
    use crate::parser::ParserDriver;

    let source = "fn exported(value: (int)) -> (int) = value";
    for (syntax, expected) in [
        (TypeSyntaxVersion::LegacyTuple, "(int,)"),
        (TypeSyntaxVersion::Grouped, "int"),
    ] {
        let result = ParserDriver::parse_with_type_syntax(source, syntax);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let module = result.value.unwrap();
        let function = &module.functions[0];
        assert_eq!(
            function.params[0]
                .type_annotation
                .as_ref()
                .unwrap()
                .render(),
            expected
        );
        assert_eq!(function.ret_type.as_ref().unwrap().render(), expected);
    }
}

fn before_build_type_definition<'src, I, L, Q, E>(
    source: &'src str,
    ident: I,
    lower_ident: L,
    qualified_ident: Q,
    expr: &E,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(|ty| {
        let args = ty
            .clone()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt));

        let string_literal_type =
            just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| TypeAnnot {
                span: range_to_span(span.clone()),
                kind: TypeKind::Literal {
                    value: TypeLiteral::String {
                        value: parse_string_literal_value(source, span),
                    },
                },
                annotation_kind: None,
            });

        let int_literal_type = just(TokenKind::IntLiteral).try_map(move |_, span: Range<usize>| {
            let slice = &source[span.start..span.end];
            let (value, _) = parse_integer_literal(slice)
                .ok_or_else(|| Simple::custom(span.clone(), "整数リテラルがi64範囲外です"))?;
            Ok(TypeAnnot {
                span: range_to_span(span),
                kind: TypeKind::Literal {
                    value: TypeLiteral::Int {
                        value,
                        raw: slice.to_string(),
                    },
                },
                annotation_kind: None,
            })
        });

        let tuple_element_labeled = ident
            .then_ignore(just(TokenKind::Colon))
            .then(ty.clone())
            .map(|(label, ty)| TypeTupleElement {
                label: Some(label),
                ty,
            });

        let tuple_element = choice((
            tuple_element_labeled,
            ty.clone().map(|ty| TypeTupleElement { label: None, ty }),
        ));

        let tuple_type = delimited_with_cut(
            TokenKind::LParen,
            tuple_element
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        )
        .map_with_span(|elements, span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Tuple { elements },
            annotation_kind: None,
        });

        let slice_type =
            delimited_with_cut(TokenKind::LBracket, ty.clone().cut(), TokenKind::RBracket)
                .map_with_span(|element, span: Range<usize>| TypeAnnot {
                    span: range_to_span(span),
                    kind: TypeKind::Slice {
                        element: Box::new(element),
                    },
                    annotation_kind: None,
                });

        let simple = qualified_ident.map(|name| TypeAnnot {
            span: name.span,
            kind: TypeKind::Ident { name },
            annotation_kind: None,
        });

        let app = qualified_ident.then(args.clone()).map_with_span(
            |(callee, args), span: Range<usize>| TypeAnnot {
                span: range_to_span(span),
                kind: TypeKind::App { callee, args },
                annotation_kind: None,
            },
        );

        let projection_trait = qualified_ident.then(args.clone().or_not()).map_with_span(
            |(name, args), span: Range<usize>| TraitRef {
                name,
                args: args.unwrap_or_default(),
                span: range_to_span(span),
            },
        );

        let projection_type = just(TokenKind::Lt)
            .ignore_then(ty.clone().cut())
            .then_ignore(just(TokenKind::KeywordAs).cut())
            .then(projection_trait.clone().cut())
            .then_ignore(just(TokenKind::Gt).cut())
            .then_ignore(just(TokenKind::ColonColon).cut())
            .then(ident.cut())
            .map_with_span(
                |((self_type, trait_ref), item), span: Range<usize>| TypeAnnot {
                    span: range_to_span(span),
                    kind: TypeKind::Projection {
                        self_type: Box::new(self_type),
                        trait_ref,
                        item,
                    },
                    annotation_kind: None,
                },
            );

        let array_type = build_array_type(
            &ty,
            build_array_length(source, qualified_ident, &projection_type),
        );

        let via_projection_keyword = lower_ident.try_map(|ident, span| {
            if ident.name == "via" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        });
        let witness_projection_type = via_projection_keyword
            .ignore_then(just(TokenKind::LParen))
            .ignore_then(projection_trait.cut())
            .then_ignore(just(TokenKind::KeywordFor).cut())
            .then(ty.clone().cut())
            .then_ignore(just(TokenKind::RParen).cut())
            .then_ignore(just(TokenKind::ColonColon).cut())
            .then(ident.cut())
            .map_with_span(
                |((trait_ref, self_type), item), span: Range<usize>| TypeAnnot {
                    span: range_to_span(span),
                    kind: TypeKind::WitnessProjection {
                        trait_ref,
                        self_type: Box::new(self_type),
                        item,
                    },
                    annotation_kind: None,
                },
            );

        let record_field = ident
            .then_ignore(just(TokenKind::Colon))
            .then(ty.clone().cut())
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

        let record_type = delimited_with_cut(
            TokenKind::LBrace,
            record_field
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RBrace,
        )
        .map_with_span(|fields, span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Record { fields },
            annotation_kind: None,
        });

        let variant_record_payload = delimited_with_cut(
            TokenKind::LBrace,
            record_field
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RBrace,
        )
        .map(|fields| VariantPayload::Record { fields });

        let variant_tuple_payload = delimited_with_cut(
            TokenKind::LParen,
            tuple_element
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        )
        .map(|elements| VariantPayload::Tuple { elements });

        let variant_payload = choice((variant_record_payload, variant_tuple_payload));

        let fn_param_labeled = ident
            .then_ignore(just(TokenKind::Colon))
            .then(ty.clone())
            .map(|(label, ty)| (Some(label), ty));

        let fn_param_unlabeled = ty.clone().map(|ty| (None, ty));

        let fn_param = choice((fn_param_labeled, fn_param_unlabeled));

        let fn_type_generics = just(TokenKind::Lt)
            .ignore_then(ident.separated_by(just(TokenKind::Comma)).at_least(1))
            .then_ignore(just(TokenKind::Gt));
        let fn_type = just(TokenKind::KeywordUnsafe)
            .or_not()
            .then_ignore(just(TokenKind::KeywordFn))
            .then(fn_type_generics.or_not().map(Option::unwrap_or_default))
            .then(delimited_with_cut(
                TokenKind::LParen,
                fn_param
                    .clone()
                    .cut()
                    .separated_by(just(TokenKind::Comma))
                    .allow_trailing()
                    .or_not()
                    .map(|params| params.unwrap_or_default()),
                TokenKind::RParen,
            ))
            .then_ignore(just(TokenKind::Arrow))
            .then(ty.clone().cut())
            .map_with_span(
                |(((unsafe_token, generics), params), ret_ty), span: Range<usize>| {
                    let (param_labels, params) =
                        params
                            .into_iter()
                            .fold((Vec::new(), Vec::new()), |mut acc, entry| {
                                acc.0.push(entry.0);
                                acc.1.push(entry.1);
                                acc
                            });
                    TypeAnnot {
                        span: range_to_span(span),
                        kind: TypeKind::Fn {
                            requires_unsafe: unsafe_token.is_some(),
                            generics,
                            params,
                            param_labels,
                            ret: Box::new(ret_ty),
                        },
                        annotation_kind: None,
                    }
                },
            );

        let atom = recursive(|atom| {
            // &write T の先読みも含めて、途中までの入力でのエラー位置を比較する。
            let write = lower_ident
                .then(
                    any()
                        .map_with_span(|_, span: Range<usize>| span.start)
                        .rewind(),
                )
                .try_map(|(word, next), span| {
                    if word.name == "write" && next > word.span.end as usize {
                        Ok(())
                    } else {
                        Err(Simple::expected_input_found(span, Vec::new(), None))
                    }
                })
                .ignore_then(atom.clone())
                .map(|target| (true, target));
            let legacy = just(TokenKind::KeywordMut)
                .or_not()
                .then(atom.clone())
                .map(|(marker, target)| (marker.is_some(), target));
            let ref_type = just(TokenKind::Ampersand)
                .ignore_then(write.or(legacy).cut())
                .map_with_span(|(mutable, target), span: Range<usize>| TypeAnnot {
                    span: range_to_span(span),
                    kind: TypeKind::Ref {
                        target: Box::new(target),
                        mutable,
                    },
                    annotation_kind: None,
                });
            let projection_or_fn =
                choice((witness_projection_type, projection_type, fn_type)).boxed();
            let aggregate = choice((tuple_type, record_type, array_type)).boxed();
            let leaf = choice((
                slice_type,
                app,
                simple,
                string_literal_type,
                int_literal_type,
            ))
            .boxed();
            let base = choice((projection_or_fn, aggregate, leaf));
            choice((ref_type, base))
        });

        let arrow_type = atom
            .clone()
            .then(just(TokenKind::Arrow).ignore_then(ty.clone()).or_not())
            .map(|(left, ret_opt)| {
                if let Some(ret_ty) = ret_opt {
                    let span = Span::new(left.span.start, ret_ty.span.end);
                    let left_span = left.span;
                    let left_annotation_kind = left.annotation_kind;
                    match left.kind {
                        TypeKind::Tuple { elements } => TypeAnnot {
                            span,
                            kind: TypeKind::Fn {
                                requires_unsafe: false,
                                generics: Vec::new(),
                                params: elements.iter().map(|elem| elem.ty.clone()).collect(),
                                param_labels: elements
                                    .iter()
                                    .map(|elem| elem.label.clone())
                                    .collect(),
                                ret: Box::new(ret_ty),
                            },
                            annotation_kind: None,
                        },
                        other_kind => {
                            let param = TypeAnnot {
                                span: left_span,
                                kind: other_kind,
                                annotation_kind: left_annotation_kind,
                            };
                            TypeAnnot {
                                span,
                                kind: TypeKind::Fn {
                                    requires_unsafe: false,
                                    generics: Vec::new(),
                                    params: vec![param],
                                    param_labels: vec![None],
                                    ret: Box::new(ret_ty),
                                },
                                annotation_kind: None,
                            }
                        }
                    }
                } else {
                    left
                }
            });

        let union_variant_payload = ident.then(variant_payload.clone()).map_with_span(
            |(name, payload), span: Range<usize>| TypeUnionVariant::Variant {
                name,
                payload: Some(payload),
                span: range_to_span(span),
            },
        );

        let union_variant = choice((
            union_variant_payload,
            arrow_type.clone().map(|ty| TypeUnionVariant::Type { ty }),
        ));

        union_variant
            .clone()
            .separated_by(just(TokenKind::Bar))
            .at_least(1)
            .map_with_span(|mut variants, span: Range<usize>| {
                if variants.len() == 1 {
                    match variants.pop().unwrap() {
                        TypeUnionVariant::Type { ty } => ty,
                        variant => TypeAnnot {
                            span: range_to_span(span),
                            kind: TypeKind::Union {
                                variants: vec![variant],
                            },
                            annotation_kind: None,
                        },
                    }
                } else {
                    TypeAnnot {
                        span: range_to_span(span),
                        kind: TypeKind::Union { variants },
                        annotation_kind: None,
                    }
                }
            })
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
    let ident = super::super::identifiers::build_ident(input);
    let lower = super::super::identifiers::build_lower_ident(input);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let qualified = super::super::name_paths::build_qualified_ident(ident, separator, tail);
    let expr = super::super::scalar_literals::build_int_literal(input);
    let stream = Stream::from_iter(input.len()..input.len(), tokens.iter().cloned());
    let (ast, errors) = if before {
        before_build_type_definition(input, ident, lower, qualified, &expr).parse_recovery(stream)
    } else {
        build_type_definition(input, ident, lower, qualified, &expr).parse_recovery(stream)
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

fn assert_matches_previous_type_grammar(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    context: &str,
) {
    let previous = outcome(input, tokens, true);
    let mut current = outcome(input, tokens, false);
    for (old, new) in previous.2.iter().zip(&mut current.2) {
        // 後置配列を追加したため、型の直後には角括弧も期待できる。
        let bracket = "Some(LBracket)";
        if !old.2.iter().any(|token| token == bracket) {
            new.2.retain(|token| token != bracket);
        }
    }
    assert_eq!(current, previous, "{input} {context}");
}

#[test]
fn type_grammar_preserves_branch_precedence_cuts_labels_and_error_spans() {
    for input in [
        "Int",
        "Module.Int",
        "List<Int>",
        "\"a\\n\"",
        "9223372036854775808",
        "42",
        "(Int,Str)",
        "(a:Int,b:Str,)",
        "()",
        "[Int]",
        "[Int;3]",
        "[Int;-1]",
        "[Int;x]",
        "[Int;9223372036854775808]",
        "{a:Int=42,b:Str,}",
        "<Int as Trait<Str>>::Item",
        "via(Trait<Str> for Int)::Item",
        "via(Trait for)::Item",
        "viaWrong(Trait for Int)::Item",
        "fn() -> Int",
        "fn(x:Int,Str,) -> Bool",
        "fn<T>(T) -> T",
        "fn<T, U>(value:T) -> fn<V>(V) -> (T,U,V)",
        "fn<>(Int) -> Int",
        "(a:Int,Str) -> Bool",
        "Int -> Str -> Bool",
        "Int|Str",
        "Some(Int)|None()",
        "Record{a:Int=42}|Tuple(Int)",
        "&mut Int",
        "&write Int",
        "&&Int",
        "(Int,",
        "<Int as Trait>::",
        "{a:Int=",
    ] {
        let tokens = token_stream(input);
        assert_matches_previous_type_grammar(input, &tokens, "full input");
        for n in 0..=tokens.len() {
            assert_matches_previous_type_grammar(input, &tokens[..n], &format!("prefix {n}"));
            for tag in [
                TokenKind::Arrow,
                TokenKind::Bar,
                TokenKind::RParen,
                TokenKind::Gt,
                TokenKind::KeywordFor,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_matches_previous_type_grammar(
                    input,
                    &altered,
                    &format!("altered {n} {tag:?}"),
                );
            }
        }
    }
}
#[test]
fn arrow_and_union_types_preserve_clone_order_annotation_kinds_and_labels() {
    for input in [
        "(a:Int,b:Str) -> Bool",
        "Int -> Bool",
        "(Int,Str)",
        "Int",
        "Int|Str|Bool",
        "Some(Int)",
    ] {
        let tokens = token_stream(input);
        assert_eq!(
            outcome(input, &tokens, false),
            outcome(input, &tokens, true),
            "{input}"
        );
    }
    for annotation_kind in [
        None,
        Some(super::super::ast::AnnotationKind::Return),
        Some(super::super::ast::AnnotationKind::HandlerResume),
        Some(super::super::ast::AnnotationKind::Operation),
    ] {
        let left = TypeAnnot {
            span: Span::new(0, 3),
            kind: TypeKind::Ident {
                name: Ident {
                    name: "あ".to_string(),
                    span: Span::new(0, 3),
                },
            },
            annotation_kind,
        };
        let ret = TypeAnnot {
            span: Span::new(8, 11),
            kind: TypeKind::Ident {
                name: Ident {
                    name: "終".to_string(),
                    span: Span::new(8, 11),
                },
            },
            annotation_kind: None,
        };
        let preserved = make_arrow_type(left.clone(), None);
        assert_eq!(
            serde_json::to_value(&preserved).unwrap(),
            serde_json::to_value(&left).unwrap()
        );
        let converted = make_arrow_type(left.clone(), Some(ret));
        match converted.kind {
            TypeKind::Fn {
                params,
                param_labels,
                ..
            } => {
                assert_eq!(params.len(), 1);
                assert_eq!(param_labels.len(), 1);
                assert_eq!(
                    serde_json::to_value(&params[0]).unwrap(),
                    serde_json::to_value(&left).unwrap()
                );
            }
            _ => panic!("arrowは関数型へ投影する"),
        }
    }
}
#[test]
fn recursive_types_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "List<".repeat(depth) + "Int" + &">".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "{a:List<Int> = 42,b:(x:Int,Str)->Bool}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0, "固定性能入力が型全体を通る");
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
            eprintln!("type fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
