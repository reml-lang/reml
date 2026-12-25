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
            .any(|error| error.expected().any(|item| *item == Some(token))));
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
