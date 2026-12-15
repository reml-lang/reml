//! Delegates whitespace under the same parser ID and replaces and restores only the whitespace field.
use super::Parser;

pub(super) fn build<T>(term: Parser<T>, space: Parser<()>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::with_id(term.id, move |state| {
        let previous = install(&mut state.space, &space);
        let result = term.parse(state);
        restore(&mut state.space, previous);
        result
    })
}

fn install(slot: &mut Option<Parser<()>>, space: &Parser<()>) -> Option<Parser<()>> {
    let previous = slot.clone();
    *slot = Some(space.clone());
    previous
}

fn restore(slot: &mut Option<Parser<()>>, previous: Option<Parser<()>>) {
    *slot = previous;
}

#[cfg(test)]
mod tests;
