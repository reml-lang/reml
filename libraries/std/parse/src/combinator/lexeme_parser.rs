//! Keeps the child value in its original scope and delegates only trailing whitespace handling.
use super::{
    lexical_space::{self, Progress, SpaceRequirement},
    ParseState, Parser, Reply,
};

pub(super) fn parser<A, S>(space: S, parser: Parser<A>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
    S: Into<Option<Parser<()>>>,
{
    let space = space.into();
    // Capture the child and whitespace parser in the original closure's first-use order.
    Parser::new(move |state| execute(state, &parser, &space))
}

/// The caller owns the child Reply's value, span, and remainder throughout the whitespace callback or rejection.
#[inline(always)]
fn execute<A>(state: &mut ParseState, parser: &Parser<A>, space: &Option<Parser<()>>) -> Reply<A>
where
    A: Clone + Send + Sync + 'static,
{
    let start_input = state.input().clone();
    // Declare before rest to preserve the final release order of the starting Input.
    let mut rollback = None;
    match parser.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            state.set_input(rest.clone());
            let _ = rollback.insert(start_input);
            let mut tail_input = rest.clone();
            let mut consumed_flag = consumed;
            let mut committed_flag = committed;
            if let Some(reply) = lexical_space::parse(
                state,
                space,
                Progress {
                    rollback: &mut rollback,
                    tail: &mut tail_input,
                    consumed: &mut consumed_flag,
                    committed: &mut committed_flag,
                },
                SpaceRequirement::Optional,
            ) {
                return reply;
            }
            Reply::Ok {
                value,
                span,
                consumed: consumed_flag,
                committed: committed_flag,
                rest: tail_input,
            }
        }
        // On child failure, preserve any input advance made by that child.
        Reply::Err {
            error,
            consumed,
            committed,
        } => Reply::Err {
            error,
            consumed,
            committed,
        },
    }
}

#[cfg(test)]
mod tests;
