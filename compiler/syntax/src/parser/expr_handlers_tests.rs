use super::*;
use chumsky::stream::Stream;

fn before_build_handle_expr<'src, I, K, P, T, E, A, B>(
    ident_for_expr: I,
    operation_keyword: K,
    pattern_for_expr: &P,
    type_parser_for_expr: &T,
    expr: &E,
    attr_list: &A,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    K: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let handler_param = pattern_for_expr
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((pattern, ty), default)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default,
        });

    let handler_param_list = delimited_with_cut(
        TokenKind::LParen,
        handler_param
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .or_not()
            .map(|params| params.unwrap_or_default()),
        TokenKind::RParen,
    );

    let handler_operation_name = ident_for_expr.or(thread_operation_keyword_ident());
    let handler_operation_entry = attr_list
        .clone()
        .then_ignore(operation_keyword)
        .then(handler_operation_name)
        .then(handler_param_list.clone())
        .then(block_expr.clone())
        .map_with_span(|(((attrs, name), params), body), span: Range<usize>| {
            HandlerEntry::Operation {
                attrs,
                name,
                params,
                body,
                span: range_to_span(span),
            }
        });

    let handler_return_entry = just(TokenKind::KeywordReturn)
        .ignore_then(ident_for_expr)
        .then(block_expr.clone())
        .map_with_span(
            |(value_ident, body), span: Range<usize>| HandlerEntry::Return {
                value_ident,
                body,
                span: range_to_span(span),
            },
        );

    let handler_literal = just(TokenKind::KeywordHandler)
        .ignore_then(ident_for_expr)
        .then(
            just(TokenKind::LBrace)
                .ignore_then(
                    choice((handler_operation_entry, handler_return_entry))
                        .repeated()
                        .at_least(1),
                )
                .then_ignore(just(TokenKind::RBrace)),
        )
        .map_with_span(|(name, entries), span: Range<usize>| HandlerDecl {
            name,
            entries,
            span: range_to_span(span),
        });

    just(TokenKind::KeywordHandle)
        .ignore_then(expr.clone())
        .then(just(TokenKind::KeywordWith).to(true).or_not())
        .then(handler_literal.clone())
        .map_with_span(
            |((target, with_present), handler), span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::Handle {
                    handle: HandleExpr {
                        target: Box::new(target),
                        handler,
                        with_keyword: with_present.unwrap_or(false),
                    },
                },
            },
        )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = lower.map(|name| Pattern {
        span: name.span,
        kind: super::super::PatternKind::Var(name),
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let keyword = super::super::identifiers::build_context_keyword(
        lower,
        "operation",
        TokenKind::KeywordOperation,
    );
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
        let attrs =
            super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            before_build_handle_expr(ident, keyword, &pattern, &ty, &expr, &attrs, &block),
            block,
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = lower.map(|name| Pattern {
        span: name.span,
        kind: super::super::PatternKind::Var(name),
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let keyword = super::super::identifiers::build_context_keyword(
        lower,
        "operation",
        TokenKind::KeywordOperation,
    );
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
        let attrs =
            super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            build_handle_expr(ident, keyword, &pattern, &ty, &expr, &attrs, &block),
            block,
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
fn handler_grammar_preserves_entry_kinds_arguments_and_error_spans() {
    for input in ["handle 1 with handler demo{operation get(x:Int=1){x} return result{result}}","handle 1 handler demo{return x{x}}","handle 1 with handler demo{operation get(){1}}","handle 1 with handler demo{operation get(x,){1}}","handle 1 with handler demo{operation spawn(){1} operation join(x){x} operation yield(){1}}","handle あ with handler 名{return 結果{結果}}","handle 1 with handler demo{@tag operation get(x){x}}","handle 1 with handler demo{}","handle 1 with handler demo{operation get(x:){x}}","handle 1 with handler demo{operation get(x=){x}}","handle 1 with handler demo{operation get(,){x}}","handle 1 with handler demo{operation get(x){x}","handle 1 with handler demo{return {x}}","handle 1 with handler demo{return x x}","handle 1 with handler demo{operation get x {x}}","handle 1 with handler demo{operation get(x y){x}}","handle 1 with handler demo{operation get(x){1} return r{r} operation get(){2}}","handle 1 with handler demo{operation get(x:Int,y:Int=1,){x}}","handle 1 with","handle"]{
  let tokens=token_stream(input);assert_eq!(outcome(input,&tokens,false),outcome(input,&tokens,true),"{input}");for n in 0..=tokens.len(){assert_eq!(outcome(input,&tokens[..n],false),outcome(input,&tokens[..n],true),"{input} prefix {n}");for tag in [TokenKind::Identifier,TokenKind::KeywordOperation,TokenKind::RParen,TokenKind::RBrace,TokenKind::Unknown]{let mut altered=tokens[..n].to_vec();altered.push((tag,input.len()..input.len()));assert_eq!(outcome(input,&altered,false),outcome(input,&altered,true),"{input} altered {n} {tag:?}");}}
 }
}
#[test]
fn handler_ast_preserves_optional_with_entries_target_and_spans() {
    for input in [
        "handle 1 with handler demo{operation get(x:Int=1){x} return result{result}}",
        "handle 1 handler demo{return x{x}}",
        "handle 1 with handler demo{operation spawn(){1}}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(expected.1["kind"]["kind"], "handle");
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(0, input.len() as u32)
        );
    }
    let name = super::super::Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(1, 4),
    };
    let target = Expr::identifier(name.clone());
    let entry = HandlerEntry::Return {
        value_ident: name.clone(),
        body: target.clone(),
        span: super::super::Span::new(0, 4),
    };
    let handler = HandlerDecl {
        name,
        entries: vec![entry],
        span: super::super::Span::new(0, 5),
    };
    for with_present in [None, Some(false), Some(true)] {
        let span = 0..10;
        let expected = Expr {
            span: range_to_span(span.clone()),
            kind: ExprKind::Handle {
                handle: HandleExpr {
                    target: Box::new(target.clone()),
                    handler: handler.clone(),
                    with_keyword: with_present.unwrap_or(false),
                },
            },
        };
        let current = make_handle_expr(target.clone(), with_present, handler.clone(), span);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_handlers_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let mut input = "1".to_string();
                for _ in 0..depth {
                    input = format!("handle {input} with handler demo{{return x{{x}}}}");
                }
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input =
                "handle 1 with handler demo{operation get(x:Int=1){x} return result{result}}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "handle");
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
            eprintln!("handlers fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
