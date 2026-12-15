//! Independent copy of the original identifier model.
use super::super::*;
fn before_is_ident_start(ch: char, profile: IdentifierProfile) -> bool {
    match profile {
        IdentifierProfile::Unicode => ch == '_' || is_xid_start(ch),
        IdentifierProfile::AsciiCompat => ch == '_' || ch.is_ascii_alphabetic(),
    }
}
fn before_is_ident_continue(ch: char, profile: IdentifierProfile) -> bool {
    match profile {
        IdentifierProfile::Unicode => {
            ch == '_'
                || is_xid_continue(ch)
                || matches!(ch, '\u{200D}' | '\u{FE0F}')
                || before_is_extended_pictographic(ch)
                || before_is_emoji_component(ch)
        }
        IdentifierProfile::AsciiCompat => ch == '_' || ch.is_ascii_alphanumeric(),
    }
}
fn before_is_extended_pictographic(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    EXTENDED_PICTOGRAPHIC_RE.is_match(s)
}
fn before_is_emoji_component(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    EMOJI_COMPONENT_RE.is_match(s)
}
fn before_is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' // ARABIC LETTER MARK
            | '\u{200E}' // LRM
            | '\u{200F}' // RLM
            | '\u{202A}'..='\u{202E}' // LRE/RLE/PDF/LRO/RLO
            | '\u{2066}'..='\u{2069}' // LRI/RLI/FSI/PDI
    )
}
fn before_is_nfc_char(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    matches!(is_nfc_quick(s.chars()), IsNormalized::Yes)
}
impl IdentifierProfile {
    fn before_from_run_config(cfg: &RunConfig) -> Self {
        cfg.extensions
            .get("lex")
            .and_then(|ext| ext.get("identifier_profile"))
            .and_then(|value| value.as_str())
            .map(|label| match label {
                "ascii-compat" => IdentifierProfile::AsciiCompat,
                _ => IdentifierProfile::Unicode,
            })
            .unwrap_or(IdentifierProfile::Unicode)
    }
    fn before_validate_char(&self, ch: char) -> Result<(), &'static str> {
        if before_is_bidi_control(ch) {
            return Err("識別子に Bidi 制御文字は使用できません");
        }
        if !before_is_nfc_char(ch) {
            return Err("識別子は NFC 正規化されている必要があります");
        }
        Ok(())
    }
}
#[test]
fn identifier_classification_matches_original_for_all_unicode_scalars_in_both_profiles() {
    let mut count = 0;
    for raw in 0..=0x10ffff {
        let Some(ch) = char::from_u32(raw) else {
            continue;
        };
        count += 1;
        assert_eq!(
            before_is_extended_pictographic(ch),
            is_extended_pictographic(ch),
            "emoji-{raw}"
        );
        assert_eq!(
            before_is_emoji_component(ch),
            is_emoji_component(ch),
            "component-{raw}"
        );
        assert_eq!(
            before_is_bidi_control(ch),
            is_bidi_control(ch),
            "bidi-{raw}"
        );
        assert_eq!(before_is_nfc_char(ch), is_nfc_char(ch), "nfc-{raw}");
        for profile in [IdentifierProfile::Unicode, IdentifierProfile::AsciiCompat] {
            assert_eq!(
                before_is_ident_start(ch, profile),
                is_ident_start(ch, profile),
                "start-{raw}"
            );
            assert_eq!(
                before_is_ident_continue(ch, profile),
                is_ident_continue(ch, profile),
                "continue-{raw}"
            );
            assert_eq!(
                profile.before_validate_char(ch),
                profile.validate_char(ch),
                "validate-{raw}"
            );
        }
    }
    assert_eq!(count, 1_112_064);
}
#[test]
fn lex_config_selects_ascii_only_for_exact_label_and_preserves_other_settings() {
    let values = [
        Value::Null,
        json!(false),
        json!(true),
        json!(0),
        json!(-1),
        json!([]),
        json!({}),
        json!("ascii-compat"),
        json!("ASCII-compat"),
        json!("unicode"),
        json!(""),
        json!("ascii-compat\0"),
        json!("ascii-compat "),
        json!("β"),
        json!("\0"),
        json!("AsciiCompat"),
    ];
    let mut count = 0;
    for bits in 0..16 {
        for label in &values {
            for shape in 0..3 {
                let mut cfg = RunConfig {
                    packrat: bits & 1 != 0,
                    profile: bits & 2 != 0,
                    left_recursion: if bits & 8 == 0 {
                        LeftRecursionStrategy::Auto
                    } else {
                        LeftRecursionStrategy::Off
                    },
                    ..RunConfig::default()
                };
                cfg.extensions.insert(
                    "parse".into(),
                    json!({"cst":bits&4!=0,"profile_output":""})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                cfg.extensions.insert(
                    "spare".into(),
                    json!({"label":"ascii-compat","unicode":label})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                if shape != 0 {
                    let mut lex = Map::new();
                    lex.insert("spare".into(), json!(["β", null]));
                    if shape == 2 {
                        lex.insert("identifier_profile".into(), label.clone());
                    }
                    cfg.extensions.insert("lex".into(), lex);
                }
                let before = cfg.clone();
                let old = IdentifierProfile::before_from_run_config(&cfg);
                let current = IdentifierProfile::from_run_config(&cfg);
                assert_eq!(old, current);
                let expected = if shape == 2 && label.as_str() == Some("ascii-compat") {
                    IdentifierProfile::AsciiCompat
                } else {
                    IdentifierProfile::Unicode
                };
                assert_eq!(current, expected);
                let state = ParseState::new("β_", cfg.clone());
                assert_eq!(state.identifier_profile(), expected);
                assert_eq!(cfg, before);
                count += 1;
            }
        }
    }
    assert_eq!(count, 768);
}
#[test]
fn public_identifier_checks_preserve_bidi_priority_normalization_emoji_and_ascii_rules() {
    for ch in [
        '\u{061c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}',
        '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ] {
        for profile in [IdentifierProfile::Unicode, IdentifierProfile::AsciiCompat] {
            assert_eq!(
                profile.validate_char(ch),
                Err("識別子に Bidi 制御文字は使用できません")
            );
        }
    }
    for profile in [IdentifierProfile::Unicode, IdentifierProfile::AsciiCompat] {
        assert_eq!(
            profile.validate_char('\u{212b}'),
            Err("識別子は NFC 正規化されている必要があります")
        );
        assert_eq!(profile.validate_char('Å'), Ok(()));
        assert!(is_ident_start('_', profile));
        assert!(is_ident_continue('_', profile));
        assert!(!is_ident_start('0', profile));
        assert!(is_ident_continue('0', profile));
        assert!(!is_ident_start('\0', profile));
    }
    assert!(is_ident_start('β', IdentifierProfile::Unicode));
    assert!(!is_ident_start('β', IdentifierProfile::AsciiCompat));
    assert!(is_ident_continue('\u{200d}', IdentifierProfile::Unicode));
    assert!(is_ident_continue('\u{fe0f}', IdentifierProfile::Unicode));
    assert!(is_ident_continue('👩', IdentifierProfile::Unicode));
    assert!(!is_ident_continue('👩', IdentifierProfile::AsciiCompat));
    assert!(
        std::any::type_name::<IdentifierProfile>().contains("parse::combinator::IdentifierProfile")
    );
    assert_eq!(std::mem::size_of::<IdentifierProfile>(), 1);
}
