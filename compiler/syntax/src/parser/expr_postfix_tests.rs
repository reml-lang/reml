use super::*;
use crate::parser::delimited_with_cut;
use chumsky::stream::Stream;

#[test]
fn grouped_with_requires_calls_names_and_a_block() {
    for source in [
        "fn main() = with value as x { x }",
        "fn main() = with open() x { x }",
        "fn main() = with open() as { 1 }",
        "fn main() = with open() as x, other() as y x + y",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let atom = choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen),
        ))
        .boxed();
        build_postfix(source, ident, &expr, &atom, &[])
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
#[test]
fn old_named_argument_separator_is_diagnosed_at_equals() {
    let input = "f(indent = 4)";
    let (ast, errors) = fixture_current(input).parse_recovery(Stream::from_iter(
        input.len()..input.len(),
        token_stream(input).into_iter(),
    ));
    assert!(ast.is_some(), "recover the call for diagnostics");
    assert!(errors.iter().any(|error| {
        error.span() == (9..10)
            && matches!(
                error.reason(),
                chumsky::error::SimpleReason::Custom(message)
                    if message.contains("`:`")
            )
    }));
}

#[test]
fn record_update_uses_dot_brace_and_rejects_legacy_forms() {
    for (source, accepted) in [
        ("fn f() = p.{ x: 1 }", true),
        ("fn f() = make().{ x, y: 2, }", true),
        ("fn f() = p.{ x: 1 }.x", true),
        ("fn f() = p.{ x: 1 }.{ y: 2 }", true),
        ("fn f() = p\n  .{ x: 1 }", true),
        ("fn f() = { let q = p.{ x: 1 }; q }", true),
        ("fn f() = (try get()).{ x: 1 }", true),
        ("fn f() = run() <| x => { x }", true),
        ("fn f() = run() <| () => { 1 }", true),
        ("fn f() = p.{}", false),
        ("fn f() = { ..p, x: 1 }", false),
        ("fn f() = { ..p }", false),
        ("fn f() = { x: 1, ..p }", false),
        ("fn f() = p with { x: 1 }", false),
        ("fn f() = run() with |x| { x }", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn state_writes_are_spelled_write_and_mut_is_not_a_modifier() {
    for (source, accepted) in [
        ("fn f(a: &write int[]) -> Unit !{write} = ()", true),
        ("fn f() -> Unit !{io, write} = ()", true),
        ("type T = { n: int }\nimpl T { fn set(&write self) = () }", true),
        ("type T = { n: int }\nimpl T { fn get(&self) = () }", true),
        ("fn f(a: &mut int[]) = ()", false),
        ("fn f() -> Unit !{mut} = ()", false),
        ("fn f() -> Unit !{io, mut} = ()", false),
        ("type T = { n: int }\nimpl T { fn set(&mut self) = () }", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn typed_bar_lambdas_and_omitted_delimiters_are_rejected() {
    for (source, accepted) in [
        ("fn f() = (x, y) => x + y", true),
        ("fn f() = () => { 1 }", true),
        ("fn f() = fn(x: int) -> int = x", true),
        ("fn f(x) = match x with | a -> a", true),
        ("fn f(xs) = for x in xs do g(x)", true),
        ("fn f<T>() -> T where T: Show !{io} = g()", true),
        ("fn f() = |x| x", false),
        ("fn f() = || 1", false),
        ("fn f() = |x: int| x", false),
        ("fn f() = |x| -> int x", false),
        ("fn f() = || -> int 1", false),
        ("fn f(x) = match x with a -> a", false),
        ("fn f(xs) = for x in xs g(x)", false),
        ("fn f(c) = while c g()", false),
        ("fn f<T>() -> T !{io} where T: Show = g()", false),
    ] {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert_eq!(
            parsed.diagnostics.is_empty(),
            accepted,
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}
