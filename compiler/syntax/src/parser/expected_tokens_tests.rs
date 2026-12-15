use super::*;
mod original {
    use super::*;
    pub(super) fn is_expression_recover_context(expectations: &[Option<TokenKind>]) -> bool {
        let mut has_identifier = false;
        let mut has_int_literal = false;
        let mut has_lparen = false;
        for expectation in expectations {
            match expectation {
                Some(TokenKind::Identifier) | Some(TokenKind::UpperIdentifier) => {
                    has_identifier = true
                }
                Some(TokenKind::IntLiteral) => has_int_literal = true,
                Some(TokenKind::LParen) => has_lparen = true,
                _ => {}
            }
        }
        has_identifier && has_int_literal && has_lparen
    }

    /// Builds the expected-token list for an expression context.
    pub(super) fn expression_expected_tokens() -> Vec<ExpectedToken> {
        use ExpectedToken as ET;
        vec![
            ET::keyword("async"),
            ET::keyword("await"),
            ET::keyword("yield"),
            ET::keyword("spawn"),
            ET::keyword("join"),
            ET::keyword("continue"),
            ET::keyword("defer"),
            ET::keyword("do"),
            ET::keyword("effect"),
            ET::keyword("false"),
            ET::keyword("for"),
            ET::keyword("handle"),
            ET::keyword("if"),
            ET::keyword("loop"),
            ET::keyword("match"),
            ET::keyword("fn"),
            ET::keyword("perform"),
            ET::keyword("return"),
            ET::keyword("self"),
            ET::keyword("true"),
            ET::keyword("unsafe"),
            ET::keyword("while"),
            ET::token("!"),
            ET::token("("),
            ET::token("-"),
            ET::token("["),
            ET::token("{"),
            ET::token("|"),
            ET::class("char-literal"),
            ET::class("float-literal"),
            ET::class("identifier"),
            ET::class("integer-literal"),
            ET::class("string-literal"),
            ET::class("upper-identifier"),
        ]
    }

    /// Converts a token kind to an expected token.
    pub(super) fn token_kind_expectations(kind: &TokenKind) -> Vec<ExpectedToken> {
        use ExpectedToken as ET;

        if let Some(keyword) = kind.keyword_literal() {
            return vec![ET::keyword(keyword)];
        }

        match kind {
            TokenKind::Identifier => vec![ET::class("identifier")],
            TokenKind::UpperIdentifier => vec![ET::class("upper-identifier")],
            TokenKind::IntLiteral => vec![ET::class("integer-literal")],
            TokenKind::FloatLiteral => vec![ET::class("float-literal")],
            TokenKind::CharLiteral => vec![ET::class("char-literal")],
            TokenKind::StringLiteral => vec![ET::class("string-literal")],
            TokenKind::LParen => vec![ET::token("(")],
            TokenKind::RParen => vec![ET::token(")")],
            TokenKind::LBrace => vec![ET::token("{")],
            TokenKind::RBrace => vec![ET::token("}")],
            TokenKind::LBracket => vec![ET::token("[")],
            TokenKind::RBracket => vec![ET::token("]")],
            TokenKind::Comma => vec![ET::token(",")],
            TokenKind::Colon => vec![ET::token(":")],
            TokenKind::ColonColon => vec![ET::token("::")],
            TokenKind::Semicolon => vec![ET::token(";")],
            TokenKind::Arrow => vec![ET::token("->")],
            TokenKind::DoubleArrow => vec![ET::token("=>")],
            TokenKind::Assign => vec![ET::token("=")],
            TokenKind::ColonAssign => vec![ET::token(":=")],
            TokenKind::PipeForward => vec![ET::token("|>")],
            TokenKind::PipeBackward => vec![ET::token("<|")],
            TokenKind::Bar => vec![ET::token("|")],
            TokenKind::At => vec![ET::token("@")],
            TokenKind::Ampersand => vec![ET::token("&")],
            TokenKind::Plus => vec![ET::token("+")],
            TokenKind::Minus => vec![ET::token("-")],
            TokenKind::Star => vec![ET::token("*")],
            TokenKind::Slash => vec![ET::token("/")],
            TokenKind::Percent => vec![ET::token("%")],
            TokenKind::Caret => vec![ET::token("^")],
            TokenKind::Lt => vec![ET::token("<")],
            TokenKind::Le => vec![ET::token("<=")],
            TokenKind::Gt => vec![ET::token(">")],
            TokenKind::Ge => vec![ET::token(">=")],
            TokenKind::EqEq => vec![ET::token("==")],
            TokenKind::NotEqual => vec![ET::token("!=")],
            TokenKind::LogicalAnd => vec![ET::token("&&")],
            TokenKind::LogicalOr => vec![ET::token("||")],
            TokenKind::Not => vec![ET::token("!")],
            TokenKind::Question => vec![ET::token("?")],
            TokenKind::Dot => vec![ET::token(".")],
            TokenKind::Ellipsis => vec![ET::token("...")],
            TokenKind::DotDot => vec![ET::token("..")],
            TokenKind::Underscore => vec![ET::token("_")],
            TokenKind::Comment => vec![ET::custom("comment")],
            TokenKind::Whitespace => vec![ET::custom("whitespace")],
            TokenKind::EndOfFile => vec![ET::eof()],
            TokenKind::Unknown => vec![ET::custom("unknown token")],
            _ => Vec::new(),
        }
    }
}
#[test]
fn all_token_kinds_keep_keyword_priority_and_every_candidate_field() {
    let kinds = [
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
    for kind in kinds {
        let before = original::token_kind_expectations(&kind);
        let after = token_kind_expectations(&kind);
        assert_eq!(before, after, "{kind:?}");
        assert_eq!(
            serde_json::to_value(before).unwrap(),
            serde_json::to_value(&after).unwrap()
        );
        if let Some(keyword) = kind.keyword_literal() {
            assert_eq!(after, vec![ExpectedToken::keyword(keyword)]);
        }
    }
}
#[test]
fn expression_context_masks_duplicates_noise_and_order_keep_three_required_classes() {
    for mask in 0..8 {
        for identifier in [TokenKind::Identifier, TokenKind::UpperIdentifier] {
            let mut expectations = vec![None, Some(TokenKind::RParen), Some(TokenKind::KeywordUse)];
            for (bit, kind) in [
                (1, identifier),
                (2, TokenKind::IntLiteral),
                (4, TokenKind::LParen),
            ] {
                if mask & bit != 0 {
                    expectations.extend([Some(kind), Some(kind)]);
                }
            }
            for reverse in [false, true] {
                if reverse {
                    expectations.reverse();
                }
                assert_eq!(
                    original::is_expression_recover_context(&expectations),
                    is_expression_recover_context(&expectations)
                );
                assert_eq!(is_expression_recover_context(&expectations), mask == 7);
            }
        }
    }
}
#[test]
fn expression_candidate_sequence_and_fields_keep_original_order() {
    let before = original::expression_expected_tokens();
    let after = expression_expected_tokens();
    assert_eq!(before, after);
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(&after).unwrap()
    );
    assert_eq!(after.first(), Some(&ExpectedToken::keyword("async")));
    assert_eq!(
        after.last(),
        Some(&ExpectedToken::class("upper-identifier"))
    );
}
