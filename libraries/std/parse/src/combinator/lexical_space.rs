//! Handles trailing whitespace for one lexical token and borrows ParseState only for the callback.
use super::{
    slice_input_text, span_from_inputs, CstBuilder, Input, ParseState, Parser, Reply, Trivia,
    TriviaKind,
};

/// Short-lived view borrowing the existing input, parser, and ParseState without cloning.
pub(super) struct Progress<'a> {
    pub(super) rollback: &'a mut Option<Input>,
    pub(super) tail: &'a mut Input,
    pub(super) consumed: &'a mut bool,
    pub(super) committed: &'a mut bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SpaceRequirement {
    Optional,
    Required,
}

/// Uses T only for the Err return type, leaving the child value with its caller.
/// Selects and runs the callback, restores the input, then drops the selected Parser in the same scope.
#[inline(always)]
pub(super) fn parse<T>(
    state: &mut ParseState,
    space: &Option<Parser<()>>,
    progress: Progress<'_>,
    requirement: SpaceRequirement,
) -> Option<Reply<T>> {
    let required = requirement == SpaceRequirement::Required;
    if required || !state.layout_active() {
        if let Some(space_parser) = space.clone().or_else(|| state.space()) {
            state.set_input(progress.tail.clone());
            let space_start = progress.tail.clone();
            match space_parser.parse(state) {
                Reply::Ok {
                    rest: space_rest,
                    consumed: space_consumed,
                    committed: space_committed,
                    ..
                } => {
                    *progress.consumed = *progress.consumed || space_consumed;
                    *progress.committed = *progress.committed || space_committed;
                    *progress.tail = space_rest.clone();
                    state.set_input(space_rest);
                    record_trivia(
                        &mut state.cst_builder,
                        space_consumed,
                        &space_start,
                        progress.tail,
                    );
                }
                Reply::Err {
                    error,
                    consumed: space_consumed,
                    committed,
                } => {
                    if required || space_consumed || committed {
                        state.set_input(progress.rollback.take().expect("キーワード開始入力"));
                        return Some(Reply::Err {
                            error,
                            consumed: true,
                            committed: *progress.committed || committed,
                        });
                    } else {
                        state.set_input(progress.tail.clone());
                    }
                }
            }
        }
    }
    None
}

#[inline(always)]
fn record_trivia(builder: &mut Option<CstBuilder>, consumed: bool, start: &Input, tail: &Input) {
    if consumed && builder.is_some() {
        if let Some(text) = slice_input_text(start, tail) {
            let span = span_from_inputs(start, tail);
            if let Some(builder) = builder.as_mut() {
                builder.push_trivia(
                    Trivia {
                        kind: TriviaKind::Whitespace,
                        text,
                        span,
                    },
                    true,
                );
            }
        }
    }
}
