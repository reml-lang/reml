use super::*;
use chumsky::stream::Stream;

#[test]
fn parses_postfix_assignment_and_deferred_assignment_as_statements() {
    use crate::parser::{ExprKind, ParserDriver, StmtKind};

    for prefix in ["", "defer "] {
        let source = format!("fn probe() {{\n  {prefix}get_buffer()[index()] = 9\n  ()\n}}");
        let result = ParserDriver::parse(&source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let module = result.value.unwrap();
        let ExprKind::Block { statements, .. } = &module.functions[0].body.kind else {
            panic!("expected function block");
        };
        let expected = if prefix.is_empty() {
            let StmtKind::Assign { target, .. } = &statements[0].kind else {
                panic!("expected assignment statement");
            };
            target
        } else {
            let StmtKind::Defer { expr } = &statements[0].kind else {
                panic!("expected defer statement");
            };
            let ExprKind::Assign { target, .. } = &expr.kind else {
                panic!("expected deferred assignment");
            };
            target
        };
        let ExprKind::Index { target, index } = &expected.kind else {
            panic!("expected indexed target");
        };
        assert!(matches!(target.kind, ExprKind::Call { .. }));
        assert!(matches!(index.kind, ExprKind::Call { .. }));
    }
}

#[test]
fn postfix_assignment_uses_the_statement_only_diagnostic() {
    use crate::parser::ParserDriver;

    let result = ParserDriver::parse("fn probe() { if buffer[0] = 9 then () else () }");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains(ASSIGNMENT_EXPRESSION_ERROR)),
        "{:?}",
        result.diagnostics
    );
}

fn before_build_assign_target<'src, I, B, S>(
    ident_for_expr: I,
    ident_expr: B,
    separator: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
{
    let assign_field = choice((
        ident_for_expr,
        just(TokenKind::KeywordNew).map_with_span(|_, span: Range<usize>| Ident {
            name: "new".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordThen).map_with_span(|_, span: Range<usize>| Ident {
            name: "then".to_string(),
            span: range_to_span(span),
        }),
    ));
    ident_expr
        .then(separator.ignore_then(assign_field).repeated())
        .map(|(base, fields)| {
            fields.into_iter().fold(base, |acc, field| {
                let span = span_union(acc.span(), field.span);
                Expr::field_access(acc, field, span)
            })
        })
}
fn before_build_assignment<'src, A, E>(
    assign_target: A,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    assign_target
        .then_ignore(choice((
            just(TokenKind::Assign),
            just(TokenKind::ColonAssign),
        )))
        .then(expr.clone().cut())
        .map_with_span(|(target, value), span: Range<usize>| {
            Expr::assign(target, value, range_to_span(span))
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let ident_expr = ident.map(Expr::identifier);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    recursive(move |expr| {
        let assign_target = before_build_assign_target(ident, ident_expr, separator);
        choice((
            before_build_assignment(assign_target, &expr),
            super::super::scalar_literals::build_int_literal(source),
            ident_expr,
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let ident_expr = ident.map(Expr::identifier);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    recursive(move |expr| {
        let assign_target = build_assign_target(ident, ident_expr, separator);
        choice((
            recover_assignment_in_expression(assign_target, &expr, &[]),
            super::super::scalar_literals::build_int_literal(source),
            ident_expr,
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
        .filter(|error| !is_assignment_expression_error(error))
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

fn is_assignment_expression_error(error: &Simple<TokenKind>) -> bool {
    matches!(
        error.reason(),
        chumsky::error::SimpleReason::Custom(message) if message == ASSIGNMENT_EXPRESSION_ERROR
    )
}

#[test]
fn assignment_targets_chaining_and_error_spans_match_legacy() {
    for input in [
        "x := 1",
        "x.y := 1",
        "x::y := 1",
        "x.new.then := 1",
        "あ.い := う",
        "x := y := 1",
        "x::new := 1",
        "self.x := 1",
        "x :=",
        "x. := 1",
        "x.actor := 1",
        "x.use := 1",
        "x.match := 1",
        "x.spawn := 1",
        "x.join := 1",
        "x.0 := 1",
        "x[1] := 1",
        "x() := 1",
        "x = 1",
        "x : = 1",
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
                TokenKind::ColonAssign,
                TokenKind::KeywordThen,
                TokenKind::Dot,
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
fn assignment_ast_preserves_target_folding_boxed_values_and_spans() {
    for input in [
        "x := 1",
        "x.y := 1",
        "x::y := 1",
        "x.new.then := 1",
        "あ.い := う",
        "x := y := 1",
        "x = 1",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(expected.1["kind"]["kind"], "assign");
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        let operators = tokens_for_assignment(input);
        assert_eq!(errors.len(), operators.len(), "{input}: {errors:?}");
        assert!(errors.iter().all(is_assignment_expression_error));
        for span in operators {
            assert!(errors.iter().any(|error| error.span() == span));
        }
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(0, input.len() as u32)
        );
    }
}

#[test]
fn compound_assignment_reports_the_operator_in_expression_position() {
    let input = "x += 1";
    let (_, errors) = fixture_current(input)
        .then_ignore(just(TokenKind::EndOfFile))
        .then_ignore(end())
        .parse_recovery(Stream::from_iter(
            input.len()..input.len(),
            token_stream(input).into_iter(),
        ));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(is_assignment_expression_error(&errors[0]));
    assert_eq!(errors[0].span(), 2..4);
}

fn tokens_for_assignment(input: &str) -> Vec<Range<usize>> {
    token_stream(input)
        .into_iter()
        .filter_map(|(kind, span)| {
            matches!(kind, TokenKind::Assign | TokenKind::ColonAssign).then_some(span)
        })
        .collect()
}
#[test]
fn recursive_assignments_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "x := ".repeat(depth) + "1";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "x.new.then := y::field := 1";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "assign");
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
            eprintln!("assignment fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
