//! Tests identifier profile selection and character validation.
use super::super::*;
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
                let current = IdentifierProfile::from_run_config(&cfg);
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
