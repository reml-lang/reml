//! 開いている文書からコードアクションの候補を組み立てる。
#[path = "code_actions/alias.rs"]
mod alias;
#[path = "code_actions/assertion_migration.rs"]
mod assertion_migration;
#[path = "code_actions/canonical.rs"]
mod canonical;
#[path = "code_actions/expected.rs"]
mod expected;
#[path = "code_actions/trait_items.rs"]
mod trait_items;
pub(super) use alias::build_use_conflict_alias_code_actions;
pub(super) use canonical::build_canonical_compatibility_code_actions;
pub(super) use expected::build_expected_token_code_actions;
pub(super) use trait_items::build_missing_trait_item_code_actions;

use super::code_action_edits::{
    build_single_text_workspace_edit, diagnostic_intersects_lsp_range, lsp_ranges_intersect,
    validated_fixit_workspace_edit,
};
use super::diagnostics::parser_diagnostics_json;
use super::formatting::{format_document_text, full_document_range};
use super::positions::byte_span_to_lsp_range;
use super::project::ProjectContext;
use super::COMMAND_FORMAT_DOCUMENT;
use crate::lsp::{
    protocol::JsonRpcResponse,
    session::{CodeActionParams, DocumentStore, OpenDocument, Range},
};
use crate::parser::ast::Module;
use crate::typeck::{TypecheckConfig, TypecheckDriver};
use crate::{
    diagnostic::DiagnosticFixIt,
    parser::{CompatibilitySyntaxOccurrence, ParseResult},
};
use reml_contracts::canonical_language_profile::SemanticRole;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Builds the `textDocument/codeAction` response.
pub(super) fn build_code_action_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    project: &ProjectContext,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<CodeActionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };

    let mut actions = Vec::new();
    let parsed = document.parse();
    if parsed.syntax_cutoff().is_none() {
        let formatted = format_document_text(&document.text);
        if formatted != document.text {
            append_formatting_code_actions(document, &params, formatted, &mut actions);
        }
    }

    if parsed.syntax_accepted() {
        append_primitive_type_actions(
            document,
            documents,
            project,
            &parsed,
            params.range,
            &mut actions,
        );
    }
    let diagnostics = parser_diagnostics_json(document, parsed.diagnostics);
    append_diagnostic_code_actions(document, params.range, diagnostics, &mut actions);
    if let Some(module) = parsed.value.as_ref() {
        append_typecheck_code_actions(document, &params, module, &mut actions);
    }
    actions.truncate(20);
    JsonRpcResponse::success(id, json!(actions))
}

fn append_primitive_type_actions(
    document: &OpenDocument,
    documents: &DocumentStore,
    project: &ProjectContext,
    parsed: &ParseResult<Module>,
    range: Range,
    output: &mut Vec<Value>,
) {
    let candidates = parsed.compatibility_syntax.iter().filter(|candidate| {
        byte_span_to_lsp_range(&document.text, candidate.span)
            .is_some_and(|candidate_range| lsp_ranges_intersect(&candidate_range, range))
    });
    for (candidate, canonical) in
        resolved_primitive_replacements(document, documents, project, parsed, candidates)
    {
        let fix = DiagnosticFixIt::replace(candidate.span, canonical);
        if let Some(edit) =
            validated_fixit_workspace_edit(document, &document.uri, document.version, &fix)
        {
            output.push(json!({
                "title": format!("`{}` を正準の型名 `{canonical}` に変更", candidate.spelling),
                "kind": "quickfix.reml.canonical",
                "edit": edit,
            }));
        }
    }
}

pub(super) fn resolved_primitive_replacements<'a>(
    document: &OpenDocument,
    documents: &DocumentStore,
    project: &ProjectContext,
    parsed: &ParseResult<Module>,
    candidates: impl Iterator<Item = &'a CompatibilitySyntaxOccurrence>,
) -> Vec<(&'a CompatibilitySyntaxOccurrence, &'static str)> {
    let mut candidates = candidates
        .filter(|candidate| candidate.role == SemanticRole::BuiltinTypeName)
        .peekable();
    let Some(first) = candidates.peek() else {
        return Vec::new();
    };
    let Some(symbols) = project.inspect_local_symbols(
        documents,
        &document.uri,
        parsed,
        &document.text,
        &first.spelling,
    ) else {
        return Vec::new();
    };
    candidates
        .filter_map(|candidate| {
            let mut references = symbols
                .primitive_references
                .iter()
                .filter(|reference| reference.span == candidate.span);
            let reference = references.next()?;
            (reference.can_replace && references.next().is_none())
                .then_some((candidate, reference.canonical))
        })
        .collect()
}

fn append_formatting_code_actions(
    document: &OpenDocument,
    params: &CodeActionParams,
    formatted: String,
    actions: &mut Vec<Value>,
) {
    let command_arguments = json!([{
        "textDocument": { "uri": params.text_document.uri.clone() }
    }]);
    actions.push(json!({
        "title": "Format document",
        "kind": "source.fixAll.reml.formatting",
        "edit": build_single_text_workspace_edit(
            &params.text_document.uri,
            full_document_range(&document.text),
            formatted,
        )
    }));
    actions.push(json!({
        "title": "Format document via command",
        "kind": "source.fixAll.reml.formatting.command",
        "command": {
            "title": "Format document",
            "command": COMMAND_FORMAT_DOCUMENT,
            "arguments": command_arguments
        }
    }));
}

fn append_diagnostic_code_actions(
    document: &OpenDocument,
    requested_range: Range,
    diagnostics: Vec<Value>,
    actions: &mut Vec<Value>,
) {
    let mut insertions = BTreeMap::<u32, String>::new();
    for diagnostic in &diagnostics {
        if let Some((offset, text)) = syntax_insertion(diagnostic) {
            insertions.entry(offset).or_default().push_str(text);
        }
    }
    for diagnostic in diagnostics {
        if let Some((offset, _)) = syntax_insertion(&diagnostic) {
            if let Some(text) = insertions.remove(&offset) {
                actions.extend(expected::build_delimiter_code_action(
                    document,
                    requested_range,
                    offset,
                    text,
                ));
            }
            continue;
        }
        if !diagnostic_intersects_lsp_range(&diagnostic, requested_range) {
            continue;
        }
        actions.extend(build_canonical_compatibility_code_actions(
            document,
            &diagnostic,
        ));
        actions.extend(build_use_conflict_alias_code_actions(document, &diagnostic));
        if diagnostic.get("code").and_then(Value::as_str) != Some("parser.syntax.expected_tokens") {
            actions.extend(build_expected_token_code_actions(document, &diagnostic));
        }
    }
}

fn syntax_insertion(diagnostic: &Value) -> Option<(u32, &str)> {
    let insertion = diagnostic.pointer("/extensions/syntax_insertion")?;
    let offset = u32::try_from(insertion.pointer("/span/start")?.as_u64()?).ok()?;
    Some((offset, insertion.get("text")?.as_str()?))
}

fn append_typecheck_code_actions(
    document: &OpenDocument,
    params: &CodeActionParams,
    module: &Module,
    actions: &mut Vec<Value>,
) {
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    actions.extend(super::propagation::actions(document, params.range, &report));
    actions.extend(build_missing_trait_item_code_actions(
        document,
        module,
        &report,
        params.range,
    ));
    actions.extend(assertion_migration::actions(
        document,
        &report,
        params.range,
    ));
}
