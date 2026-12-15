use super::*;
use chumsky::stream::Stream;
use serde::Serialize;
use std::{cell::RefCell, rc::Rc};

fn before_build_attribute_parser<P, Q>(
    expr: P,
    ident: Q,
) -> impl ChumskyParser<TokenKind, Attribute, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
{
    let named_arg = ident
        .clone()
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone().cut())
        .map_with_span(|(name, value), span: Range<usize>| {
            Expr::assign(Expr::identifier(name), value, range_to_span(span))
        });
    let args = delimited_with_cut(
        TokenKind::LParen,
        named_arg
            .or(expr.clone())
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|values, span: Range<usize>| (values, Some(range_to_span(span))))
    .or_not();

    let at_attribute = just(TokenKind::At)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(ident.clone())
        .then(args.clone())
        .map(|((at_span, name), args)| {
            let (args, args_span) = args.unwrap_or_else(|| (Vec::new(), None));
            let span_start = at_span.start.min(name.span.start);
            let span_end = args_span
                .as_ref()
                .map(|span| span.end)
                .unwrap_or(name.span.end);
            Attribute {
                name,
                args,
                span: Span::new(span_start, span_end),
            }
        });

    at_attribute
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);
fn outcome<P, T>(parser: P, input: &str, tokens: &[(TokenKind, Range<usize>)]) -> Outcome
where
    P: ChumskyParser<TokenKind, T, Error = Simple<TokenKind>>,
    T: Serialize,
{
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
            )
        })
        .collect();
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}
macro_rules! parse_case {
    ($builder:ident,$input:expr,$tokens:expr) => {{
        let ident = super::super::identifiers::build_ident($input);
        let expr = choice((
            super::super::scalar_literals::build_int_literal($input),
            super::super::scalar_literals::build_bool_literal(),
            ident.map(Expr::identifier),
        ));
        outcome($builder(expr, ident), $input, $tokens)
    }};
}
#[test]
fn attribute_grammar_preserves_argument_precedence_and_error_spans() {
    for input in [
        "@あ",
        "@あ()",
        "@あ(x:42,true,)",
        "@あ(42,x)",
        "@あ(x:)",
        "@あ(",
        "@あ(42,",
        "@あ(x:9223372036854775808)",
        "@あ(42,,)",
        "@あ(x)",
    ] {
        let tokens: Vec<_> = crate::lexer::lex_source(input)
            .tokens
            .into_iter()
            .map(|token| {
                (
                    token.kind,
                    token.span.start as usize..token.span.end as usize,
                )
            })
            .collect();
        for n in 0..=tokens.len() {
            assert_eq!(
                parse_case!(build_attribute_parser, input, &tokens[..n]),
                parse_case!(before_build_attribute_parser, input, &tokens[..n]),
                "{input} prefix {n}"
            );
            for tag in [
                TokenKind::Colon,
                TokenKind::Comma,
                TokenKind::RParen,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_eq!(
                    parse_case!(build_attribute_parser, input, &altered),
                    parse_case!(before_build_attribute_parser, input, &altered),
                    "{input} altered {n}"
                );
            }
        }
    }
}
struct CloneProbe {
    label: &'static str,
    events: Rc<RefCell<Vec<&'static str>>>,
}
impl Clone for CloneProbe {
    fn clone(&self) -> Self {
        self.events.borrow_mut().push(self.label);
        Self {
            label: self.label,
            events: Rc::clone(&self.events),
        }
    }
}
impl CloneProbe {
    fn observe(&self) {
        let _ = self.label;
    }
}
macro_rules! clone_case {
    ($builder:ident,$input:expr,$tokens:expr) => {{
        let events = Rc::new(RefCell::new(Vec::new()));
        let ident_probe = CloneProbe {
            label: "ident",
            events: Rc::clone(&events),
        };
        let ident = super::super::identifiers::build_ident($input).map(move |name| {
            ident_probe.observe();
            name
        });
        let expr_probe = CloneProbe {
            label: "expr",
            events: Rc::clone(&events),
        };
        let expr = super::super::scalar_literals::build_int_literal($input).map(move |expr| {
            expr_probe.observe();
            expr
        });
        let parser = $builder(expr, ident);
        let after_build = events.borrow().clone();
        let result = outcome(parser, $input, $tokens);
        let all = events.borrow().clone();
        (after_build, all, result)
    }};
}
#[test]
fn ordinary_attributes_do_not_clone_parsers_during_parsing() {
    for input in ["@tag", "@tag(value:42)", "@tag(value:)"] {
        let tokens: Vec<_> = crate::lexer::lex_source(input)
            .tokens
            .into_iter()
            .map(|token| {
                (
                    token.kind,
                    token.span.start as usize..token.span.end as usize,
                )
            })
            .collect();
        let old = clone_case!(before_build_attribute_parser, input, &tokens);
        let current = clone_case!(build_attribute_parser, input, &tokens);
        assert!(!old.0.is_empty());
        assert_eq!(current.2, old.2, "{input}");
        assert_eq!(current.1, current.0, "{input}");
    }
}
