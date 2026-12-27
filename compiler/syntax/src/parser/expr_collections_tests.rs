use super::*;
use chumsky::stream::Stream;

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
        let paren_or_tuple = super::super::expr_primitives::build_parenthesized_or_tuple(
            &expr,
            super::super::SyntaxRecoveryMode::default(),
        );
        let length = super::super::type_grammar::build_length(source, ident, ident, &ty);
        let array = build_array_literal(&expr, &pattern, &length);
        let fields = build_record_fields("", &expr, ident);
        let record = build_record_literal(&fields);
        let typed = build_typed_record_literal(upper, &fields, &[]);
        let set = build_set_literal(&expr);
        choice((
            super::super::scalar_literals::build_unit_literal(),
            paren_or_tuple,
            array,
            typed,
            record,
            set,
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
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

#[test]
fn list_item_start_suggests_generators_and_buffer() {
    let input = "[";
    let stream = Stream::from_iter(1..1, token_stream(input).into_iter());
    let (_, errors) = fixture_current(input).parse_recovery(stream);
    for token in [
        TokenKind::KeywordWhen,
        TokenKind::KeywordFor,
        TokenKind::Star,
    ] {
        assert!(errors
            .iter()
            .any(|error| error.expected().any(|item| item == Some(token))));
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
            RecordField { key, quoted: false, value }
        };
        let current = make_record_field(key.clone(), value);
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}

/// 読み直しがあると入れ子1段ごとに時間が倍になり、この深さでは終わらない。
#[test]
fn nested_parentheses_parse_each_expression_once() {
    let depth = 40;
    let input = format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
    let stream = Stream::from_iter(
        input.len()..input.len() + 1,
        token_stream(&input).into_iter(),
    );
    let (expr, errors) = fixture_current(&input).parse_recovery(stream);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(matches!(
        expr.expect("括弧の中の式").kind,
        ExprKind::Literal(Literal {
            value: LiteralKind::Int { .. }
        })
    ));
}
