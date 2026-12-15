//! Classifies expected tokens using only token kinds and the expected-token sequence.
use crate::diagnostic::ExpectedToken;
use crate::token::TokenKind;
/// Checks whether an expected token is handled by expression recovery.
pub(super) fn is_expression_recover_context(expectations: &[Option<TokenKind>]) -> bool {
    let mut has_identifier = false;
    let mut has_int_literal = false;
    let mut has_lparen = false;
    for expectation in expectations {
        match expectation {
            Some(TokenKind::Identifier) | Some(TokenKind::UpperIdentifier) => has_identifier = true,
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
        TokenKind::Identifier
        | TokenKind::UpperIdentifier
        | TokenKind::IntLiteral
        | TokenKind::FloatLiteral
        | TokenKind::CharLiteral
        | TokenKind::StringLiteral => literal_kind_expectations(kind),
        TokenKind::Comment => vec![ET::custom("comment")],
        TokenKind::Whitespace => vec![ET::custom("whitespace")],
        TokenKind::EndOfFile => vec![ET::eof()],
        TokenKind::Unknown => vec![ET::custom("unknown token")],
        _ => punctuation_kind_expectations(kind),
    }
}

fn literal_kind_expectations(kind: &TokenKind) -> Vec<ExpectedToken> {
    use ExpectedToken as ET;
    match kind {
        TokenKind::Identifier => vec![ET::class("identifier")],
        TokenKind::UpperIdentifier => vec![ET::class("upper-identifier")],
        TokenKind::IntLiteral => vec![ET::class("integer-literal")],
        TokenKind::FloatLiteral => vec![ET::class("float-literal")],
        TokenKind::CharLiteral => vec![ET::class("char-literal")],
        TokenKind::StringLiteral => vec![ET::class("string-literal")],
        _ => Vec::new(),
    }
}
fn punctuation_kind_expectations(kind: &TokenKind) -> Vec<ExpectedToken> {
    use ExpectedToken as ET;
    match kind {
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
        TokenKind::CompoundAssign(spelling) => vec![ET::token(*spelling)],
        TokenKind::ColonAssign => vec![ET::token(":=")],
        TokenKind::PipeForward => vec![ET::token("|>")],
        TokenKind::PipeBackward => vec![ET::token("<|")],
        TokenKind::Bar => vec![ET::token("|")],
        TokenKind::At => vec![ET::token("@")],
        TokenKind::Ampersand => vec![ET::token("&")],
        TokenKind::Plus => vec![ET::token("+")],
        TokenKind::Minus => vec![ET::token("-")],
        TokenKind::Star => vec![ET::token("*")],
        TokenKind::Power => vec![ET::token("**")],
        TokenKind::Tilde => vec![ET::token("~")],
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
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "expected_tokens_tests.rs"]
mod tests;
