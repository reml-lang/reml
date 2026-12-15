use super::super::ast::Ident;
use super::*;
use crate::parser::ast::legacy_statement_shape;
use chumsky::stream::Stream;

fn before_build_raw_block<'src, S>(
    stmt_with_sep: &S,
) -> impl ChumskyParser<TokenKind, (Vec<Stmt>, Span), Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(stmt_with_sep.clone().repeated())
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|stmts, span: Range<usize>| (stmts, range_to_span(span)))
}

fn before_build_block_expr<'src, A, B>(
    attr_list: &A,
    raw_block: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, (Vec<Stmt>, Span), Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(raw_block.clone())
        .map(|(attrs, (stmts, span))| {
            if attrs.is_empty() {
                Expr::block(stmts, span)
            } else {
                Expr::block_with_attrs(stmts, attrs, span)
            }
        })
}

fn before_build_unsafe_expr<'src, A, B>(
    attr_list: &A,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then_ignore(just(TokenKind::KeywordUnsafe))
        .then(block_expr.clone())
        .map_with_span(|(leading_attrs, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Unsafe {
                body: Box::new(if leading_attrs.is_empty() {
                    body
                } else {
                    let body_span = body.span;
                    match body.kind {
                        ExprKind::Block {
                            comptime,
                            attrs,
                            statements,
                            defers,
                        } => {
                            let mut merged_attrs = leading_attrs;
                            merged_attrs.extend(attrs);
                            Expr {
                                span: body_span,
                                kind: ExprKind::Block {
                                    comptime,
                                    attrs: merged_attrs,
                                    statements,
                                    defers,
                                },
                            }
                        }
                        _ => body,
                    }
                }),
            },
        })
}

fn before_merge_unsafe_attrs(leading_attrs: Vec<Attribute>, body: Expr) -> Expr {
    if leading_attrs.is_empty() {
        body
    } else {
        let body_span = body.span;
        match body.kind {
            ExprKind::Block {
                comptime,
                attrs,
                statements,
                defers,
            } => {
                let mut merged_attrs = leading_attrs;
                merged_attrs.extend(attrs);
                Expr {
                    span: body_span,
                    kind: ExprKind::Block {
                        comptime,
                        attrs: merged_attrs,
                        statements,
                        defers,
                    },
                }
            }
            _ => body,
        }
    }
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let attrs = super::super::build_attribute_parser(expr.clone(), ident).repeated();
        let stmt = choice((
            just(TokenKind::KeywordDefer)
                .ignore_then(expr.clone())
                .map_with_span(|expr, span: Range<usize>| Stmt {
                    terminated_with_semicolon: false,
                    span: range_to_span(span),
                    kind: super::super::StmtKind::Defer {
                        expr: Box::new(expr),
                    },
                }),
            expr.clone().map_with_span(|expr, span: Range<usize>| Stmt {
                terminated_with_semicolon: false,
                span: range_to_span(span),
                kind: super::super::StmtKind::Expr {
                    expr: Box::new(expr),
                },
            }),
        ));
        let stmt_with_sep = stmt.then_ignore(just(TokenKind::Semicolon).repeated());
        let raw = before_build_raw_block(&stmt_with_sep);
        let block = before_build_block_expr(&attrs, &raw);
        let unsafe_expr = before_build_unsafe_expr(&attrs, &block);
        choice((
            unsafe_expr,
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
    recursive(move |expr| {
        let attrs = super::super::build_attribute_parser(expr.clone(), ident).repeated();
        let stmt = choice((
            just(TokenKind::KeywordDefer)
                .ignore_then(expr.clone())
                .map_with_span(|expr, span: Range<usize>| Stmt {
                    terminated_with_semicolon: false,
                    span: range_to_span(span),
                    kind: super::super::StmtKind::Defer {
                        expr: Box::new(expr),
                    },
                }),
            expr.clone().map_with_span(|expr, span: Range<usize>| Stmt {
                terminated_with_semicolon: false,
                span: range_to_span(span),
                kind: super::super::StmtKind::Expr {
                    expr: Box::new(expr),
                },
            }),
        ));
        let raw = build_raw_block(&stmt, source);
        let block = build_block_expr(&attrs, &raw);
        let unsafe_expr = build_unsafe_expr(&attrs, &block);
        choice((
            unsafe_expr,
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
    (ast.is_some(), legacy_statement_shape(ast), errors)
}
#[test]
fn blocks_preserve_attribute_and_defer_order_semicolons_and_error_spans() {
    for input in [
        "{}",
        "{1;2;}",
        "{{1};{2}}",
        "{defer x;defer y;1}",
        "@outer{1}",
        "@outer(1) @next {defer x;1}",
        "unsafe{}",
        "@outer unsafe @inner {1}",
        "@a @b unsafe @c @d {defer x;2}",
        "unsafe 1",
        "@a unsafe @b {",
        "{1;;2}",
        "{defer}",
        "@a(",
        "{9223372036854775808}",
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
                TokenKind::At,
                TokenKind::Semicolon,
                TokenKind::KeywordUnsafe,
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
fn unsafe_attributes_preserve_body_and_statement_defers() {
    let make_attr = |name: &str| Attribute {
        name: Ident {
            name: name.to_string(),
            span: Span::new(1, 2),
        },
        args: Vec::new(),
        span: Span::new(0, 2),
    };
    let expr = Expr::identifier(Ident {
        name: "あ".to_string(),
        span: Span::new(3, 6),
    });
    let stmt = Stmt {
        terminated_with_semicolon: false,
        span: expr.span,
        kind: super::super::StmtKind::Expr {
            expr: Box::new(expr.clone()),
        },
    };
    let defer = Stmt {
        terminated_with_semicolon: false,
        span: expr.span,
        kind: super::super::StmtKind::Defer {
            expr: Box::new(expr.clone()),
        },
    };
    for attrs in [
        vec![],
        vec![make_attr("first")],
        vec![make_attr("first"), make_attr("second")],
    ] {
        for body in [
            expr.clone(),
            Expr::block(vec![stmt.clone(), defer.clone()], Span::new(2, 8)),
            Expr::block_with_attrs(
                vec![stmt.clone(), defer.clone()],
                vec![make_attr("inner")],
                Span::new(2, 8),
            ),
        ] {
            let expected = before_merge_unsafe_attrs(attrs.clone(), body.clone());
            let current = merge_unsafe_attrs(attrs.clone(), body);
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
    let input = "@first @second unsafe @inner {defer x;1}";
    let tokens = token_stream(input);
    let (ast, errors) = fixture_current(input)
        .then_ignore(just(TokenKind::EndOfFile))
        .then_ignore(end())
        .parse_recovery(Stream::from_iter(
            input.len()..input.len(),
            tokens.into_iter(),
        ));
    assert!(errors.is_empty(), "{errors:?}");
    let ExprKind::Unsafe { body } = ast.unwrap().kind else {
        panic!("unsafe構文木")
    };
    let ExprKind::Block {
        comptime: false,
        attrs,
        statements,
        defers,
    } = body.kind
    else {
        panic!("block構文木")
    };
    assert_eq!(
        attrs
            .into_iter()
            .map(|attr| attr.name.name)
            .collect::<Vec<_>>(),
        vec!["first", "second", "inner"]
    );
    assert_eq!(statements.len(), 2);
    assert_eq!(defers.len(), 1);
}
#[test]
fn recursive_blocks_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "{".repeat(depth) + "1" + &"}".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "@outer unsafe @inner {defer x;1;{2}}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "unsafe");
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
            eprintln!("blocks fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
