use super::*;
use chumsky::stream::Stream;
use serde::Serialize;

fn before_build_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    let identifier = choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
        just(TokenKind::KeywordSelf),
        just(TokenKind::KeywordMut),
        just(TokenKind::KeywordNew),
        just(TokenKind::KeywordTest),
        just(TokenKind::KeywordExpect),
        just(TokenKind::KeywordRequire),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        (slice.to_string(), range_to_span(span))
    });
    identifier.map(|(name, span)| Ident { name, span })
}

fn before_build_lower_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::KeywordMut),
        just(TokenKind::KeywordSelf),
        just(TokenKind::KeywordTest),
        just(TokenKind::KeywordExpect),
        just(TokenKind::KeywordRequire),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

fn before_build_upper_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::UpperIdentifier).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

fn before_build_context_keyword<'src, P>(
    lower_ident: P,
    keyword: &'static str,
    token: TokenKind,
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        just(token).to(()),
        lower_ident.try_map(move |ident, span| {
            if ident.name == keyword {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        }),
    ))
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
fn identifier_parsers_preserve_legacy_values_unicode_spans_and_rejections() {
    let tags = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::CharLiteral,
        TokenKind::StringLiteral,
        TokenKind::KeywordModule,
        TokenKind::KeywordUse,
        TokenKind::KeywordAs,
        TokenKind::KeywordPub,
        TokenKind::KeywordSelf,
        TokenKind::KeywordSuper,
        TokenKind::KeywordLet,
        TokenKind::KeywordVar,
        TokenKind::KeywordConst,
        TokenKind::KeywordMut,
        TokenKind::KeywordMove,
        TokenKind::KeywordFn,
        TokenKind::KeywordTest,
        TokenKind::KeywordExpect,
        TokenKind::KeywordRequire,
        TokenKind::KeywordType,
        TokenKind::KeywordStruct,
        TokenKind::KeywordEnum,
        TokenKind::KeywordAlias,
        TokenKind::KeywordNew,
        TokenKind::KeywordTrait,
        TokenKind::KeywordImpl,
        TokenKind::KeywordExtern,
        TokenKind::KeywordAsync,
        TokenKind::KeywordAwait,
        TokenKind::KeywordYield,
        TokenKind::KeywordSpawn,
        TokenKind::KeywordJoin,
        TokenKind::KeywordEffect,
        TokenKind::KeywordOperation,
        TokenKind::KeywordHandler,
        TokenKind::KeywordPattern,
        TokenKind::KeywordActor,
        TokenKind::KeywordSpec,
        TokenKind::KeywordMacro,
        TokenKind::KeywordIf,
        TokenKind::KeywordThen,
        TokenKind::KeywordElse,
        TokenKind::KeywordMatch,
        TokenKind::KeywordWhen,
        TokenKind::KeywordWith,
        TokenKind::KeywordFor,
        TokenKind::KeywordIn,
        TokenKind::KeywordWhile,
        TokenKind::KeywordLoop,
        TokenKind::KeywordReturn,
        TokenKind::KeywordDefer,
        TokenKind::KeywordUnsafe,
        TokenKind::KeywordPerform,
        TokenKind::KeywordDo,
        TokenKind::KeywordHandle,
        TokenKind::KeywordWhere,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::KeywordBreak,
        TokenKind::KeywordContinue,
        TokenKind::KeywordRec,
        TokenKind::FixityPrefix,
        TokenKind::FixityPostfix,
        TokenKind::FixityInfixLeft,
        TokenKind::FixityInfixRight,
        TokenKind::FixityInfixNonassoc,
        TokenKind::FixityTernary,
        TokenKind::PipeForward,
        TokenKind::PipeBackward,
        TokenKind::Dot,
        TokenKind::Comma,
        TokenKind::Semicolon,
        TokenKind::Colon,
        TokenKind::ColonColon,
        TokenKind::At,
        TokenKind::Bar,
        TokenKind::Ampersand,
        TokenKind::Assign,
        TokenKind::ColonAssign,
        TokenKind::Arrow,
        TokenKind::DoubleArrow,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::LBracket,
        TokenKind::RBracket,
        TokenKind::LBrace,
        TokenKind::RBrace,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Percent,
        TokenKind::Caret,
        TokenKind::EqEq,
        TokenKind::NotEqual,
        TokenKind::Lt,
        TokenKind::Le,
        TokenKind::Gt,
        TokenKind::Ge,
        TokenKind::LogicalAnd,
        TokenKind::LogicalOr,
        TokenKind::Not,
        TokenKind::Question,
        TokenKind::Ellipsis,
        TokenKind::DotDot,
        TokenKind::Underscore,
        TokenKind::Comment,
        TokenKind::Whitespace,
        TokenKind::EndOfFile,
        TokenKind::Unknown,
    ];
    for word in [
        "",
        "abc",
        "Upper",
        "あ",
        "operation",
        "pattern",
        "self",
        "require",
    ] {
        let input = format!("あ{word}尾");
        let range = 3..3 + word.len();
        for tag in tags {
            let tokens = [(tag, range.clone())];
            macro_rules! compare {
                ($name:ident, $before:ident) => {
                    let current = $name(&input);
                    let copied = current;
                    assert_eq!(
                        outcome(current, &input, &tokens),
                        outcome($before(&input), &input, &tokens),
                        "{} {tag:?} {word:?}",
                        stringify!($name)
                    );
                    assert_eq!(
                        outcome(current, &input, &tokens),
                        outcome(copied, &input, &tokens)
                    );
                };
            }
            compare!(build_ident, before_build_ident);
            compare!(build_lower_ident, before_build_lower_ident);
            compare!(build_upper_ident, before_build_upper_ident);
        }
    }
}

