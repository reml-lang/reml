use super::*;
use chumsky::stream::Stream;
use serde::Serialize;
use std::{cell::RefCell, rc::Rc};

fn before_build_let_decl_parser<P, Q, R, S, T>(
    pattern_var: Q,
    lower_ident: S,
    params: T,
    type_parser: R,
    expr: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
    S: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
    T: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone,
{
    let let_fn_decl = just(TokenKind::KeywordLet)
        .ignore_then(lower_ident)
        .then(params)
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .map_with_span(|(((name, params), ret_type), body), span: Range<usize>| {
            let lambda_span = Span::new(name.span.start, body.span().end);
            let lambda = Expr {
                span: lambda_span,
                kind: ExprKind::Lambda {
                    params,
                    ret_type,
                    body: Box::new(body),
                },
            };
            let pattern = Pattern {
                span: name.span,
                kind: PatternKind::Var(name),
            };
            Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                kind: DeclKind::Let {
                    comptime: false,
                    pattern,
                    value: lambda,
                    type_annotation: None,
                },
                span: range_to_span(span),
            }
        });

    let let_decl = just(TokenKind::KeywordLet)
        .ignore_then(pattern_var)
        .then(just(TokenKind::Colon).ignore_then(type_parser).or_not())
        .then_ignore(just(TokenKind::Assign))
        .then(expr)
        .map_with_span(|((pattern, ty), value), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            kind: DeclKind::Let {
                comptime: false,
                pattern,
                value,
                type_annotation: ty,
            },
            span: range_to_span(span),
        });

    choice((let_fn_decl, let_decl))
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
        let lower = super::super::identifiers::build_lower_ident($input);
        let pattern = ident.map(|name| Pattern {
            span: name.span,
            kind: PatternKind::Var(name),
        });
        let params = super::super::delimited_with_cut(
            TokenKind::LParen,
            ident
                .map(|name| Param {
                    external_label: None,
                    span: name.span,
                    pattern: Pattern {
                        span: name.span,
                        kind: PatternKind::Var(name),
                    },
                    type_annotation: None,
                    default: None,
                })
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        );
        let ty = ident.map(|name| TypeAnnot {
            span: name.span,
            kind: super::super::TypeKind::Ident { name },
            annotation_kind: None,
        });
        let expr = super::super::scalar_literals::build_int_literal($input);
        outcome($builder(pattern, lower, params, ty, expr), $input, $tokens)
    }};
}
#[test]
fn function_and_value_bindings_preserve_order_and_incomplete_input_errors() {
    for input in [
        "let あ = 42",
        "let あ: int = 42",
        "let あ() = 42",
        "let あ(x,y,) -> Int = 42",
        "let あ(x) -> = 42",
        "let あ: = 42",
        "let あ(x",
        "let Upper() = 42",
        "let あ(x) = 9223372036854775808",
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
        let old = parse_case!(before_build_let_decl_parser, input, &tokens);
        let current = parse_case!(build_let_decl_parser, input, &tokens);
        assert_eq!(current, old, "{input}");
        for n in 0..=tokens.len() {
            assert_eq!(
                parse_case!(build_let_decl_parser, input, &tokens[..n]),
                parse_case!(before_build_let_decl_parser, input, &tokens[..n]),
                "{input} prefix {n}"
            );
            for tag in [
                TokenKind::Colon,
                TokenKind::Arrow,
                TokenKind::LParen,
                TokenKind::KeywordLet,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_eq!(
                    parse_case!(build_let_decl_parser, input, &altered),
                    parse_case!(before_build_let_decl_parser, input, &altered),
                    "{input} altered {n} {tag:?}"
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
        let ident = super::super::identifiers::build_ident($input);
        let pattern = ident.map(|name| Pattern {
            span: name.span,
            kind: PatternKind::Var(name),
        });
        let params = just(TokenKind::LParen)
            .ignore_then(just(TokenKind::RParen))
            .to(Vec::<Param>::new());
        let type_probe = CloneProbe {
            label: "type",
            events: Rc::clone(&events),
        };
        let ty = ident.map(move |name| {
            type_probe.observe();
            TypeAnnot {
                span: name.span,
                kind: super::super::TypeKind::Ident { name },
                annotation_kind: None,
            }
        });
        let expr_probe = CloneProbe {
            label: "expr",
            events: Rc::clone(&events),
        };
        let expr = super::super::scalar_literals::build_int_literal($input).map(move |expr| {
            expr_probe.observe();
            expr
        });
        let parser = $builder(pattern, ident, params, ty, expr);
        let after_build = events.borrow().clone();
        let result = outcome(parser, $input, $tokens);
        let all = events.borrow().clone();
        (after_build, all, result)
    }};
}
#[test]
fn function_binding_builder_preserves_borrowed_parser_clone_order() {
    for input in [
        "let value = 42",
        "let value() -> Int = 42",
        "let value() -> = 42",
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
        let old = clone_case!(before_build_let_decl_parser, input, &tokens);
        let current = clone_case!(build_let_decl_parser, input, &tokens);
        assert_eq!(old.0, vec!["type", "expr"]);
        assert_eq!(current, old, "{input}");
    }
}

fn before_build_var_decl_parser<P, Q, R>(
    pattern_var: Q,
    type_parser: R,
    expr: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordVar)
        .ignore_then(pattern_var)
        .then(just(TokenKind::Colon).ignore_then(type_parser).or_not())
        .then_ignore(just(TokenKind::Assign))
        .then(expr)
        .map_with_span(|((pattern, ty), value), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            kind: DeclKind::Var {
                pattern,
                value,
                type_annotation: ty,
            },
            span: range_to_span(span),
        })
}

macro_rules! parse_var_case {
    ($builder:ident,$input:expr,$tokens:expr) => {{
        let ident = super::super::identifiers::build_ident($input);
        let pattern = ident.map(|name| Pattern {
            span: name.span,
            kind: PatternKind::Var(name),
        });
        let ty = ident.map(|name| TypeAnnot {
            span: name.span,
            kind: super::super::TypeKind::Ident { name },
            annotation_kind: None,
        });
        let expr = super::super::scalar_literals::build_int_literal($input);
        outcome($builder(pattern, ty, expr), $input, $tokens)
    }};
}
#[test]
fn var_binding_preserves_type_annotation_and_incomplete_input_spans() {
    for input in [
        "var あ = 42",
        "var あ: Int = 42",
        "var あ: = 42",
        "var あ = 9223372036854775808",
        "var あ() = 42",
        "let あ = 42",
        "var あ",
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
                parse_var_case!(build_var_decl_parser, input, &tokens[..n]),
                parse_var_case!(before_build_var_decl_parser, input, &tokens[..n]),
                "{input} prefix {n}"
            );
            for tag in [TokenKind::Colon, TokenKind::Assign, TokenKind::Unknown] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_eq!(
                    parse_var_case!(build_var_decl_parser, input, &altered),
                    parse_var_case!(before_build_var_decl_parser, input, &altered),
                    "{input} altered {n}"
                );
            }
        }
    }
}
