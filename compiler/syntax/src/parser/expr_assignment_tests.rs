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

fn is_assignment_expression_error(error: &Simple<TokenKind>) -> bool {
    matches!(
        error.reason(),
        chumsky::error::SimpleReason::Custom(message) if message == ASSIGNMENT_EXPRESSION_ERROR
    )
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
