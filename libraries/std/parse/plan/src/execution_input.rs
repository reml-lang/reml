//! Read-only text, byte, and token input views. Source and tokens are borrowed from their owners.

use super::{lexer, lexer_engine, InputKind, PlanValue};
use std::collections::BTreeMap;

pub(super) enum ExecutionInput<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
    Tokens {
        output: &'a lexer_engine::LexerOutput,
        tokens: Vec<&'a lexer::LexToken>,
    },
}

impl<'a> ExecutionInput<'a> {
    pub(super) fn tokens(output: &'a lexer_engine::LexerOutput) -> Self {
        Self::Tokens {
            output,
            tokens: output.semantic_tokens().collect(),
        }
    }

    pub(super) fn kind(&self) -> InputKind {
        match self {
            Self::Text(_) => InputKind::Text,
            Self::Bytes(_) => InputKind::Bytes,
            Self::Tokens { .. } => InputKind::Tokens,
        }
    }

    pub(super) fn source(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Bytes(_) => "",
            Self::Tokens { output, .. } => output.source(),
        }
    }

    pub(super) fn end_cursor(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Bytes(bytes) => bytes.len(),
            Self::Tokens { tokens, .. } => tokens.len(),
        }
    }

    pub(super) fn byte_offset(&self, cursor: usize) -> usize {
        match self {
            Self::Text(text) => cursor.min(text.len()),
            Self::Bytes(bytes) => cursor.min(bytes.len()),
            Self::Tokens { output, tokens } => tokens
                .get(cursor)
                .map(|token| token.lexeme_span().start)
                .unwrap_or_else(|| output.source().len()),
        }
    }

    pub(super) fn position(&self, cursor: usize) -> lexer::SourcePosition {
        match self {
            Self::Text(text) => lexer::SourcePosition::at(text, cursor),
            Self::Bytes(bytes) => lexer::SourcePosition {
                byte: cursor.min(bytes.len()),
                line: 1,
                column: cursor.min(bytes.len()) + 1,
            },
            Self::Tokens { output, tokens } => tokens
                .get(cursor)
                .map(|token| token.source_span().start)
                .unwrap_or_else(|| {
                    lexer::SourcePosition::at(output.source(), output.source().len())
                }),
        }
    }

    pub(super) fn next_cursor(&self, cursor: usize) -> Option<usize> {
        match self {
            Self::Text(text) => text
                .get(cursor..)?
                .chars()
                .next()
                .map(|ch| cursor + ch.len_utf8()),
            Self::Bytes(bytes) => (cursor < bytes.len()).then_some(cursor + 1),
            Self::Tokens { tokens, .. } => (cursor < tokens.len()).then_some(cursor + 1),
        }
    }

    pub(super) fn token(&self, cursor: usize) -> Option<&lexer::LexToken> {
        match self {
            Self::Tokens { tokens, .. } => tokens.get(cursor).copied(),
            Self::Text(_) | Self::Bytes(_) => None,
        }
    }

    pub(super) fn byte_len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Bytes(bytes) => bytes.len(),
            Self::Tokens { output, .. } => output.source().len(),
        }
    }
}

pub(super) fn position_value(position: lexer::SourcePosition) -> PlanValue {
    PlanValue::Record(BTreeMap::from([
        ("byte".into(), PlanValue::Int(position.byte as i64)),
        ("column".into(), PlanValue::Int(position.column as i64)),
        ("line".into(), PlanValue::Int(position.line as i64)),
    ]))
}
#[cfg(test)]
#[path = "execution_input_tests.rs"]
mod tests;
