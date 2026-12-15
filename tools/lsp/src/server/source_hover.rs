//! Displays canonical terms under the cursor, with separate position, registry lookup, and formatting logic.
use super::positions::{byte_offset_to_lsp_character, lsp_position_to_byte_offset};
use crate::canonical_profile::CanonicalProfileAdapter;
use reml_contracts::canonical_language_profile::{
    CanonicalEntry, CanonicalLanguageProfile, SemanticRole,
};
use serde_json::{json, Value};

#[cfg(test)]
pub(super) fn build_canonical_profile_hover(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    build_resolved_canonical_profile_hover(source, line, character, |_, _, _| Some(true))
}

pub(super) fn build_resolved_canonical_profile_hover(
    source: &str,
    line: u32,
    character: u32,
    inspect_primitive: impl FnOnce(usize, usize, &str) -> Option<bool>,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let (start, end, spelling) = canonical_spelling_range(source, offset)?;
    let adapter = crate::lsp::canonical_profile();
    let profile = adapter.profile();
    let (entry, compatibility_id) = canonical_spelling_entry(adapter, profile, spelling)?;
    let can_replace = if entry.role == SemanticRole::BuiltinTypeName {
        inspect_primitive(start, end, spelling)?
    } else {
        true
    };
    let compatibility = compatibility_id
        .map(|id| {
            if can_replace {
                format!("\n\nCompatibility entry: `{id}`; use the canonical spelling.")
            } else {
                format!("\n\n互換登録 `{id}`。このスコープで正準表記は別の宣言を指します。")
            }
        })
        .unwrap_or_default();
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!(
                "Canonical `{}` (`{:?}`)\n\nProfile: `{}` version `{}`{}",
                entry.canonical_spelling,
                entry.role,
                profile.profile_id,
                profile.version,
                compatibility,
            )
        },
        "range": {
            "start": {"line": line, "character": byte_offset_to_lsp_character(source, line, start)?},
            "end": {"line": line, "character": byte_offset_to_lsp_character(source, line, end)?}
        }
    }))
}

fn canonical_spelling_range(source: &str, offset: usize) -> Option<(usize, usize, &str)> {
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    let mut end = offset.min(bytes.len());
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let spelling = source.get(start..end)?;
    if spelling.is_empty() {
        return None;
    }
    Some((start, end, spelling))
}

fn canonical_spelling_entry(
    adapter: CanonicalProfileAdapter,
    profile: &'static CanonicalLanguageProfile,
    spelling: &str,
) -> Option<(&'static CanonicalEntry, Option<&'static str>)> {
    profile
        .entries
        .iter()
        .find(|entry| entry.canonical_spelling == spelling)
        .map(|entry| (entry, None))
        .or_else(|| {
            let alias = profile
                .aliases
                .iter()
                .find(|alias| alias.spelling == spelling)?;
            let entry = alias
                .redirect_id
                .as_deref()
                .and_then(|id| adapter.canonical_entry(id))?;
            Some((entry, Some(alias.id.as_str())))
        })
}
