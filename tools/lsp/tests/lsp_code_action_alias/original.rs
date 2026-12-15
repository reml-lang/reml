//! Reference implementation for static alias comparisons.
use super::super::positions::lsp_position_to_byte_offset;
use super::super::symbol_lookup::scan_identifier_words;
use super::*;
use crate::lsp::session::OpenDocument;
use reml_syntax::diagnostic::DiagnosticFixIt;
use reml_syntax::parser::ast::UseTree;
pub(super) fn build_use_conflict_alias_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if diagnostic.get("code").and_then(Value::as_str) != Some("language.use.name_conflict") {
        return Vec::new();
    }
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let offset = |endpoint: &str| {
        let position = range.get(endpoint)?;
        lsp_position_to_byte_offset(
            &document.text,
            u32::try_from(position.get("line")?.as_u64()?).ok()?,
            u32::try_from(position.get("character")?.as_u64()?).ok()?,
        )
    };
    let Some((start, end)) = offset("start").zip(offset("end")) else {
        return Vec::new();
    };
    let Some(module) = ParserDriver::parse(&document.text).value else {
        return Vec::new();
    };
    let Some((definition_name, owner, has_alias)) =
        module
            .uses
            .iter()
            .find_map(|declaration| match &declaration.tree {
                UseTree::Item {
                    path, item, alias, ..
                } => {
                    let binding = alias.as_ref().unwrap_or(item);
                    (binding.span.start as usize == start && binding.span.end as usize == end).then(
                        || {
                            (
                                item.name.clone(),
                                path.render().trim_start_matches("::").to_string(),
                                alias.is_some(),
                            )
                        },
                    )
                }
                UseTree::StaticItems { path, items } => items.iter().find_map(|item| {
                    let definition = item.name.as_ref()?;
                    let binding = item.alias.as_ref().unwrap_or(definition);
                    (binding.span.start as usize == start && binding.span.end as usize == end).then(
                        || {
                            (
                                definition.name.clone(),
                                path.render().trim_start_matches("::").to_string(),
                                item.alias.is_some(),
                            )
                        },
                    )
                }),
                _ => None,
            })
    else {
        return Vec::new();
    };
    let mut alias = format!("{definition_name}_item");
    let words = document
        .text
        .lines()
        .flat_map(scan_identifier_words)
        .map(|(_, word)| word)
        .collect::<std::collections::BTreeSet<_>>();
    let mut suffix = 2usize;
    while words.contains(alias.as_str()) {
        alias = format!("{definition_name}_item{suffix}");
        suffix += 1;
    }
    let replacement = if has_alias {
        alias.clone()
    } else {
        format!("{definition_name} as {alias}")
    };
    let Ok(start) = u32::try_from(start) else {
        return Vec::new();
    };
    let Ok(end) = u32::try_from(end) else {
        return Vec::new();
    };
    let fixit = DiagnosticFixIt::replace(Span::new(start, end), replacement);
    let Some(edit) =
        validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)
    else {
        return Vec::new();
    };
    let canonical_path = format!("{owner}.{definition_name}");
    let std_api_id = reml_contracts::stdlib_api::manifest()
        .entries
        .into_iter()
        .find(|entry| entry.source_path == canonical_path)
        .and_then(|entry| entry.id());
    let profile = crate::lsp::canonical_profile().profile();
    vec![json!({
        "title": format!("Import `{definition_name}` as `{alias}`"),
        "kind": "quickfix.reml.staticImportAlias",
        "isPreferred": true,
        "diagnostics": [convert_to_lsp_diagnostic_for_action(diagnostic)],
        "edit": edit,
        "data": {
            "definitionPath": canonical_path,
            "stdApiId": std_api_id,
            "documentVersion": document.version,
            "profileId": profile.profile_id,
            "profileVersion": profile.version
        }
    })]
}
