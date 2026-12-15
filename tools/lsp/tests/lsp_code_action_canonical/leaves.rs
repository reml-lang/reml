//! Reference implementation for canonical compatibility candidates.
use super::super::positions::lsp_position_to_byte_offset;
use super::*;
use reml_syntax::diagnostic::DiagnosticFixIt;
pub(super) fn compatibility_fixit_from_range(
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

pub(super) fn compatibility_action_value(
    document: &OpenDocument,
    diagnostic: &Value,
    canonical: &Value,
    replacement: &str,
    spelling: &str,
    profile: &reml_contracts::canonical_language_profile::CanonicalLanguageProfile,
    edit: &Value,
) -> Value {
    json!({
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
    })
}
