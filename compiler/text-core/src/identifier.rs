//! Validates Unicode normalization and control characters in identifiers.
//!
//! Requires XID and NFC, rejects emoji and bidirectional controls, and checks joiner context.
//! When a locale is supplied, checks that it supports case conversion.

use crate::is_bidi_control;
use icu_properties::{
    props::{Emoji, JoiningType},
    CodePointMapData, CodePointSetData,
};
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::is_nfc;
use unicode_segmentation::UnicodeSegmentation;

use super::{
    locale::{ensure_locale_supported, LocaleId, LocaleScope},
    UnicodeError, UnicodeErrorKind, UnicodeResult,
};

const ZWJ: char = '\u{200D}';
const VIRAMA_COMBINING_CLASS: u8 = 9;

/// 検査対象のバイト列を変更せず、規則に違反する位置を返す。
pub fn validate_identifier(value: &str, locale: Option<&LocaleId>) -> UnicodeResult<()> {
    if let Some(locale) = locale {
        ensure_locale_supported(locale, LocaleScope::Case)?;
    }
    if value.is_empty() {
        return Err(
            UnicodeError::new(UnicodeErrorKind::InvalidIdentifier, "識別子が空です").with_offset(0),
        );
    }
    let emoji = CodePointSetData::new::<Emoji>();
    for (offset, ch) in value.char_indices().filter(|(_, ch)| !ch.is_ascii()) {
        let message = if is_bidi_control(ch) {
            "識別子には双方向表示制御文字を使用できません"
        } else if emoji.contains(ch) || matches!(ch, '\u{FE0F}' | '\u{20E3}') {
            "識別子には絵文字を使用できません"
        } else {
            continue;
        };
        return Err(UnicodeError::new(
            UnicodeErrorKind::InvalidIdentifier,
            format!("{message} (U+{:04X})", ch as u32),
        )
        .with_offset(offset));
    }
    if let Some(offset) = isolated_joiner_offset(value) {
        return Err(UnicodeError::new(
            UnicodeErrorKind::InvalidIdentifier,
            "identifier contains isolated zero width joiner U+200D",
        )
        .with_offset(offset));
    }
    for (offset, ch) in value.char_indices() {
        let valid = if offset == 0 {
            ch == '_' || unicode_ident::is_xid_start(ch)
        } else {
            ch == ZWJ || unicode_ident::is_xid_continue(ch)
        };
        if !valid {
            return Err(UnicodeError::new(
                UnicodeErrorKind::InvalidIdentifier,
                format!("識別子のこの位置には U+{:04X} を使用できません", ch as u32),
            )
            .with_offset(offset));
        }
    }
    if !is_nfc(value) {
        return Err(UnicodeError::new(
            UnicodeErrorKind::InvalidIdentifier,
            "identifier must be NFC normalized",
        )
        .with_phase("lex"));
    }
    Ok(())
}

fn isolated_joiner_offset(value: &str) -> Option<usize> {
    if !value.contains(ZWJ) {
        return None;
    }
    let joining = CodePointMapData::<JoiningType>::new();
    for (start, grapheme) in value.grapheme_indices(true) {
        for (index, _) in grapheme.match_indices(ZWJ) {
            let after = index + ZWJ.len_utf8();
            // 書記素境界はヴィラーマの後に続く子音を同じクラスタに保持する。
            if grapheme[..index]
                .ends_with(|ch| canonical_combining_class(ch) == VIRAMA_COMBINING_CLASS)
                && grapheme[after..].starts_with(char::is_alphabetic)
            {
                continue;
            }
            // Joining scripts can span grapheme boundaries. Transparent marks do not join.
            let offset = start + index;
            let left = value[..offset]
                .chars()
                .rev()
                .map(|ch| joining.get(ch))
                .find(|kind| *kind != JoiningType::Transparent);
            let right = value[start + after..]
                .chars()
                .map(|ch| joining.get(ch))
                .find(|kind| *kind != JoiningType::Transparent);
            if !matches!(
                left,
                Some(JoiningType::LeftJoining | JoiningType::DualJoining)
            ) || !matches!(
                right,
                Some(JoiningType::RightJoining | JoiningType::DualJoining)
            ) {
                return Some(offset);
            }
        }
    }
    None
}
