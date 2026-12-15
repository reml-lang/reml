//! Compares static aliases with the reference implementation.
use super::super::positions::lsp_position_to_byte_offset;
use super::*;
use crate::lsp::session::OpenDocument;
use reml_syntax::parser::ast::UseTree;
pub(super) fn diagnostic_endpoint_offset(
    document: &OpenDocument,
    range: &Value,
    endpoint: &str,
) -> Option<usize> {
    let position = range.get(endpoint)?;
    lsp_position_to_byte_offset(
        &document.text,
        u32::try_from(position.get("line")?.as_u64()?).ok()?,
        u32::try_from(position.get("character")?.as_u64()?).ok()?,
    )
}

pub(super) fn import_binding_identity_at_range(
    tree: &UseTree,
    start: usize,
    end: usize,
) -> Option<(String, String, bool)> {
    match tree {
        UseTree::Item {
            path, item, alias, ..
        } => {
            let binding = alias.as_ref().unwrap_or(item);
            (binding.span.start as usize == start && binding.span.end as usize == end).then(|| {
                (
                    item.name.clone(),
                    path.render().trim_start_matches("::").to_string(),
                    alias.is_some(),
                )
            })
        }
        UseTree::StaticItems { path, items } => items
            .iter()
            .find_map(|item| static_import_item_identity_at_range(path, item, start, end)),
        _ => None,
    }
}

pub(super) fn static_import_item_identity_at_range(
    path: &crate::parser::ast::ModulePath,
    item: &crate::parser::ast::UseItem,
    start: usize,
    end: usize,
) -> Option<(String, String, bool)> {
    let definition = item.name.as_ref()?;
    let binding = item.alias.as_ref().unwrap_or(definition);
    (binding.span.start as usize == start && binding.span.end as usize == end).then(|| {
        (
            definition.name.clone(),
            path.render().trim_start_matches("::").to_string(),
            item.alias.is_some(),
        )
    })
}

pub(super) fn choose_unused_import_alias(
    definition_name: &str,
    words: &std::collections::BTreeSet<&str>,
    alias: &mut String,
) {
    let mut suffix = 2usize;
    while words.contains(alias.as_str()) {
        *alias = format!("{definition_name}_item{suffix}");
        suffix += 1;
    }
}
