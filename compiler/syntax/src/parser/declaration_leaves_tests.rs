use super::*;
use chumsky::stream::Stream;
use serde::Serialize;

fn before_build_visibility(
) -> impl ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::KeywordPub)
        .to(Visibility::Public)
        .or_not()
        .map(|vis| vis.unwrap_or(Visibility::Private))
}

fn before_build_receiver_pattern(
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Copy {
    just(TokenKind::Ampersand)
        .then(just(TokenKind::KeywordMut).or_not())
        .then(just(TokenKind::KeywordSelf))
        .map_with_span(|_, span: Range<usize>| Pattern {
            span: range_to_span(span.clone()),
            kind: PatternKind::Var(Ident {
                name: "self".to_string(),
                span: range_to_span(span),
            }),
        })
}

fn before_build_effect_annotation<'src, P>(
    ident: P,
) -> impl ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::Not)
        .ignore_then(delimited_with_cut(
            TokenKind::LBrace,
            ident
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|tags| tags.unwrap_or_default()),
            TokenKind::RBrace,
        ))
        .map_with_span(|tags, span: Range<usize>| EffectAnnotation {
            tags,
            span: range_to_span(span),
        })
}

fn before_build_async_flag() -> impl ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Copy
{
    just(TokenKind::KeywordAsync)
        .to(true)
        .or_not()
        .map(|flag| flag.unwrap_or(false))
}

fn before_build_unsafe_flag(
) -> impl ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Copy {
    just(TokenKind::KeywordUnsafe)
        .to(true)
        .or_not()
        .map(|flag| flag.unwrap_or(false))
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
#[test]
fn visibility_receivers_and_flags_preserve_defaults_and_spans() {
    let input = "あ終尾";
    let tags = [
        TokenKind::KeywordPub,
        TokenKind::Ampersand,
        TokenKind::KeywordMut,
        TokenKind::KeywordSelf,
        TokenKind::KeywordAsync,
        TokenKind::KeywordUnsafe,
        TokenKind::Identifier,
        TokenKind::Unknown,
    ];
    for a in tags {
        for b in tags {
            for c in tags {
                for tokens in [
                    vec![],
                    vec![(a, 0..3)],
                    vec![(a, 0..3), (b, 3..6)],
                    vec![(a, 0..3), (b, 3..6), (c, 6..9)],
                ] {
                    assert_eq!(
                        outcome(build_visibility(), input, &tokens),
                        outcome(before_build_visibility(), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_receiver_pattern(), input, &tokens),
                        outcome(before_build_receiver_pattern(), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_async_flag(), input, &tokens),
                        outcome(before_build_async_flag(), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_unsafe_flag(), input, &tokens),
                        outcome(before_build_unsafe_flag(), input, &tokens)
                    );
                }
            }
        }
    }
}
#[test]
fn effect_annotation_preserves_empty_set_trailing_comma_and_error_order() {
    let input = "!{あ,終,尾}";
    let base = [
        (TokenKind::Not, 0..1),
        (TokenKind::LBrace, 1..2),
        (TokenKind::Identifier, 2..5),
        (TokenKind::Comma, 5..6),
        (TokenKind::Identifier, 6..9),
        (TokenKind::Comma, 9..10),
        (TokenKind::Identifier, 10..13),
        (TokenKind::RBrace, 13..14),
    ];
    let ident = super::super::identifiers::build_ident(input);
    let legacy_outcome = |tokens: &[(TokenKind, Range<usize>)]| {
        let mut current = outcome(build_effect_annotation(ident), input, tokens);
        // 効果タグへの unsafe とドットの追加で増える候補を除き、旧入力の診断を照合する。
        for (_, _, expected, _) in &mut current.2 {
            expected.retain(|token| token != "Some(KeywordUnsafe)" && token != "Some(Dot)");
        }
        current
    };
    for cut in 0..=base.len() {
        assert_eq!(
            legacy_outcome(&base[..cut]),
            outcome(before_build_effect_annotation(ident), input, &base[..cut])
        );
        for tag in [
            TokenKind::UpperIdentifier,
            TokenKind::KeywordThen,
            TokenKind::Unknown,
            TokenKind::Comma,
            TokenKind::RBrace,
        ] {
            let mut tokens = base[..cut].to_vec();
            tokens.push((tag, 13..14));
            assert_eq!(
                legacy_outcome(&tokens),
                outcome(before_build_effect_annotation(ident), input, &tokens)
            );
        }
    }
    for tokens in [
        vec![
            (TokenKind::Not, 0..1),
            (TokenKind::LBrace, 1..2),
            (TokenKind::RBrace, 13..14),
        ],
        vec![
            (TokenKind::Not, 0..1),
            (TokenKind::LBrace, 1..2),
            (TokenKind::Identifier, 2..5),
            (TokenKind::Comma, 5..6),
            (TokenKind::RBrace, 13..14),
        ],
    ] {
        assert_eq!(
            legacy_outcome(&tokens),
            outcome(before_build_effect_annotation(ident), input, &tokens)
        );
    }
}