#[test]
fn context_keyword_preserves_token_and_borrowed_identifier_errors() {
    for word in [
        "",
        "operation",
        "pattern",
        "other",
        "あ",
        "self",
        "test",
        "require",
    ] {
        let input = format!("あ{word}尾");
        let range = 3..3 + word.len();
        for tag in [
            TokenKind::Identifier,
            TokenKind::UpperIdentifier,
            TokenKind::IntLiteral,
            TokenKind::FloatLiteral,
            TokenKind::CharLiteral,
            TokenKind::StringLiteral,
            TokenKind::KeywordModule,
            TokenKind::KeywordUse,
            TokenKind::KeywordAs,
            TokenKind::KeywordPub,
            TokenKind::KeywordSelf,
            TokenKind::KeywordSuper,
            TokenKind::KeywordLet,
            TokenKind::KeywordVar,
            TokenKind::KeywordConst,
            TokenKind::KeywordMut,
            TokenKind::KeywordMove,
            TokenKind::KeywordFn,
            TokenKind::KeywordTest,
            TokenKind::KeywordExpect,
            TokenKind::KeywordRequire,
            TokenKind::KeywordType,
            TokenKind::KeywordStruct,
            TokenKind::KeywordEnum,
            TokenKind::KeywordAlias,
            TokenKind::KeywordNew,
            TokenKind::KeywordTrait,
            TokenKind::KeywordImpl,
            TokenKind::KeywordExtern,
            TokenKind::KeywordAsync,
            TokenKind::KeywordAwait,
            TokenKind::KeywordYield,
            TokenKind::KeywordSpawn,
            TokenKind::KeywordJoin,
            TokenKind::KeywordEffect,
            TokenKind::KeywordOperation,
            TokenKind::KeywordHandler,
            TokenKind::KeywordPattern,
            TokenKind::KeywordActor,
            TokenKind::KeywordSpec,
            TokenKind::KeywordMacro,
            TokenKind::KeywordIf,
            TokenKind::KeywordThen,
            TokenKind::KeywordElse,
            TokenKind::KeywordMatch,
            TokenKind::KeywordWhen,
            TokenKind::KeywordWith,
            TokenKind::KeywordFor,
            TokenKind::KeywordIn,
            TokenKind::KeywordWhile,
            TokenKind::KeywordLoop,
            TokenKind::KeywordReturn,
            TokenKind::KeywordDefer,
            TokenKind::KeywordUnsafe,
            TokenKind::KeywordPerform,
            TokenKind::KeywordDo,
            TokenKind::KeywordHandle,
            TokenKind::KeywordWhere,
            TokenKind::KeywordTrue,
            TokenKind::KeywordFalse,
            TokenKind::KeywordBreak,
            TokenKind::KeywordContinue,
            TokenKind::KeywordRec,
            TokenKind::FixityPrefix,
            TokenKind::FixityPostfix,
            TokenKind::FixityInfixLeft,
            TokenKind::FixityInfixRight,
            TokenKind::FixityInfixNonassoc,
            TokenKind::FixityTernary,
            TokenKind::PipeForward,
            TokenKind::PipeBackward,
            TokenKind::Dot,
            TokenKind::Comma,
            TokenKind::Semicolon,
            TokenKind::Colon,
            TokenKind::ColonColon,
            TokenKind::At,
            TokenKind::Bar,
            TokenKind::Ampersand,
            TokenKind::Assign,
            TokenKind::ColonAssign,
            TokenKind::Arrow,
            TokenKind::DoubleArrow,
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::LBracket,
            TokenKind::RBracket,
            TokenKind::LBrace,
            TokenKind::RBrace,
            TokenKind::Plus,
            TokenKind::Minus,
            TokenKind::Star,
            TokenKind::Slash,
            TokenKind::Percent,
            TokenKind::Caret,
            TokenKind::EqEq,
            TokenKind::NotEqual,
            TokenKind::Lt,
            TokenKind::Le,
            TokenKind::Gt,
            TokenKind::Ge,
            TokenKind::LogicalAnd,
            TokenKind::LogicalOr,
            TokenKind::Not,
            TokenKind::Question,
            TokenKind::Ellipsis,
            TokenKind::DotDot,
            TokenKind::Underscore,
            TokenKind::Comment,
            TokenKind::Whitespace,
            TokenKind::EndOfFile,
            TokenKind::Unknown,
        ] {
            for (keyword, token) in [
                ("operation", TokenKind::KeywordOperation),
                ("pattern", TokenKind::KeywordPattern),
            ] {
                let tokens = [(tag, range.clone())];
                assert_eq!(
                    outcome(
                        build_context_keyword(build_lower_ident(&input), keyword, token),
                        &input,
                        &tokens
                    ),
                    outcome(
                        before_build_context_keyword(
                            before_build_lower_ident(&input),
                            keyword,
                            token
                        ),
                        &input,
                        &tokens
                    ),
                    "{tag:?} {keyword} {word:?}"
                );
                assert_eq!(
                    outcome(
                        build_context_keyword(build_lower_ident(&input), keyword, token),
                        &input,
                        &[]
                    ),
                    outcome(
                        before_build_context_keyword(
                            before_build_lower_ident(&input),
                            keyword,
                            token
                        ),
                        &input,
                        &[]
                    )
                );
            }
        }
    }
}

