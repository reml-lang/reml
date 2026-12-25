use super::*;
use chumsky::stream::Stream;

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);
fn outcome<P>(parser: P, input: &str, tokens: &[(TokenKind, Range<usize>)]) -> Outcome
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>>,
{
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        input.len()..input.len(),
        tokens.iter().cloned(),
    ));
    let errors = errors
        .into_iter()
        .map(|error| {
            // 旧構文との比較では、先頭のドットと名前の後のレコード開始記号を除く。
            let after_name = error
                .expected()
                .any(|token| *token == Some(TokenKind::ColonColon));
            let mut expected: Vec<_> = error
                .expected()
                .filter(|token| {
                    **token != Some(TokenKind::Dot)
                        && (!after_name || **token != Some(TokenKind::LBrace))
                })
                .map(|token| format!("{token:?}"))
                .collect();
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
fn tokens(input: &str) -> Vec<(TokenKind, Range<usize>)> {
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
macro_rules! pattern_case {
    ($builder:ident,$input:expr,$tokens:expr) => {{
        let ident = super::super::identifiers::build_ident($input);
        let tail = super::super::identifiers::build_qualified_tail_ident(ident);
        let qualified = build_constructor_name(ident, tail);
        outcome($builder($input, ident, qualified), $input, $tokens)
    }};
}

#[test]
fn names_bind_without_qualification_and_parentheses_select_constructors() {
    let parse_name = |input: &str| {
        let mut input_tokens = tokens(input);
        assert_eq!(input_tokens.pop().unwrap().0, TokenKind::EndOfFile);
        pattern_case!(build_pattern, input, &input_tokens)
    };
    for input in ["value", "Value", "None", "完了"] {
        let (accepted, ast, errors) = parse_name(input);
        assert!(accepted && errors.is_empty(), "{input}: {errors:?}");
        assert_eq!(ast["kind"]["kind"], "var", "{input}: {ast}");
    }

    for input in [
        "Some(x)",
        "some(x)",
        "完了(x)",
        "Option.None",
        "状態.完了",
        ".Empty",
        ".Node { value, left, .. }",
        "Tree.Node { value, left, .. }",
    ] {
        let (accepted, ast, errors) = parse_name(input);
        assert!(accepted && errors.is_empty(), "{input}: {errors:?}");
        assert_eq!(ast["kind"]["kind"], "constructor", "{input}: {ast}");
    }
}
