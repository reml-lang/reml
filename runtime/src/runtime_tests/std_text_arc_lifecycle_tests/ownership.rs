//! Tests text owner results, rejection behavior, and ownership.
use super::*;

pub(super) fn text_opaque_values_share_foreign_owners_and_release_on_last_drop() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let source = crate::text::Str::from("A🙂");
    let sequence = crate::text::segment_graphemes(&source).expect("sequence");
    let grapheme = sequence.get(0).expect("grapheme").clone();
    let locale = crate::text::LocaleId::parse("ja-JP").expect("locale");
    let doc = crate::text::text("owned");
    let printer = crate::text::CstPrinter::new();

    let cases = [
        (
            runtime_text_grapheme_owner(grapheme),
            &TEXT_GRAPHEME_OWNER_RELEASES,
        ),
        (
            runtime_text_grapheme_seq_owner(sequence),
            &TEXT_GRAPHEME_SEQ_OWNER_RELEASES,
        ),
        (
            runtime_text_locale_owner(locale),
            &TEXT_LOCALE_OWNER_RELEASES,
        ),
        (runtime_pretty_doc_owner(doc), &TEXT_DOC_OWNER_RELEASES),
        (
            runtime_pretty_cst_printer_owner(printer),
            &TEXT_CST_PRINTER_OWNER_RELEASES,
        ),
    ];

    for (owner, releases) in cases {
        assert_eq!(unsafe { reml_get_type_tag(owner) }, REML_TAG_FOREIGN_OWNER);
        let before = releases.load(Ordering::SeqCst);
        unsafe {
            inc_ref(owner);
            dec_ref(owner);
        }
        assert_eq!(
            releases.load(Ordering::SeqCst),
            before,
            "shared alias must not release the nested Rust owner"
        );
        unsafe { dec_ref(owner) };
        assert_eq!(
            releases.load(Ordering::SeqCst),
            before + 1,
            "last drop must release the nested Rust owner exactly once"
        );
    }
}

pub(super) fn text_owned_graph_negative_paths_keep_codes_stable_and_release_all_owners() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let live_before = text_carrier_abi::test_live_payload_count();

    let source = crate::text::Str::from("A🙂");
    let sequence = crate::text::segment_graphemes(&source).expect("sequence");
    assert!(sequence.get(sequence.len()).is_none());
    assert!(sequence.byte_offset_at(sequence.len()).is_none());
    let sequence_owner = runtime_text_grapheme_seq_owner(sequence);
    unsafe {
        inc_ref(sequence_owner);
        dec_ref(sequence_owner);
        dec_ref(sequence_owner);
    }

    let invalid_utf8 = crate::text::Bytes::from_slice(&[0xff, 0xfe]);
    let utf8_error = invalid_utf8
        .decode_utf8()
        .expect_err("invalid UTF-8 must be rejected");
    assert_eq!(
        utf8_error.kind(),
        crate::text::UnicodeErrorKind::InvalidUtf8
    );
    assert_eq!(utf8_error.offset(), Some(0));

    let invalid_bytes = unsafe { net_box_bytes(&[0xff, 0xfe]) };
    let result = reml_std_text_bytes_decode_utf8_export(invalid_bytes);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    let error = unsafe { reml_ctor_payload_Err(result) };
    assert_eq!(
        unsafe { net_string_from_value(net_field_ptr(error, 0)) }.as_deref(),
        Some("text.unicode.invalid_utf8")
    );
    unsafe {
        dec_ref(result);
        dec_ref(invalid_bytes);
    }

    for invalid_locale in ["", "1", "ja_*"] {
        let error = crate::text::LocaleId::parse(invalid_locale)
            .expect_err("invalid locale must be rejected");
        assert_eq!(
            error.kind(),
            crate::text::UnicodeErrorKind::UnsupportedLocale
        );
    }

    let releases_before = TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst);
    let payload = Box::into_raw(Box::new(RuntimeTextOpaqueOwner::Doc(crate::text::text(
        "release-once",
    ))))
    .cast::<c_void>();
    text_carrier_abi::test_register_payload(payload);
    release_text_opaque_owner(payload);
    release_text_opaque_owner(payload);
    assert_eq!(
        TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst),
        releases_before + 1,
        "nested owner release must be idempotent"
    );
    assert_eq!(
        text_carrier_abi::test_live_payload_count(),
        live_before,
        "all text opaque payloads created by the negative paths must be released"
    );
}
