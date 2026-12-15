//! 同名の導入に対して、参照先を保つ別名を提案する。
use super::super::code_action_edits::{
    convert_to_lsp_diagnostic_for_action, diagnostic_lsp_range, validated_fixit_workspace_edit,
};
use super::super::imports::{source_imports, standard_api_id_for_path};
use super::super::positions::lsp_position_to_byte_offset;
use super::super::symbol_lookup::scan_identifier_words;
use crate::{
    diagnostic::DiagnosticFixIt,
    lsp::session::OpenDocument,
    parser::path_syntax::{ModulePathAnchorSyntax, PathSyntaxNode},
    Span,
};
use serde_json::{json, Value};

pub(in super::super) fn build_use_conflict_alias_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if diagnostic.get("code").and_then(Value::as_str) != Some("language.use.name_conflict") {
        return Vec::new();
    }
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let offset = |endpoint: &str| diagnostic_endpoint_offset(document, &range, endpoint);
    let Some((start, end)) = offset("start").zip(offset("end")) else {
        return Vec::new();
    };
    let parsed = document.parse();
    let Some(module) = parsed.value else {
        return Vec::new();
    };
    let Some(binding) = source_imports(&module).into_iter().find(|binding| {
        binding.local.span.start as usize == start && binding.local.span.end as usize == end
    }) else {
        return Vec::new();
    };
    let definition_name = binding.definition.name.as_str();
    let mut alias = format!("{definition_name}_item");
    let words = document
        .text
        .lines()
        .flat_map(scan_identifier_words)
        .map(|(_, word)| word)
        .collect::<std::collections::BTreeSet<_>>();
    choose_unused_import_alias(definition_name, &words, &mut alias);
    let replacement = if binding.has_alias {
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
    let canonical_path = binding.target;
    let builtin = parsed.path_syntax.iter().any(|node| matches!(node,
        PathSyntaxNode::ModulePath(path) if matches!(&path.anchor, ModulePathAnchorSyntax::Builtin)
            && path.span.start >= binding.declaration.span.start && path.span.end <= binding.declaration.span.end
    ));
    let std_api_id = builtin
        .then(|| standard_api_id_for_path(&canonical_path))
        .flatten();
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

fn diagnostic_endpoint_offset(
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

fn choose_unused_import_alias(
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
