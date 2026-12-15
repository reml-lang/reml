use super::super::identifiers;
use super::*;
use chumsky::stream::Stream;
use serde::Serialize;

fn before_merge_qualified_ident(first: Ident, rest: Vec<Ident>) -> Ident {
    rest.into_iter().fold(first, |mut acc, segment| {
        acc.name.push_str("::");
        acc.name.push_str(&segment.name);
        acc.span = span_union(acc.span, segment.span);
        acc
    })
}

fn before_merge_dotted_ident(first: Ident, rest: Vec<Ident>) -> Ident {
    rest.into_iter().fold(first, |mut acc, segment| {
        acc.name.push('.');
        acc.name.push_str(&segment.name);
        acc.span = span_union(acc.span, segment.span);
        acc
    })
}

fn before_build_qualified_ident<'src, P, Q, R>(
    ident: P,
    separator: Q,
    qualified_tail_ident: R,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(separator.ignore_then(qualified_tail_ident).repeated())
        .map(|(first, rest)| before_merge_qualified_ident(first, rest))
}

fn before_build_effect_ident<'src, P, Q>(
    effect_segment: P,
    separator: Q,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
{
    effect_segment
        .then(separator.ignore_then(effect_segment).repeated())
        .map(|(first, rest)| before_merge_qualified_ident(first, rest))
}

fn before_build_qualified_name<'src, P, Q, R>(
    ident: P,
    separator: Q,
    qualified_tail_ident: R,
) -> impl ChumskyParser<TokenKind, QualifiedName, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(separator.ignore_then(qualified_tail_ident).repeated())
        .map_with_span(|(first, rest), span: Range<usize>| {
            let mut segments = Vec::with_capacity(1 + rest.len());
            segments.push(first);
            segments.extend(rest);
            QualifiedName {
                segments,
                span: range_to_span(span),
            }
        })
}

fn before_build_dotted_ident<'src, P, Q>(
    ident: P,
    qualified_tail_ident: Q,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(
            just(TokenKind::Dot)
                .ignore_then(qualified_tail_ident)
                .repeated(),
        )
        .map(|(first, rest)| before_merge_dotted_ident(first, rest))
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);
fn outcome<P, T>(parser: P, source: &str, tokens: &[(TokenKind, Range<usize>)]) -> Outcome
where
    P: ChumskyParser<TokenKind, T, Error = Simple<TokenKind>>,
    T: Serialize,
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
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}
#[test]
fn qualified_name_separators_and_tail_segments_preserve_names_and_error_spans() {
    let input = "あ.B::c";
    let tags = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::KeywordSelf,
        TokenKind::KeywordNew,
        TokenKind::KeywordMatch,
        TokenKind::KeywordJoin,
        TokenKind::KeywordAwait,
        TokenKind::Unknown,
    ];
    for head in tags {
        for tail in tags {
            for separator in [TokenKind::Dot, TokenKind::ColonColon, TokenKind::Comma] {
                for tokens in [
                    vec![],
                    vec![(head, 0..3)],
                    vec![(head, 0..3), (separator, 3..4)],
                    vec![(head, 0..3), (separator, 3..4), (tail, 4..5)],
                    vec![
                        (head, 0..3),
                        (separator, 3..4),
                        (tail, 4..5),
                        (TokenKind::ColonColon, 5..7),
                        (head, 7..8),
                    ],
                ] {
                    let ident = identifiers::build_ident(input);
                    let separator_parser = choice((
                        just(TokenKind::Dot).to(()),
                        just(TokenKind::ColonColon).to(()),
                    ));
                    let tail_parser = choice((
                        ident,
                        just(TokenKind::KeywordMatch).map_with_span(|_, span: Range<usize>| {
                            super::super::Ident {
                                name: "match".to_string(),
                                span: range_to_span(span),
                            }
                        }),
                        just(TokenKind::KeywordJoin).map_with_span(|_, span: Range<usize>| {
                            super::super::Ident {
                                name: "join".to_string(),
                                span: range_to_span(span),
                            }
                        }),
                    ));
                    assert_eq!(
                        outcome(
                            build_qualified_ident(ident, separator_parser, tail_parser),
                            input,
                            &tokens
                        ),
                        outcome(
                            before_build_qualified_ident(ident, separator_parser, tail_parser),
                            input,
                            &tokens
                        )
                    );
                    assert_eq!(
                        outcome(
                            build_qualified_name(ident, separator_parser, tail_parser),
                            input,
                            &tokens
                        ),
                        outcome(
                            before_build_qualified_name(ident, separator_parser, tail_parser),
                            input,
                            &tokens
                        )
                    );
                    assert_eq!(
                        outcome(build_dotted_ident(ident, tail_parser), input, &tokens),
                        outcome(
                            before_build_dotted_ident(ident, tail_parser),
                            input,
                            &tokens
                        )
                    );
                    assert_eq!(
                        outcome(
                            build_effect_ident(tail_parser, separator_parser),
                            input,
                            &tokens
                        ),
                        outcome(
                            before_build_effect_ident(tail_parser, separator_parser),
                            input,
                            &tokens
                        )
                    );
                }
            }
        }
    }
}
#[test]
fn qualified_name_fold_matches_legacy_segment_order_and_spans() {
    for first in ["", "あ", "A"] {
        for lengths in [0, 1, 2, 16] {
            let head = Ident {
                name: first.into(),
                span: super::super::Span::new(4, 9),
            };
            let tail = (0..lengths)
                .map(|i| Ident {
                    name: format!("尾{i}"),
                    span: super::super::Span::new(i, 20 - i),
                })
                .collect::<Vec<_>>();
            assert_eq!(
                serde_json::to_value(merge_qualified_ident(head.clone(), tail.clone())).unwrap(),
                serde_json::to_value(before_merge_qualified_ident(head.clone(), tail.clone()))
                    .unwrap()
            );
            assert_eq!(
                serde_json::to_value(merge_dotted_ident(head.clone(), tail.clone())).unwrap(),
                serde_json::to_value(before_merge_dotted_ident(head, tail)).unwrap()
            );
        }
    }
}
