use reml_runtime::text::{
    self, to_casefold, to_lower, to_upper, width_map_with_stats, LocaleId, Scalar, Str,
    String as TextString, WidthMode,
};

#[test]
fn turkish_locale_converts_identifiers() {
    let locale = LocaleId::parse("tr-TR").expect("locale");
    let input = TextString::from_slice("identifier iıIİ");
    let upper = to_upper(input, &locale).expect("upper");
    assert_eq!(upper.as_str(), "İDENTİFİER İIIİ");

    let lowered = to_lower(TextString::from_slice("IDENTIFIER Iİ"), &locale).expect("lower");
    assert_eq!(lowered.as_str(), "ıdentıfıer ıi");
}

#[test]
fn unsupported_locale_is_rejected() {
    let locale = LocaleId::parse("az-Latn").expect("locale");
    let err = to_upper(TextString::from_slice("test"), &locale).unwrap_err();
    assert_eq!(err.kind(), text::UnicodeErrorKind::UnsupportedLocale);
    assert!(
        err.message().contains("planned") || err.message().contains("partial"),
        "エラーメッセージにサポート状況が含まれていません: {}",
        err.message()
    );
}

#[test]
fn width_map_updates_stats_and_transforms_text() {
    let src = Str::from("ﾊﾝｶｸ ｶﾀｶﾅ");
    let (wide, stats) = width_map_with_stats(&src, WidthMode::Wide);
    assert_eq!(wide.as_str(), "ハンカク　カタカナ");
    assert!(stats.corrected_width >= stats.original_width);
    assert!(stats.corrections_applied >= 1);

    let (narrow, _) = width_map_with_stats(&Str::from(wide.as_str()), WidthMode::Narrow);
    assert_eq!(narrow.as_str(), "ﾊﾝｶｸ ｶﾀｶﾅ");
}

#[test]
fn casefold_maps_sharp_s() {
    let folded = to_casefold(TextString::from_slice("Straße")).expect("casefold");
    assert_eq!(folded.as_str(), "strasse");
}

#[test]
fn casefold_matches_unicode_default_full_mappings() {
    let fixture = include_str!("../../tests/data/unicode/UCD/CaseFolding-17.0.0.txt");
    assert!(fixture.starts_with("# CaseFolding-17.0.0.txt"));
    let parse_scalar = |code: &str| char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap();
    let mut checked = 0;
    for line in fixture.lines() {
        let mut fields = line.split('#').next().unwrap().split(';').map(str::trim);
        let source = fields.next().unwrap();
        if !matches!(fields.next(), Some("C" | "F")) {
            continue;
        }
        let expected: String = fields
            .next()
            .unwrap()
            .split_whitespace()
            .map(parse_scalar)
            .collect();
        let value = parse_scalar(source).to_string();
        let actual = to_casefold(TextString::from_slice(&value)).expect("casefold");
        assert_eq!(actual.as_str(), expected, "U+{source}");
        checked += 1;
    }
    assert_eq!(checked, 1585);
    let turkic = to_casefold(TextString::from_slice("Iİıi")).expect("casefold");
    assert_eq!(turkic.as_str(), "ii\u{0307}ıi");
}

#[test]
fn scalar_from_u32_roundtrips() {
    let scalar = Scalar::from_u32(0x1F642).expect("scalar");
    assert_eq!(scalar.as_u32(), 0x1F642);
    assert_eq!(scalar.to_string().as_str(), "🙂");
}
