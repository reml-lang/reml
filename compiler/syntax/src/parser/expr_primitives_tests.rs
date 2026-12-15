use super::*;
use crate::parser::{ast::legacy_statement_shape, delimited_with_cut};
use chumsky::stream::Stream;

fn before_build_identifier_expression<'src, I>(
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident_for_expr.map(Expr::identifier)
}
fn before_build_parenthesized_expression<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen)
}
fn before_build_string_value<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::StringLiteral)
        .map_with_span(move |_, span: Range<usize>| parse_string_literal_value(source, span))
}
fn before_build_statement_with_separators<'src, S>(
    stmt: &S,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src,
{
    stmt.clone()
        .then_ignore(just(TokenKind::Semicolon).repeated())
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            before_build_identifier_expression(ident),
            before_build_parenthesized_expression(&expr),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            build_identifier_expression(ident),
            build_parenthesized_expression(&expr, SyntaxRecoveryMode::Collect),
        ))
    })
}
fn stmt_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src {
    let stmt = fixture_before(source).map(|expr| {
        let span = expr.span;
        Stmt {
            terminated_with_semicolon: false,
            span,
            kind: super::super::StmtKind::Expr {
                expr: Box::new(expr),
            },
        }
    });
    before_build_statement_with_separators(&stmt)
}
fn stmt_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src {
    let stmt = fixture_current(source).map(|expr| {
        let span = expr.span;
        Stmt {
            terminated_with_semicolon: false,
            span,
            kind: super::super::StmtKind::Expr {
                expr: Box::new(expr),
            },
        }
    });
    build_statement_with_separators(&stmt)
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
type Observer = fn(&str, &[(TokenKind, Range<usize>)], bool) -> Outcome;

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
fn observe<O: serde::Serialize, P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>>>(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    parser: P,
) -> Outcome {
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
                error.label(),
            )
        })
        .collect();
    (ast.is_some(), legacy_statement_shape(ast), errors)
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}
fn string_outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, before_build_string_value(input))
    } else {
        observe(input, tokens, build_string_value(input))
    }
}
fn stmt_outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, stmt_before(input))
    } else {
        observe(input, tokens, stmt_current(input))
    }
}

fn assert_matches_legacy_or_recovers(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    f: Observer,
) {
    use super::super::delimiter_recovery::INSERTED_DELIMITER;

    let current = f(input, tokens, false);
    let legacy = f(input, tokens, true);
    if current
        .2
        .iter()
        .any(|error| error.4 == Some(INSERTED_DELIMITER))
    {
        assert!(current.0, "{input} {tokens:?}");
        assert!(!legacy.0, "{input} {tokens:?}");
        assert!(current.2.iter().all(|(span, _, expected, found, label)| {
            *label == Some(INSERTED_DELIMITER)
                && span.is_empty()
                && expected == &["Some(RParen)"]
                && *found == Some(TokenKind::EndOfFile)
        }));
    } else {
        assert_eq!(current, legacy, "{input} {tokens:?}");
    }
}

#[test]
fn expression_primitives_preserve_identifiers_groups_strings_and_error_spans() {
    for (kind, inputs) in [
        (0, vec!["x", "あ", "(x)", "((1))", "()", "(", "(x", "(1,)"]),
        (
            1,
            vec![
                "\"abc\"",
                "\"あ\\n\"",
                "\"\"",
                "\"\\u{3042}\"",
                "\"\\q\"",
                "x",
            ],
        ),
        (2, vec!["x", "x;", "x;;;", "(あ);", "(1;;)", ";", "x;1"]),
    ] {
        let f: Observer = match kind {
            0 => outcome,
            1 => string_outcome,
            _ => stmt_outcome,
        };
        for input in inputs {
            let tokens = token_stream(input);
            assert_matches_legacy_or_recovers(input, &tokens, f);
            for n in 0..=tokens.len() {
                assert_matches_legacy_or_recovers(input, &tokens[..n], f);
                for tag in [
                    TokenKind::Identifier,
                    TokenKind::StringLiteral,
                    TokenKind::RParen,
                    TokenKind::Semicolon,
                    TokenKind::Unknown,
                ] {
                    let mut altered = tokens[..n].to_vec();
                    altered.push((tag, input.len()..input.len()));
                    assert_matches_legacy_or_recovers(input, &altered, f);
                }
            }
        }
    }
}
#[test]
fn expression_primitives_consume_input_and_preserve_values_and_spans() {
    for (input, expected_span) in [
        ("x", (0, 1)),
        ("あ", (0, 3)),
        ("(x)", (1, 2)),
        ("((1))", (2, 3)),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty());
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(expected_span.0, expected_span.1)
        );
    }
    let input = "\"あ\\n\"";
    let tokens = token_stream(input);
    let parser = build_string_value(input);
    let _second = parser;
    let (value, errors) = parser
        .then_ignore(just(TokenKind::EndOfFile))
        .then_ignore(end())
        .parse_recovery(Stream::from_iter(
            input.len()..input.len(),
            tokens.into_iter(),
        ));
    assert!(errors.is_empty());
    assert_eq!(value.unwrap(), "あ\n");
    let input = "x;;;";
    let tokens = token_stream(input);
    let (stmt, errors) = stmt_current(input)
        .then_ignore(just(TokenKind::EndOfFile))
        .then_ignore(end())
        .parse_recovery(Stream::from_iter(
            input.len()..input.len(),
            tokens.into_iter(),
        ));
    assert!(errors.is_empty());
    assert_eq!(stmt.unwrap().span, super::super::Span::new(0, 1));
    let ident = build_identifier_expression(super::super::identifiers::build_ident("x"));
    let _second = ident;
    let _third = ident;
}
#[test]
fn recursive_expression_primitives_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "(".repeat(depth) + "あ" + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "(((x)))";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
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
            eprintln!("primitives fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
