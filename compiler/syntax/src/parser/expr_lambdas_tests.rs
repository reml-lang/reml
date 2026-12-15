use super::*;
use chumsky::stream::Stream;

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let pattern_for_lambda_param =
        super::super::pattern_grammar::build_lambda_parameter_pattern(ident);
    let type_parser_for_expr = fixture_type(ident);
    recursive(move |expr| {
        let lambda_param = pattern_for_lambda_param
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

        let lambda_params = delimited_with_cut(
            TokenKind::LParen,
            lambda_param
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        );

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
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block_expr = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        let lambda_body_expr = choice((block_expr.clone(), expr.clone())).boxed();
        let fn_lambda_expr = just(TokenKind::KeywordFn)
            .ignore_then(lambda_params.clone())
            .then(
                just(TokenKind::Arrow)
                    .ignore_then(type_parser_for_expr.clone().cut())
                    .or_not(),
            )
            .then_ignore(just(TokenKind::DoubleArrow))
            .then(lambda_body_expr.clone())
            .map_with_span(|((params, ret_type), body), span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::Lambda {
                    params,
                    ret_type,
                    body: Box::new(body),
                },
            });

        let bar_lambda_params = lambda_param
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .or_not()
            .map(|params| params.unwrap_or_default());

        let bar_lambda_empty = just(TokenKind::LogicalOr)
            .ignore_then(
                just(TokenKind::Arrow)
                    .ignore_then(type_parser_for_expr.clone().cut())
                    .or_not(),
            )
            .then(lambda_body_expr.clone())
            .map_with_span(|(ret_type, body), span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::Lambda {
                    params: Vec::new(),
                    ret_type,
                    body: Box::new(body),
                },
            });

        let bar_lambda_expr = just(TokenKind::Bar)
            .ignore_then(bar_lambda_params)
            .then_ignore(just(TokenKind::Bar))
            .then(
                just(TokenKind::Arrow)
                    .ignore_then(type_parser_for_expr.clone().cut())
                    .or_not(),
            )
            .then(lambda_body_expr.clone())
            .map_with_span(|((params, ret_type), body), span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::Lambda {
                    params,
                    ret_type,
                    body: Box::new(body),
                },
            });
        let bar_lambda_expr = choice((bar_lambda_empty, bar_lambda_expr));

        choice((
            bar_lambda_expr,
            fn_lambda_expr,
            block_expr,
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let pattern_for_lambda_param =
        super::super::pattern_grammar::build_lambda_parameter_pattern(ident);
    let type_parser_for_expr = fixture_type(ident);
    recursive(move |expr| {
        let lambda_param = build_lambda_parameter(&pattern_for_lambda_param, &type_parser_for_expr);
        let lambda_params = build_lambda_parameters(&lambda_param);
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
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block_expr = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        let lambda_body_expr = choice((block_expr.clone(), expr.clone())).boxed();
        let fn_lambda_body = choice((
            super::super::function_bodies::build_function_body(&lambda_body_expr, &block_expr),
            retired_lambda_arrow().ignore_then(lambda_body_expr.clone()),
        ))
        .boxed();
        let fn_lambda_expr =
            build_fn_lambda(&lambda_params, &type_parser_for_expr, &fn_lambda_body);
        let bar_lambda_expr =
            build_bar_lambda(lambda_param, &type_parser_for_expr, &lambda_body_expr);
        choice((
            bar_lambda_expr,
            fn_lambda_expr,
            block_expr,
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
    let stream = Stream::from_iter(
        input.len()..input.len(),
        tokens.iter().cloned().map(move |(kind, span)| {
            let kind = if before && kind == TokenKind::Assign {
                TokenKind::DoubleArrow
            } else {
                kind
            };
            (kind, span)
        }),
    );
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
fn lambda_grammar_supports_canonical_bodies_and_type_boundaries() {
    for body in [
        "fn(x: int) = x * 2",
        "fn(x: int) { x * 2 }",
        "fn(x: int) -> int { x * 2 }",
        "fn() -> () {}",
        "fn() -> () = {}",
        "fn() -> Unit {}",
        "|x: int, y: int| x + y",
        "|x: int,| x",
        "|(x, y): (int, int)| x + y",
        "|x: fn(int) -> int| x(20)",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert!(matches!(
            parsed.value.unwrap().functions[0].body.kind,
            ExprKind::Lambda { .. }
        ));
    }
}

#[test]
fn unadopted_lambda_syntax_is_rejected() {
    for body in [
        "fn(x: int = 1) = x",
        "fn(x = 1) => x",
        "|x: int = 1| x",
        "fn(x: int): int = x",
        "x => x",
        "fn(label x: int) = x",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn retired_arrow_diagnostic_repairs_only_lambda_bodies() {
    let test_expression = r#"test_parser(p) { case "x" => 42 }"#;
    for body in ["x * 2", "{ x * 2 }"] {
        let source =
            format!("fn check(p) = {{ let f = fn(x: int) -> int => {body}; {test_expression} }}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        let diagnostic = &parsed.diagnostics[0];
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.lambda.arrow_retired")
        );
        let arrow = source.find("=>").unwrap();
        let span = super::super::Span::new(arrow as u32, (arrow + 2) as u32);
        assert_eq!(diagnostic.primary_span(), Some(span));
        assert_eq!(diagnostic.fixits.len(), 1);
        assert_eq!(diagnostic.fixits[0].span(), span);
        assert_eq!(diagnostic.fixits[0].text(), Some("="));
        let repaired = source.replacen("=>", "=", 1);
        let parsed = super::super::ParserDriver::parse(&repaired);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }
}

#[test]
fn lambda_ast_preserves_empty_parameters_return_type_body_and_spans() {
    for input in [
        "fn() = 1",
        "fn(x:Int,y,) -> Int = {x}",
        "fn((a,b),_) = a",
        "|| 1",
        "|| -> Int {1}",
        "|x:Int,y,| -> Int {x}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "lambda");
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
    let name = super::super::Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(1, 4),
    };
    let body = Expr::identifier(name.clone());
    let ty = TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name: name.clone() },
        annotation_kind: None,
    };
    let param = Param {
        external_label: None,
        span: name.span,
        pattern: Pattern {
            span: name.span,
            kind: super::super::PatternKind::Var(name),
        },
        type_annotation: Some(ty.clone()),
        default: Some(body.clone()),
    };
    for params in [vec![], vec![param.clone()], vec![param.clone(), param]] {
        for ret_type in [None, Some(ty.clone())] {
            let span = 0..10;
            let expected = Expr {
                span: range_to_span(span.clone()),
                kind: ExprKind::Lambda {
                    params: params.clone(),
                    ret_type: ret_type.clone(),
                    body: Box::new(body.clone()),
                },
            };
            let current = make_lambda_expr(params.clone(), ret_type, body.clone(), span);
            assert_eq!(
                serde_json::to_value(current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
}
#[test]
fn recursive_lambdas_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "fn(x) = ".repeat(depth) + "1";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "fn(x:Int,y,) -> Int = {|z| z}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "lambda");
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
            eprintln!("lambdas fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

fn fixture_type<'src, I>(
    ident: I,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, super::super::Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    })
}
