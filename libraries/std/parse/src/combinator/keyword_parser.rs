//! Separates keyword boundary checks, CST recording, and whitespace parsing, with the caller owning rollback input.
use super::lexical_space::{self, Progress};
use super::{
    is_ident_continue, is_ident_start, span_from_inputs, CstBuilder, CstToken, IdentifierProfile,
    Input, InputPosition, ParseError, ParseState, Parser, ParserId, ParserMetaKind, Reply, Span,
    TextString,
};

pub(super) fn parser<S>(space: S, kw: impl AsRef<str>) -> Parser<()>
where
    S: Into<Option<Parser<()>>>,
{
    let kw = kw.as_ref().to_string();
    let space = space.into();
    let id = ParserId::fresh();
    Parser::with_id(id, move |state| {
        state.register_meta(id, ParserMetaKind::Keyword, kw.clone(), None);
        parse_keyword(state, &kw, &space)
    })
}

/// The caller owns the original input in the same scope and moves it only on restoration, without extra cloning or allocation.
#[inline(always)]
fn parse_keyword(state: &mut ParseState, kw: &String, space: &Option<Parser<()>>) -> Reply<()> {
    if kw.is_empty() {
        return Reply::Err {
            error: ParseError::new(
                "空のキーワードは許可されていません",
                state.input().position(),
            ),
            consumed: false,
            committed: false,
        };
    }
    let start_input = state.input().clone();
    // Declare before rest so restoration drops the input in the same order as the original start_input.
    let mut rollback = None;
    let remaining = start_input.remaining();
    if !remaining.starts_with(kw) {
        return Reply::Err {
            error: ParseError::new(
                format!("期待したキーワード: {}", kw),
                state.input().position(),
            )
            .with_expected_tokens([kw.clone()]),
            consumed: false,
            committed: false,
        };
    }
    let rest = start_input.advance(kw.len());
    if let Some(rejection) = boundary_rejection(&rest, state.identifier_profile()) {
        state.set_input(start_input);
        return rejected_boundary(rejection, kw, rest.position());
    }
    let span = span_from_inputs(&start_input, &rest);
    state.set_input(rest.clone());
    record_token(&mut state.cst_builder, kw, &span);
    let _ = rollback.insert(start_input);
    parse_tail(state, space, &mut rollback, &rest, span)
}

/// Character checks borrow only the input and Copy profile, independent of parse state and diagnostics.
enum BoundaryRejection {
    Invalid(&'static str),
    Identifier,
}

#[inline(always)]
fn boundary_rejection(rest: &Input, profile: IdentifierProfile) -> Option<BoundaryRejection> {
    let ch = rest.remaining().chars().next()?;
    if let Err(msg) = profile.validate_char(ch) {
        return Some(BoundaryRejection::Invalid(msg));
    }
    if is_ident_continue(ch, profile) || is_ident_start(ch, profile) {
        return Some(BoundaryRejection::Identifier);
    }
    None
}

/// Builds the diagnostic after restoring the input, as in the original implementation.
#[inline(always)]
fn rejected_boundary(rejection: BoundaryRejection, kw: &str, position: InputPosition) -> Reply<()> {
    let (error, consumed) = match rejection {
        BoundaryRejection::Invalid(msg) => (ParseError::new(msg, position), true),
        BoundaryRejection::Identifier => (
            ParseError::new(
                format!("キーワード '{}' の後ろに識別子が続いています", kw),
                position,
            ),
            false,
        ),
    };
    Reply::Err {
        error,
        consumed,
        committed: false,
    }
}

/// CST recording borrows only the builder and string slice, preserving the original single string copy.
#[inline(always)]
fn record_token(builder: &mut Option<CstBuilder>, kw: &str, span: &Span) {
    if let Some(builder) = builder.as_mut() {
        builder.push_token(CstToken {
            kind: TextString::from("keyword"),
            text: TextString::from(kw.to_owned()),
            span: span.clone(),
        });
    }
}

/// Holds only the progress flag and tail locally. The caller retains the initial input and remainder.
#[inline(always)]
fn parse_tail(
    state: &mut ParseState,
    space: &Option<Parser<()>>,
    rollback: &mut Option<Input>,
    rest: &Input,
    span: Span,
) -> Reply<()> {
    let mut tail_input = rest.clone();
    let mut consumed_flag = true;
    let mut committed_flag = false;
    if let Some(reply) = lexical_space::parse(
        state,
        space,
        Progress {
            rollback,
            tail: &mut tail_input,
            consumed: &mut consumed_flag,
            committed: &mut committed_flag,
        },
        lexical_space::SpaceRequirement::Optional,
    ) {
        return reply;
    }
    state.record_semantic_token("keyword", span.clone());
    Reply::Ok {
        value: (),
        span,
        consumed: consumed_flag,
        committed: committed_flag,
        rest: tail_input,
    }
}

#[cfg(test)]
mod tests;
