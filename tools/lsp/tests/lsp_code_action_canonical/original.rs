//! Reference implementation for canonical compatibility candidates.
use super::super::positions::lsp_position_to_byte_offset;
use super::*;
use reml_syntax::diagnostic::DiagnosticFixIt;
pub(super) fn build_canonical_compatibility_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    if diagnostic.get("code").and_then(Value::as_str)
        != Some("language.canonical.compatibility_spelling")
    {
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
    let position = |endpoint: &str| {
        let position = range.get(endpoint)?;
        let line = u32::try_from(position.get("line")?.as_u64()?).ok()?;
        let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
        lsp_position_to_byte_offset(&document.text, line, character)
    };
    let Some((start, end)) = position("start").zip(position("end")) else {
        return Vec::new();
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
    let profile = crate::lsp::canonical_profile().profile();
    let spelling = canonical
        .get("spelling")
        .and_then(Value::as_str)
        .unwrap_or("compatibility spelling");
    vec![json!({
        "title": format!("Replace `{spelling}` with canonical `{replacement}`"),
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
    })]
}
