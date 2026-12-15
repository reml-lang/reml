use super::*;
use chumsky::stream::Stream;
use serde::Serialize;

fn before_build_module_path_segment<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
        just(TokenKind::KeywordThen),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

fn before_build_module_path_root<'src, P>(
    module_path_segment: P,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::ColonColon)
        .then(
            module_path_segment
                .separated_by(just(TokenKind::Dot))
                .at_least(1),
        )
        .map(|(_, segments)| segments)
        .map_with_span(|segments, span: Range<usize>| {
            (ModulePath::Root { segments }, range_to_span(span))
        })
}

fn before_build_module_path_super<'src>(
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::KeywordSuper)
        .then(
            just(TokenKind::Dot)
                .ignore_then(just(TokenKind::KeywordSuper))
                .repeated(),
        )
        .map_with_span(|(_, supers), span: Range<usize>| {
            (
                RelativeHead::Super(1 + supers.len() as u32),
                range_to_span(span),
            )
        })
}

fn before_build_module_path_self<'src>(
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::KeywordSelf)
        .map_with_span(|_, span: Range<usize>| (RelativeHead::Self_, range_to_span(span)))
}

fn before_build_module_path_head_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

fn before_build_module_path_head<'src, P, Q, R>(
    module_path_self: P,
    module_path_super: Q,
    module_path_head_ident: R,
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        module_path_self,
        module_path_super,
        module_path_head_ident.map(|ident| (RelativeHead::PlainIdent(ident.clone()), ident.span)),
    ))
}

fn before_build_module_path_relative<'src, P, Q>(
    module_path_head: P,
    module_path_segment: Q,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    module_path_head
        .then(
            just(TokenKind::Dot)
                .ignore_then(module_path_segment)
                .repeated(),
        )
        .map_with_span(|((head, _), segments), span: Range<usize>| {
            (ModulePath::Relative { head, segments }, range_to_span(span))
        })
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
fn current<'src>(
    input: &'src str,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src {
    let segment = build_module_path_segment(input);
    let root = build_module_path_root(segment);
    let head = build_module_path_head(
        build_module_path_self(),
        build_module_path_super(),
        build_module_path_head_ident(input),
    );
    choice((root, build_module_path_relative(head, segment)))
}
fn before<'src>(
    input: &'src str,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src {
    let segment = before_build_module_path_segment(input);
    let root = before_build_module_path_root(segment);
    let head = before_build_module_path_head(
        before_build_module_path_self(),
        before_build_module_path_super(),
        before_build_module_path_head_ident(input),
    );
    choice((root, before_build_module_path_relative(head, segment)))
}
#[test]
fn module_path_anchors_segments_and_separators_preserve_unicode_and_error_spans() {
    let input = "あ.終.尾";
    let tags = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::KeywordThen,
        TokenKind::KeywordSelf,
        TokenKind::KeywordSuper,
        TokenKind::KeywordNew,
        TokenKind::KeywordRequire,
        TokenKind::ColonColon,
        TokenKind::Unknown,
    ];
    for head in tags {
        for tail in tags {
            for sep in [TokenKind::Dot, TokenKind::ColonColon, TokenKind::Comma] {
                for tokens in [
                    vec![],
                    vec![(head, 0..3)],
                    vec![(head, 0..3), (sep, 3..4)],
                    vec![(head, 0..3), (sep, 3..4), (tail, 4..7)],
                    vec![
                        (head, 0..3),
                        (sep, 3..4),
                        (tail, 4..7),
                        (TokenKind::Dot, 7..8),
                        (head, 8..11),
                    ],
                ] {
                    assert_eq!(
                        outcome(current(input), input, &tokens),
                        outcome(before(input), input, &tokens),
                        "{head:?} {tail:?} {sep:?}"
                    );
                    assert_eq!(
                        outcome(build_module_path_segment(input), input, &tokens),
                        outcome(before_build_module_path_segment(input), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_module_path_head_ident(input), input, &tokens),
                        outcome(before_build_module_path_head_ident(input), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_module_path_super(), input, &tokens),
                        outcome(before_build_module_path_super(), input, &tokens)
                    );
                    assert_eq!(
                        outcome(build_module_path_self(), input, &tokens),
                        outcome(before_build_module_path_self(), input, &tokens)
                    );
                }
            }
        }
    }
}
#[test]
fn module_paths_preserve_super_depth_and_reject_root_without_segment() {
    for depth in [1, 2, 16, 128] {
        let input = "x.".repeat(depth) + "あ";
        let mut tokens = vec![(TokenKind::KeywordSuper, 0..1)];
        for n in 1..depth {
            tokens.push((TokenKind::Dot, 2 * n - 1..2 * n));
            tokens.push((TokenKind::KeywordSuper, 2 * n..2 * n + 1));
        }
        tokens.push((TokenKind::Dot, 2 * depth - 1..2 * depth));
        tokens.push((TokenKind::Identifier, 2 * depth..2 * depth + 3));
        assert_eq!(
            outcome(current(&input), &input, &tokens),
            outcome(before(&input), &input, &tokens)
        );
        for suffix in [
            vec![],
            vec![(TokenKind::Identifier, 2 * depth..2 * depth + 3)],
            vec![(TokenKind::KeywordThen, 2 * depth..2 * depth + 3)],
            vec![(TokenKind::KeywordSelf, 2 * depth..2 * depth + 3)],
        ] {
            let mut root = vec![(TokenKind::ColonColon, 0..2)];
            root.extend(suffix);
            assert_eq!(
                outcome(current(&input), &input, &root),
                outcome(before(&input), &input, &root)
            );
        }
    }
}
