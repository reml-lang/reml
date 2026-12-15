//! Matches symbol prefixes, records CST and operator observations, and delegates trailing space through borrowed fields.
use super::{
    lexical_space::{self, Progress, SpaceRequirement},
    span_from_inputs, CstBuilder, CstToken, Input, ParseError, ParseState, Parser, ParserId,
    ParserMetaKind, Reply, Span, TextString,
};

pub(super) fn parser<S>(
    space: S,
    text: impl AsRef<str>,
    requirement: SpaceRequirement,
) -> Parser<()>
where
    S: Into<Option<Parser<()>>>,
{
    let text = text.as_ref().to_string();
    let space = space.into();
    let id = ParserId::fresh();
    Parser::with_id(id, move |state| {
        state.register_meta(id, ParserMetaKind::Symbol, text.clone(), None);
        parse_symbol(state, &text, &space, requirement)
    })
}

/// Owns the starting input in its original scope and moves it to rollback only after recording CST. Declare it before rest to preserve drop order.
#[inline(always)]
fn parse_symbol(
    state: &mut ParseState,
    text: &String,
    space: &Option<Parser<()>>,
    requirement: SpaceRequirement,
) -> Reply<()> {
    if text.is_empty() {
        return Reply::Err {
            error: ParseError::new("空の記号は許可されていません", state.input().position()),
            consumed: false,
            committed: false,
        };
    }
    let start_input = state.input().clone();
    let mut rollback = None;
    let remaining = start_input.remaining();
    if !remaining.starts_with(text) {
        return Reply::Err {
            error: ParseError::new(format!("期待した記号: {}", text), state.input().position())
                .with_expected_tokens([text.clone()]),
            consumed: false,
            committed: false,
        };
    }
    let rest = start_input.advance(text.len());
    let span = span_from_inputs(&start_input, &rest);
    state.set_input(rest.clone());
    record_token(&mut state.cst_builder, text, &span);
    let _ = rollback.insert(start_input);
    parse_tail(state, space, &mut rollback, &rest, span, requirement)
}

/// Preserves the distinction between a CST symbol and a semantic operator.
#[inline(always)]
fn record_token(builder: &mut Option<CstBuilder>, text: &str, span: &Span) {
    if let Some(builder) = builder.as_mut() {
        builder.push_token(CstToken {
            kind: TextString::from("symbol"),
            text: TextString::from(text.to_owned()),
            span: span.clone(),
        });
    }
}

#[inline(always)]
fn parse_tail(
    state: &mut ParseState,
    space: &Option<Parser<()>>,
    rollback: &mut Option<Input>,
    rest: &Input,
    span: Span,
    requirement: SpaceRequirement,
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
        requirement,
    ) {
        return reply;
    }
    state.record_semantic_token("operator", span.clone());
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
