use reml_runtime::text::collect_text_audit_metadata_for_tests;
use reml_runtime::unicode::{
    eq_bytes, eq_codepoint, find, is_normalized, log_grapheme_stats, normalize, prepare_identifier,
    segment_graphemes, to_casefold, NormalizationForm, Scalar, Str, String as TextString,
    TextPattern,
};

#[test]
fn unicode_module_reexports_canonical_apis() {
    let folded = to_casefold(TextString::from_slice("Straße")).expect("casefold");
    assert_eq!(folded.as_str(), "strasse");

    let scalar = Scalar::from_u32(0x41).expect("scalar");
    assert_eq!(scalar.to_string().as_str(), "A");

    assert!(eq_bytes(&Str::from("reml"), &Str::from("reml")));
    assert!(eq_codepoint(&Str::from("🙂"), &Str::from("🙂")));
}

#[test]
fn unicode_module_keeps_normalization_contract() {
    let decomposed = TextString::from_slice("Cafe\u{301}");
    let normalized = normalize(decomposed, NormalizationForm::Nfc).expect("normalize nfc");
    assert_eq!(normalized.as_str(), "Café");
    assert!(is_normalized(
        &Str::from(normalized.as_str()),
        NormalizationForm::Nfc
    ));
    assert!(!is_normalized(
        &Str::from("Cafe\u{301}"),
        NormalizationForm::Nfc
    ));
}

#[test]
fn unicode_module_matches_grapheme_nfc_representative() {
    let sample = Str::from("e\u{301}");

    let normalized = normalize(
        TextString::from_slice(sample.as_str()),
        NormalizationForm::Nfc,
    )
    .expect("normalize representative sample");
    assert_eq!(normalized.as_str(), "é");

    let prepared = prepare_identifier(&Str::from("reml")).expect("prepare identifier");
    assert_eq!(prepared.as_str(), "reml");

    let pattern =
        TextPattern::GraphemeSeq(segment_graphemes(&Str::from("e\u{301}")).expect("owned pattern"));
    assert_eq!(find(&sample, &pattern), Some(0));

    let graphemes = segment_graphemes(&sample).expect("segment graphemes");
    assert_eq!(graphemes.total_display_width(), 1);

    let stats = log_grapheme_stats(&sample).expect("log grapheme stats");
    assert_eq!(stats.grapheme_count, 1);
    assert_eq!(stats.total_display_width, 1);
    assert!(!stats.unicode_version.is_empty());

    let metadata = collect_text_audit_metadata_for_tests().expect("audit metadata");
    let grapheme_stats = metadata
        .get("text.grapheme_stats")
        .and_then(|value| value.as_object())
        .expect("text.grapheme_stats metadata should exist");
    assert_eq!(grapheme_stats.get("length"), Some(&serde_json::json!(1)));
    assert_eq!(
        grapheme_stats.get("total_display_width"),
        Some(&serde_json::json!(1))
    );
    assert!(metadata.contains_key("text.utf8.range"));
}
