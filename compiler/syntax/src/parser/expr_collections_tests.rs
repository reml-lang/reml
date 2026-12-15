use super::*;
use chumsky::stream::Stream;

fn before_build_tuple_literal<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        expr.clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .at_least(2)
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|elements, span: Range<usize>| {
        Expr::literal(
            Literal {
                value: LiteralKind::Tuple { elements },
            },
            range_to_span(span),
        )
    })
}

fn before_build_array_literal<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBracket,
        expr.clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBracket,
    )
    .map_with_span(|elements, span: Range<usize>| {
        Expr::literal(
            Literal {
                value: LiteralKind::Array { elements },
            },
            range_to_span(span),
        )
    })
}

fn before_build_set_literal<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(
            expr.clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .at_least(1),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|elements, span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Set { elements },
                },
                range_to_span(span),
            )
        })
}

fn before_build_record_fields<'src, P, T, E, I>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
    expr: &E,
    ident: I,
) -> impl ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let record_lambda_param = pattern_for_lambda_param
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone())
                .or_not(),
        )
        .then(just(TokenKind::Assign).ignore_then(expr.clone()).or_not())
        .map(|((pattern, ty), default)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default,
        });

    let record_lambda_params = just(TokenKind::LParen)
        .ignore_then(
            record_lambda_param
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RParen));

    let record_field_lambda = record_lambda_params
        .clone()
        .then_ignore(just(TokenKind::Arrow))
        .then(expr.clone())
        .map_with_span(|(params, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Lambda {
                params,
                ret_type: None,
                body: Box::new(body),
            },
        });

    let record_field_value = choice((record_field_lambda, expr.clone()));

    let record_literal_field = ident
        .then(
            just(TokenKind::Colon)
                .ignore_then(record_field_value.cut())
                .or_not(),
        )
        .map(|(key, value)| {
            let value = value.unwrap_or_else(|| Expr::identifier(key.clone()));
            RecordField { key, value }
        });

    just(TokenKind::LBrace)
        .ignore_then(
            record_literal_field
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RBrace))
}

fn before_build_record_literal<'src, F>(
    record_literal_fields: &F,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src,
{
    record_literal_fields
        .clone()
        .map_with_span(|fields, span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Record {
                        type_name: None,
                        fields,
                    },
                },
                range_to_span(span),
            )
        })
}

fn before_build_typed_record_literal<'src, I, F>(
    upper_ident: I,
    record_literal_fields: &F,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    F: ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src,
{
    upper_ident
        .then(record_literal_fields.clone())
        .map_with_span(|(type_name, fields), span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Record {
                        type_name: Some(type_name),
                        fields,
                    },
                },
                range_to_span(span),
            )
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let upper = super::super::identifiers::build_upper_ident(source);
    let pattern = super::super::pattern_grammar::build_lambda_parameter_pattern(ident);
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    recursive(move |expr| {
        let tuple = before_build_tuple_literal(&expr);
        let array = before_build_array_literal(&expr);
        let fields = before_build_record_fields(&pattern, &ty, &expr, ident);
        let record = before_build_record_literal(&fields);
        let typed = before_build_typed_record_literal(upper, &fields);
        let set = before_build_set_literal(&expr);
        let paren = delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen);
        choice((
            tuple,
            super::super::scalar_literals::build_unit_literal(),
            paren,
            array,
            typed,
            record,
            set,
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let upper = super::super::identifiers::build_upper_ident(source);
    let pattern = super::super::pattern_grammar::build_lambda_parameter_pattern(ident);
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    recursive(move |expr| {
        let tuple = build_tuple_literal(&expr);
        let array = build_array_literal(&expr, &pattern);
        let fields = build_record_fields(&pattern, &ty, &expr, ident);
        let record = build_record_literal(&fields);
        let typed = build_typed_record_literal(upper, &fields, &[]);
        let set = build_set_literal(&expr);
        let paren = delimited_with_cut(TokenKind::LParen, expr.clone(), TokenKind::RParen);
        choice((
            tuple,
            super::super::scalar_literals::build_unit_literal(),
            paren,
            array,
            typed,
            record,
            set,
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
            // 旧文法にない生成節と Buffer の開始候補だけを別の試験で比較する。
            let mut expected: Vec<_> = error
                .expected()
                .filter(|token| !matches!(token, Some(TokenKind::KeywordWhen | TokenKind::KeywordFor | TokenKind::Star)))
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
fn list_item_start_suggests_generators_and_buffer() {
    let input = "[";
    let stream = Stream::from_iter(1..1, token_stream(input).into_iter());
    let (_, errors) = fixture_current(input).parse_recovery(stream);
    for token in [TokenKind::KeywordWhen, TokenKind::KeywordFor, TokenKind::Star] {
        assert!(errors.iter().any(|error| error.expected().any(|item| *item == Some(token))));
    }
}

#[test]
fn collection_literals_preserve_grammar_choice_order_and_trailing_commas() {
    for input in [
        "()",
        "(1,2,)",
        "(1)",
        "(1,)",
        "[]",
        "[1,(2,3),]",
        "[1,",
        "{x}",
        "{x:1,}",
        "{x,y:2}",
        "点{x:1,y}",
        "{}",
        "{1,2,}",
        "{f:(x:Int=1,y)->x}",
        "{f:()->1}",
        "{f:((x,y))->x}",
        "{f:(x:Int=)->1}",
        "{x:}",
        "{x,,}",
        "点{f:(x)->[x]}",
        "{あ:9223372036854775808}",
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
                TokenKind::Colon,
                TokenKind::Comma,
                TokenKind::Arrow,
                TokenKind::Assign,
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
fn record_field_shorthand_preserves_key_spans_and_explicit_values() {
    let key = Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(2, 5),
    };
    let explicit = Expr::identifier(Ident {
        name: "値".to_string(),
        span: super::super::Span::new(8, 11),
    });
    for value in [None, Some(explicit)] {
        let expected = {
            let key = key.clone();
            let value = value.clone();
            let value = value.unwrap_or_else(|| Expr::identifier(key.clone()));
            RecordField { key, value }
        };
        let current = make_record_field(key.clone(), value);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
#[test]
fn recursive_collections_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "[".repeat(depth) + "1" + &"]".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "Shape{x:[1,2,3],f:(a:Int=1,b)->(a,b)}";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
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
            eprintln!(
                "expr collections fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
