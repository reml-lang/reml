//! Identifier character classes and read-only lex configuration. The parent owns the canonical profile and the shared lazy regex.

use super::{
    is_bidi_control, is_emoji_component, is_extended_pictographic, is_nfc_char, is_xid_continue,
    is_xid_start, IdentifierProfile, Map, Value,
};

pub(super) fn is_ident_start(ch: char, profile: IdentifierProfile) -> bool {
    match profile {
        IdentifierProfile::Unicode => ch == '_' || is_xid_start(ch),
        IdentifierProfile::AsciiCompat => ch == '_' || ch.is_ascii_alphabetic(),
    }
}

pub(super) fn is_ident_continue(ch: char, profile: IdentifierProfile) -> bool {
    match profile {
        IdentifierProfile::Unicode => {
            ch == '_'
                || is_xid_continue(ch)
                || matches!(ch, '\u{200D}' | '\u{FE0F}')
                || is_extended_pictographic(ch)
                || is_emoji_component(ch)
        }
        IdentifierProfile::AsciiCompat => ch == '_' || ch.is_ascii_alphanumeric(),
    }
}

pub(super) fn from_extension(lex: Option<&Map<String, Value>>) -> IdentifierProfile {
    lex.and_then(|ext| ext.get("identifier_profile"))
        .and_then(|value| value.as_str())
        .map(|label| match label {
            "ascii-compat" => IdentifierProfile::AsciiCompat,
            _ => IdentifierProfile::Unicode,
        })
        .unwrap_or(IdentifierProfile::Unicode)
}

pub(super) fn validate_char(ch: char) -> Result<(), &'static str> {
    if is_bidi_control(ch) {
        return Err("識別子に Bidi 制御文字は使用できません");
    }
    if !is_nfc_char(ch) {
        return Err("識別子は NFC 正規化されている必要があります");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
