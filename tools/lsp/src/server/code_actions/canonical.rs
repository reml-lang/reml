//! Suggests a canonical spelling when the parser verifies that its FixIt is safe.
use super::super::code_action_edits::{
    convert_to_lsp_diagnostic_for_action, diagnostic_lsp_range, validated_fixit_workspace_edit,
};
use super::super::positions::lsp_position_to_byte_offset;
use crate::{diagnostic::DiagnosticFixIt, lsp::session::OpenDocument, Span};
use serde_json::{json, Value};

pub(in super::super) fn build_canonical_compatibility_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if !matches!(
        diagnostic.get("code").and_then(Value::as_str),
        Some(
            "language.canonical.compatibility_spelling"
                | "language.path.legacy_anchor"
                | "language.path.legacy_module_anchor"
                | "language.path.legacy_type_owner_separator"
        )
    ) {
        return Vec::new();
    }
    let Some(canonical) = diagnostic.pointer("/extensions/canonicalSyntax") else {
        return Vec::new();
    };
    if canonical.get("fixitSafe").and_then(Value::as_bool) != Some(true) {
        return Vec::new();
    }
    let Some(replacement) = canonical
        .get("canonicalReplacement")
        .and_then(Value::as_str)
    else {
        return Vec::new();
    };
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let Some(fixit) = compatibility_fixit_from_range(document, &range, replacement) else {
        return Vec::new();
    };
    let Some(edit) =
        validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)
    else {
        return Vec::new();
    };
    let profile = crate::lsp::canonical_profile().profile();
    let spelling = canonical
        .get("spelling")
        .and_then(Value::as_str)
        .unwrap_or("compatibility spelling");
    vec![compatibility_action_value(
        document,
        diagnostic,
        canonical,
        replacement,
        spelling,
        profile,
        &edit,
    )]
}

fn compatibility_fixit_from_range(
    document: &OpenDocument,
    range: &Value,
    replacement: &str,
) -> Option<DiagnosticFixIt> {
    let position = |endpoint: &str| {
        let position = range.get(endpoint)?;
        let line = u32::try_from(position.get("line")?.as_u64()?).ok()?;
        let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
        lsp_position_to_byte_offset(&document.text, line, character)
    };
    let (start, end) = position("start").zip(position("end"))?;
    let start = u32::try_from(start).ok()?;
    let end = u32::try_from(end).ok()?;
    Some(DiagnosticFixIt::replace(Span::new(start, end), replacement))
}

fn compatibility_action_value(
    document: &OpenDocument,
    diagnostic: &Value,
    canonical: &Value,
    replacement: &str,
    spelling: &str,
    profile: &reml_contracts::canonical_language_profile::CanonicalLanguageProfile,
    edit: &Value,
) -> Value {
    let title = if replacement.is_empty() {
        format!("`{spelling}` を削除")
    } else {
        format!("Replace `{spelling}` with canonical `{replacement}`")
    };
    json!({
        "title": title,
        "kind": "quickfix.reml.canonical",
        "isPreferred": true,
        "diagnostics": [convert_to_lsp_diagnostic_for_action(diagnostic)],
        "edit": edit,
        "data": {
            "profileId": profile.profile_id,
            "profileVersion": profile.version,
            "compatibilityEntryId": canonical.get("compatibilityEntryId"),
            "canonicalEntryId": canonical.get("canonicalEntryId"),
            "documentVersion": document.version,
        }
    })
}
