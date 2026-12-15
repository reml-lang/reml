//! Builds named rules and manages nested metadata using only the relevant fields.
use super::{parser_id_from_name, ParseMetaRegistry, Parser, ParserId, ParserMetaKind};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    name: String,
    parser: Parser<T>,
) -> Parser<T> {
    let id = parser_id_from_name(&name);
    Parser::with_id(id, move |state| {
        register(&mut state.meta_registry, id, name.clone());
        state.enter_rule_meta(id);
        let reply = parser.parse(state);
        state.exit_rule_meta(id);
        reply
    })
}

#[inline]
fn register(registry: &mut ParseMetaRegistry, id: ParserId, name: String) {
    registry.register(id, ParserMetaKind::Rule, name, None);
}

#[inline]
pub(super) fn enter(registry: &mut ParseMetaRegistry, stack: &mut Vec<ParserId>, id: ParserId) {
    if let Some(parent) = stack.last().copied() {
        if parent != id {
            registry.add_child(parent, id);
        }
    }
    stack.push(id);
}

#[inline]
pub(super) fn exit(stack: &mut Vec<ParserId>, id: ParserId) {
    if let Some(last) = stack.pop() {
        if last != id {
            stack.push(last);
            if let Some(pos) = stack.iter().rposition(|entry| *entry == id) {
                stack.remove(pos);
            }
        }
    }
}

#[cfg(test)]
mod tests;
