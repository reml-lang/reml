//! Fetches layout tokens, produces non-consuming replies, and records CST tokens.
use super::{
    empty_span, CstBuilder, Input, InputPosition, ParseError, ParseState, Parser, Reply, Span,
    TextString, Trivia, TriviaKind,
};

pub(super) fn parser(text: impl AsRef<str>) -> Parser<()> {
    let expected = text.as_ref().to_string();
    Parser::new(move |state| execute(state, &expected))
}

#[derive(Clone, Copy)]
enum Rejection {
    Disabled,
    Mismatch,
    Missing,
}

/// Produce and pop one token in the original order. The caller owns its text until it is moved into the CST.
#[inline(always)]
fn execute(state: &mut ParseState, expected: &str) -> Reply<()> {
    if !state.layout_active() {
        return rejected(expected, state.input().position(), Rejection::Disabled);
    }
    state.produce_layout_tokens();
    if let Some(token) = state.layout_pop_token() {
        if token == expected {
            if state.cst_enabled() {
                let span = empty_span(state.input());
                record_trivia(&mut state.cst_builder, TextString::from(token), span);
            }
            return accepted(state.input());
        } else {
            return rejected(expected, state.input().position(), Rejection::Mismatch);
        }
    }
    rejected(expected, state.input().position(), Rejection::Missing)
}

/// Records the existing text and span in their original order without using state, queue, or configuration.
#[inline(always)]
fn record_trivia(builder: &mut Option<CstBuilder>, text: TextString, span: Span) {
    if let Some(builder) = builder.as_mut() {
        builder.push_trivia(
            Trivia {
                kind: TriviaKind::Layout,
                text,
                span,
            },
            true,
        );
    }
}

#[inline(always)]
fn accepted(input: &Input) -> Reply<()> {
    Reply::Ok {
        value: (),
        span: empty_span(input),
        consumed: false,
        committed: false,
        rest: input.clone(),
    }
}

/// Builds a rejection from the expected text, position, and reason, preserving the original copies and non-consuming flags.
#[inline(always)]
fn rejected(expected: &str, position: InputPosition, reason: Rejection) -> Reply<()> {
    let message = match reason {
        Rejection::Disabled => format!("レイアウトが無効の状態で {} を要求しました", expected),
        Rejection::Mismatch => format!("期待したレイアウトトークン: {}", expected),
        Rejection::Missing => format!("レイアウトトークンが不足しています: {}", expected),
    };
    Reply::Err {
        error: ParseError::new(message, position).with_expected_tokens([expected.to_owned()]),
        consumed: false,
        committed: false,
    }
}

#[cfg(test)]
mod tests;
