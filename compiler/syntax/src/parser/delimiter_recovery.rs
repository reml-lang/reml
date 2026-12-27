//! 構文の境界を消費せず、欠けた閉じ区切りを記録する。
use super::SyntaxRecoveryMode;
use crate::parser::parse_error::Simple;
use crate::token::TokenKind;
use chumsky::{error::Error, prelude::*};
use std::ops::Range;

pub(super) const INSERTED_DELIMITER: &str = "reml.syntax.inserted_delimiter";

pub(super) fn closing_delimiter(
    close: TokenKind,
    boundaries: &'static [TokenKind],
    mode: SyntaxRecoveryMode,
) -> impl Parser<TokenKind, (), Error = Simple<TokenKind>> + Clone {
    just(close)
        .ignored()
        .or(filter(move |found| boundaries.contains(found))
            .try_map(move |found, span: Range<usize>| {
                if mode == SyntaxRecoveryMode::FailFast {
                    Err(missing_delimiter(close, found, span.start))
                } else {
                    Ok(found)
                }
            })
            .validate(move |found, span: Range<usize>, emit| {
                emit(missing_delimiter(close, found, span.start));
            })
            .rewind())
}

fn missing_delimiter(close: TokenKind, found: TokenKind, offset: usize) -> Simple<TokenKind> {
    Simple::expected_input_found(offset..offset, [Some(close)], Some(found))
        .with_label(INSERTED_DELIMITER)
}

pub(super) fn inserted_delimiter(error: &Simple<TokenKind>) -> Option<&'static str> {
    match missing_delimiter_token(error)? {
        TokenKind::RParen => Some(")"),
        TokenKind::RBracket => Some("]"),
        TokenKind::RBrace => Some("}"),
        _ => None,
    }
}

pub(super) fn missing_delimiter_token(error: &Simple<TokenKind>) -> Option<TokenKind> {
    if error.label() != Some(INSERTED_DELIMITER) {
        return None;
    }
    let mut delimiters = error.expected().flatten().filter(|token| {
        matches!(
            token,
            TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket
        )
    });
    let delimiter = delimiters.next()?;
    delimiters.next().is_none().then_some(delimiter)
}
