use super::*;
use chumsky::stream::Stream;

type ScalarOutcome = (
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);

fn outcome<P>(parser: P, source: &str, tokens: &[(TokenKind, Range<usize>)]) -> ScalarOutcome
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>>,
{
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        source.len()..source.len(),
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
    (serde_json::to_value(ast).unwrap(), errors)
}

#[test]
fn integer_expression_preserves_values_through_u64_max() {
    for input in ["18446744073709551615", "0xffff_ffff_ffff_ffff"] {
        let (ast, errors) = outcome(
            build_int_literal(input),
            input,
            &[(TokenKind::IntLiteral, 0..input.len())],
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            ast["kind"]["value"]["value"].as_u64(),
            Some(u64::MAX),
            "{ast}"
        );
    }
    let input = "18446744073709551616";
    let (_, errors) = outcome(
        build_int_literal(input),
        input,
        &[(TokenKind::IntLiteral, 0..input.len())],
    );
    assert!(!errors.is_empty());
}
