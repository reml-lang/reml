//! Attaches normalized documentation to the same Parser ID through the registry.
use super::{ParseMetaRegistry, Parser, ParserId};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(parser: Parser<T>, doc: String) -> Parser<T> {
    Parser::with_id(parser.id, move |state| {
        let result = parser.parse(state);
        state.update_meta_doc(parser.id, doc.clone());
        result
    })
}

#[inline]
pub(super) fn update(registry: &mut ParseMetaRegistry, id: ParserId, doc: String) {
    registry.update_doc(id, doc);
}

#[cfg(test)]
mod tests;
