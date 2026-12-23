use super::*;
use chumsky::stream::Stream;

#[test]
fn do_bodies_use_expressions_or_an_assignment_statement() {
    use crate::parser::{ParserDriver, StmtKind};

    for head in ["for x in xs", "while ready()", "while let Some(x) = next()"] {
        for (source_body, expected_assignment) in [("(work())", false), ("total[0] = 42", true)] {
            let source = format!("fn run() = {head} do {source_body}");
            let parsed = ParserDriver::parse(&source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{source}: {:?}",
                parsed.diagnostics
            );
            let module = parsed.value.expect("ループを含むモジュール");
            let body = match &module.functions[0].body.kind {
                ExprKind::For { end, .. } => end,
                ExprKind::While { body, .. } => body,
                kind => panic!("ループを期待: {kind:?}"),
            };
            if expected_assignment {
                let ExprKind::Block { statements, .. } = &body.kind else {
                    panic!("代入文を含むブロックを期待: {body:?}");
                };
                assert_eq!(statements.len(), 1);
                assert!(matches!(statements[0].kind, StmtKind::Assign { .. }));
            } else {
                assert!(matches!(body.kind, ExprKind::Call { .. }), "{body:?}");
            }
        }
    }
}

#[test]
fn loop_separators_are_distinct_from_retired_effect_do() {
    use crate::diagnostic::DiagnosticSeverity;
    use crate::parser::ParserDriver;

    for source in [
        "fn run() = do State::get()",
        "fn run() = while false do do State::get()",
        "fn run() = for x in xs do",
        "fn run() = while ready() do let x = 0",
        "fn run() = while let Some(x) = next() do",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error),
            "{source}: {:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn rejects_retired_clauses_and_keeps_same_named_calls() {
    use crate::parser::ParserDriver;

    for clause in [
        "invariant(true)",
        "decreases(n)",
        "invariant(n >= 0) decreases(n)",
    ] {
        let source = format!("fn run(n: i64) {{ while n > 0 {clause} {{ () }} }}");
        let result = ParserDriver::parse(&source);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("証明節は廃止")),
            "{source}: {:?}",
            result.diagnostics
        );
    }
    let source = "fn run() { while false do invariant(true); decreases(42) }";
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

fn before_build_while_expr<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordWhile)
        .ignore_then(expr.clone())
        .then(expr.clone())
        .map_with_span(|(condition, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::While {
                pattern: None,
                condition: Box::new(condition),
                body: Box::new(body),
            },
        })
}

fn before_build_for_expr<'src, P, E>(
    pattern_for_expr: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordFor)
        .ignore_then(pattern_for_expr.clone())
        .then_ignore(just(TokenKind::KeywordIn))
        .then(expr.clone())
        .then(expr.clone())
        .map_with_span(|((pattern, iterator), body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::For {
                pattern,
                start: Box::new(iterator),
                end: Box::new(body),
            },
        })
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
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            before_build_while_expr(&expr),
            before_build_for_expr(&pattern, &expr),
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
        let attrs = empty().to(Vec::<super::super::Attribute>::new());
        let block = super::super::expr_blocks::build_block_expr(&attrs, &raw);
        choice((
            build_while_expr(source, &expr, &expr, &expr),
            build_for_expr(&pattern, &expr, &expr),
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
fn ordinary_while_and_for_keep_grammar_and_diagnostics() {
    for input in [
        "while x {1}",
        "while x",
        "for x in 1 {2}",
        "for あ in xs {1}",
        "for x 1 {2}",
        "for x in 1",
        "for in 1 {2}",
        "for x in while y {1} {2}",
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
                TokenKind::KeywordIn,
                TokenKind::RParen,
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
fn loop_ast_preserves_conditions_bodies_and_spans() {
    for (input, kind) in [("while x {1}", "while"), ("for x in 1 {2}", "for")] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(expected.1["kind"]["kind"], kind);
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
}
#[test]
fn recursive_loops_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "while x {".repeat(depth) + "1" + &"}".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "while x {for x in 1 {2}}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "while");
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
            eprintln!("loops fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