fn before_build_thread_operation_keyword_ident(
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy {
    choice((
        just(TokenKind::KeywordSpawn).map_with_span(move |_, span: Range<usize>| Ident {
            name: "spawn".into(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordYield).map_with_span(move |_, span: Range<usize>| Ident {
            name: "yield".into(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(move |_, span: Range<usize>| Ident {
            name: "join".into(),
            span: range_to_span(span),
        }),
    ))
}

fn before_build_effect_segment<'src, P>(
    source: &'src str,
    ident: P,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident,
        before_build_thread_operation_keyword_ident(),
        just(TokenKind::KeywordAwait).map_with_span(move |_, span: Range<usize>| {
            let slice = &source[span.start..span.end];
            Ident {
                name: slice.to_string(),
                span: range_to_span(span),
            }
        }),
    ))
}

fn before_build_qualified_tail_ident<'src, P>(
    ident: P,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident,
        just(TokenKind::KeywordStruct).map_with_span(move |_, span: Range<usize>| Ident {
            name: "struct".into(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordMatch).map_with_span(move |_, span: Range<usize>| Ident {
            name: "match".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(move |_, span: Range<usize>| Ident {
            name: "join".to_string(),
            span: range_to_span(span),
        }),
    ))
}

#[test]
fn contextual_names_preserve_token_choices_unicode_and_rejections() {
    let tags = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::CharLiteral,
        TokenKind::StringLiteral,
        TokenKind::KeywordModule,
        TokenKind::KeywordUse,
        TokenKind::KeywordAs,
        TokenKind::KeywordPub,
        TokenKind::KeywordSelf,
        TokenKind::KeywordSuper,
        TokenKind::KeywordLet,
        TokenKind::KeywordVar,
        TokenKind::KeywordConst,
        TokenKind::KeywordMut,
        TokenKind::KeywordMove,
        TokenKind::KeywordFn,
        TokenKind::KeywordTest,
        TokenKind::KeywordExpect,
        TokenKind::KeywordRequire,
        TokenKind::KeywordType,
        TokenKind::KeywordStruct,
        TokenKind::KeywordEnum,
        TokenKind::KeywordAlias,
        TokenKind::KeywordNew,
        TokenKind::KeywordTrait,
        TokenKind::KeywordImpl,
        TokenKind::KeywordExtern,
        TokenKind::KeywordAsync,
        TokenKind::KeywordAwait,
        TokenKind::KeywordYield,
        TokenKind::KeywordSpawn,
        TokenKind::KeywordJoin,
        TokenKind::KeywordEffect,
        TokenKind::KeywordOperation,
        TokenKind::KeywordHandler,
        TokenKind::KeywordPattern,
        TokenKind::KeywordActor,
        TokenKind::KeywordSpec,
        TokenKind::KeywordMacro,
        TokenKind::KeywordIf,
        TokenKind::KeywordThen,
        TokenKind::KeywordElse,
        TokenKind::KeywordMatch,
        TokenKind::KeywordWhen,
        TokenKind::KeywordWith,
        TokenKind::KeywordFor,
        TokenKind::KeywordIn,
        TokenKind::KeywordWhile,
        TokenKind::KeywordLoop,
        TokenKind::KeywordReturn,
        TokenKind::KeywordDefer,
        TokenKind::KeywordUnsafe,
        TokenKind::KeywordPerform,
        TokenKind::KeywordDo,
        TokenKind::KeywordHandle,
        TokenKind::KeywordWhere,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::KeywordBreak,
        TokenKind::KeywordContinue,
        TokenKind::KeywordRec,
        TokenKind::FixityPrefix,
        TokenKind::FixityPostfix,
        TokenKind::FixityInfixLeft,
        TokenKind::FixityInfixRight,
        TokenKind::FixityInfixNonassoc,
        TokenKind::FixityTernary,
        TokenKind::PipeForward,
        TokenKind::PipeBackward,
        TokenKind::Dot,
        TokenKind::Comma,
        TokenKind::Semicolon,
        TokenKind::Colon,
        TokenKind::ColonColon,
        TokenKind::At,
        TokenKind::Bar,
        TokenKind::Ampersand,
        TokenKind::Assign,
        TokenKind::ColonAssign,
        TokenKind::Arrow,
        TokenKind::DoubleArrow,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::LBracket,
        TokenKind::RBracket,
        TokenKind::LBrace,
        TokenKind::RBrace,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Percent,
        TokenKind::Caret,
        TokenKind::EqEq,
        TokenKind::NotEqual,
        TokenKind::Lt,
        TokenKind::Le,
        TokenKind::Gt,
        TokenKind::Ge,
        TokenKind::LogicalAnd,
        TokenKind::LogicalOr,
        TokenKind::Not,
        TokenKind::Question,
        TokenKind::Ellipsis,
        TokenKind::DotDot,
        TokenKind::Underscore,
        TokenKind::Comment,
        TokenKind::Whitespace,
        TokenKind::EndOfFile,
        TokenKind::Unknown,
    ];
    for input in [
        "x",
        "operation",
        "await",
        "spawn",
        "match",
        "あ",
        "e\u{301}",
        "終尾",
    ] {
        let ident = build_ident(input);
        for tag in tags {
            for tokens in [
                vec![],
                vec![(tag, 0..input.len())],
                vec![
                    (tag, 0..input.len()),
                    (TokenKind::Unknown, input.len()..input.len()),
                ],
            ] {
                assert_eq!(
                    outcome(build_thread_operation_keyword_ident(), input, &tokens),
                    outcome(
                        before_build_thread_operation_keyword_ident(),
                        input,
                        &tokens
                    )
                );
                assert_eq!(
                    outcome(build_effect_segment(input, ident), input, &tokens),
                    outcome(before_build_effect_segment(input, ident), input, &tokens)
                );
                assert_eq!(
                    outcome(build_qualified_tail_ident(ident), input, &tokens),
                    outcome(before_build_qualified_tail_ident(ident), input, &tokens)
                );
            }
        }
    }
}
#[test]
fn qualified_effect_names_preserve_segment_order_separator_errors_and_spans() {
    let input = "あ.終.尾";
    let ident = build_ident(input);
    let tags = [
        TokenKind::KeywordSpawn,
        TokenKind::KeywordYield,
        TokenKind::KeywordJoin,
        TokenKind::KeywordAwait,
        TokenKind::KeywordMatch,
        TokenKind::KeywordSelf,
        TokenKind::Identifier,
        TokenKind::Unknown,
    ];
    for head in tags {
        for tail in tags {
            for sep in [TokenKind::Dot, TokenKind::ColonColon, TokenKind::Comma] {
                let separator = choice((
                    just(TokenKind::Dot).to(()),
                    just(TokenKind::ColonColon).to(()),
                ));
                for tokens in [
                    vec![(head, 0..3)],
                    vec![(head, 0..3), (sep, 3..4)],
                    vec![(head, 0..3), (sep, 3..4), (tail, 4..7)],
                ] {
                    assert_eq!(
                        outcome(
                            super::super::name_paths::build_effect_ident(
                                build_effect_segment(input, ident),
                                separator
                            ),
                            input,
                            &tokens
                        ),
                        outcome(
                            super::super::name_paths::build_effect_ident(
                                before_build_effect_segment(input, ident),
                                separator
                            ),
                            input,
                            &tokens
                        )
                    );
                    assert_eq!(
                        outcome(
                            super::super::name_paths::build_qualified_name(
                                ident,
                                separator,
                                build_qualified_tail_ident(ident)
                            ),
                            input,
                            &tokens
                        ),
                        outcome(
                            super::super::name_paths::build_qualified_name(
                                ident,
                                separator,
                                before_build_qualified_tail_ident(ident)
                            ),
                            input,
                            &tokens
                        )
                    );
                }
            }
        }
    }
}
