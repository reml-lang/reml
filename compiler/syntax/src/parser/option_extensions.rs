//! Reads parser extensions from the value for the relevant namespace, independently of the rest of RunConfig and parser state.
use crate::lexer::IdentifierProfile;
use reml_text_core::locale::LocaleId;
use serde_json::Value;
pub(super) fn canonical_syntax_profile(extension: Option<&Value>) -> Option<String> {
    extension_string(extension, "profile")
        .filter(|value| *value != "default")
        .map(str::to_string)
}
pub(super) fn identifier_profile(extension: Option<&Value>) -> IdentifierProfile {
    extension_string(extension, "identifier_profile")
        .and_then(|text| text.parse::<IdentifierProfile>().ok())
        .unwrap_or_default()
}
pub(super) fn identifier_locale(extension: Option<&Value>) -> Option<LocaleId> {
    extension_string(extension, "identifier_locale").and_then(|text| LocaleId::parse(text).ok())
}
fn extension_string<'a>(extension: Option<&'a Value>, key: &str) -> Option<&'a str> {
    extension
        .and_then(|value| value.as_object())
        .and_then(|map| map.get(key))
        .and_then(|value| value.as_str())
}

#[cfg(test)]
#[path = "option_extensions_tests.rs"]
mod tests;
