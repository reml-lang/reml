use super::*;
use chumsky::stream::Stream;

fn before_build_if_expr<'src, E, B>(
    expr: &E,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(|if_expr| {
        let if_head = just(TokenKind::KeywordIf)
            .map_with_span(move |_, span: Range<usize>| range_to_span(span))
            .then(expr.clone());

        let then_style_else = just(TokenKind::KeywordElse).ignore_then(expr.clone());
        let block_style_else =
            just(TokenKind::KeywordElse).ignore_then(choice((block_expr.clone(), if_expr.clone())));

        let if_then_expr = if_head
            .clone()
            .then_ignore(just(TokenKind::KeywordThen))
            .then(expr.clone())
            .then(then_style_else.or_not())
            .map(|(((if_span, condition), then_branch), else_branch)| {
                let end = else_branch
                    .as_ref()
                    .map_or_else(|| then_branch.span().end, |expr| expr.span().end);
                let full_span = Span::new(if_span.start, end);
                Expr::if_else_optional(condition, then_branch, else_branch, full_span)
            });

        let if_block_expr = if_head
            .then(block_expr.clone())
            .then(block_style_else.or_not())
            .map(|(((if_span, condition), then_branch), else_branch)| {
                let end = else_branch
                    .as_ref()
                    .map_or_else(|| then_branch.span().end, |expr| expr.span().end);
                let full_span = Span::new(if_span.start, end);
                Expr::if_else_optional(condition, then_branch, else_branch, full_span)
            });

        choice((if_then_expr, if_block_expr))
    })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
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
            before_build_if_expr(&expr, &block),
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
        let pattern = ident.map(|name| super::super::Pattern {
            span: name.span,
            kind: super::super::PatternKind::Var(name),
        });
        choice((
            build_if_expr(&expr, &block, &expr, &pattern),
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
            // 旧 if 構文との差分比較では、新しく受理する if let の開始語を除く。
            let mut expected: Vec<_> = error
                .expected()
                .filter(|token| **token != Some(TokenKind::KeywordLet))
                .map(|token| format!("{token:?}"))
                .collect();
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
fn if_grammar_preserves_then_and_block_else_rules_and_error_spans() {
    for input in [
        "if x then 1",
        "if x then 1 else 2",
        "if x then {1} else {2}",
        "if x {1}",
        "if x {1} else {2}",
        "if x {1} else if y {2} else {3}",
        "if あ then い else う",
        "if x then if y then 1 else 2",
        "if x {1} else 2",
        "if x {1} else if y then 2",
        "if x then",
        "if x then 1 else",
        "if x {1} else",
        "if x {1",
        "if x then {1} else {2",
        "if then 1",
        "if x 1",
        "if",
        "if x {if y then 1}",
        "if x then 1 else if y {2}",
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
                TokenKind::KeywordThen,
                TokenKind::KeywordElse,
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
fn if_ast_preserves_optional_else_branches_and_spans() {
    for input in [
        "if x then 1",
        "if x then 1 else 2",
        "if x {1}",
        "if x {1} else if y {2} else {3}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "if_else");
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
    let condition = Expr::identifier(super::super::Ident {
        name: "あ".to_string(),
        span: Span::new(1, 4),
    });
    let then_branch = Expr::identifier(super::super::Ident {
        name: "い".to_string(),
        span: Span::new(5, 8),
    });
    let otherwise = Expr::identifier(super::super::Ident {
        name: "う".to_string(),
        span: Span::new(9, 12),
    });
    for else_branch in [None, Some(otherwise)] {
        let end = else_branch
            .as_ref()
            .map_or_else(|| then_branch.span().end, |expr| expr.span().end);
        let expected = Expr::if_else_optional(
            condition.clone(),
            then_branch.clone(),
            else_branch.clone(),
            Span::new(0, end),
        );
        let current = make_if_expr(
            Span::new(0, 1),
            condition.clone(),
            then_branch.clone(),
            else_branch,
        );
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_if_expressions_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "if x then ".repeat(depth) + "1";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "if x {1} else if y {2} else {3}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "if_else");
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
            eprintln!("if fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
