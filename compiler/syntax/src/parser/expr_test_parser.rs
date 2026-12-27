//! Parses test_parser and case forms and builds owned case records using their dedicated string syntax.

use super::{
    delimited_with_cut, parse_string_literal_value, range_to_span, CutParserExt, Expr, Ident,
    Literal, LiteralKind, RecordField, Span, TokenKind,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_test_parser_keyword<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(|ident, span| {
        if ident.name == "test_parser" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

fn build_case_keyword<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(|ident, span| {
        if ident.name == "case" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

fn build_case_string<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let unescaped = parse_string_literal_value(source, span.clone());
        Expr::string(unescaped, range_to_span(span))
    })
}

fn build_case_name_and_source<'src, S>(
    case_string: S,
) -> impl ChumskyParser<TokenKind, (Option<Expr>, Expr), Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src,
{
    case_string
        .then(
            just(TokenKind::Colon)
                .ignore_then(case_string.cut())
                .or_not(),
        )
        .map(|(first_expr, maybe_second)| match maybe_second {
            Some(second_expr) => (Some(first_expr), second_expr),
            None => (None, first_expr),
        })
}

fn build_case_entry<'src, K, C, E>(
    case_keyword: K,
    case_name_and_source: C,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    K: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    C: ChumskyParser<TokenKind, (Option<Expr>, Expr), Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    case_keyword
        .ignore_then(case_name_and_source)
        .then_ignore(just(TokenKind::DoubleArrow).cut())
        .then(expr.clone())
        .map_with_span(
            |((name_expr, source_expr), expect_expr), span: Range<usize>| {
                make_case_record(name_expr, source_expr, expect_expr, span)
            },
        )
}

fn build_case_block<'src, C>(
    case_entry: C,
) -> impl ChumskyParser<TokenKind, (Vec<Expr>, Span), Error = Simple<TokenKind>> + Clone + 'src
where
    C: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(
            case_entry
                .then_ignore(just(TokenKind::Semicolon).or_not())
                .repeated(),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|cases, span: Range<usize>| (cases, range_to_span(span)))
}

fn make_optional_case_name(name_expr: Option<Expr>, span: Span) -> Expr {
    match name_expr {
        Some(expr) => {
            let some_ident = Ident {
                name: "Some".to_string(),
                span,
            };
            Expr::call(Expr::identifier(some_ident), vec![expr], span)
        }
        None => {
            let none_ident = Ident {
                name: "None".to_string(),
                span,
            };
            Expr::identifier(none_ident)
        }
    }
}

fn make_case_record(
    name_expr: Option<Expr>,
    source_expr: Expr,
    expect_expr: Expr,
    span: Range<usize>,
) -> Expr {
    let span = range_to_span(span);
    let key_name = Ident {
        name: "name".to_string(),
        span,
    };
    let key_source = Ident {
        name: "source".to_string(),
        span,
    };
    let key_expect = Ident {
        name: "expect".to_string(),
        span,
    };
    let name_value = make_optional_case_name(name_expr, span);
    let fields = vec![
        RecordField {
            quoted: false,
            key: key_name,
            value: name_value,
        },
        RecordField {
            quoted: false,
            key: key_source,
            value: source_expr,
        },
        RecordField {
            quoted: false,
            key: key_expect,
            value: expect_expr,
        },
    ];
    Expr::literal(
        Literal {
            value: LiteralKind::Record {
                type_name: None,
                fields,
            },
        },
        span,
    )
}

pub(super) fn build_test_parser<'src, I, E>(
    source: &'src str,
    lower_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let test_parser_ident = build_test_parser_keyword(lower_ident);

    let case_keyword = build_case_keyword(lower_ident);

    let case_string = build_case_string(source);

    let case_name_and_source = build_case_name_and_source(case_string);

    let case_entry = build_case_entry(case_keyword, case_name_and_source, expr);

    let case_block = build_case_block(case_entry);

    test_parser_ident
        .then(
            delimited_with_cut(TokenKind::LParen, expr.clone().cut(), TokenKind::RParen)
                .map_with_span(|parser_expr, span: Range<usize>| {
                    (parser_expr, range_to_span(span))
                }),
        )
        .then(case_block.clone())
        .map_with_span(
            |((callee_ident, (parser_expr, _parser_span)), (cases, cases_span)),
             span: Range<usize>| {
                let callee = Expr::identifier(callee_ident);
                let cases_expr = cases_to_list_expr(cases, cases_span);
                Expr::call(callee, vec![parser_expr, cases_expr], range_to_span(span))
            },
        )
}

/// Converts the cases to a list representation.
fn cases_to_list_expr(cases: Vec<Expr>, span: Span) -> Expr {
    let mut list_expr = Expr::identifier(Ident {
        name: "Nil".to_string(),
        span,
    });
    for case_expr in cases.into_iter().rev() {
        let cons_ident = Ident {
            name: "Cons".to_string(),
            span,
        };
        list_expr = Expr::call(
            Expr::identifier(cons_ident),
            vec![case_expr, list_expr],
            span,
        );
    }
    list_expr
}
