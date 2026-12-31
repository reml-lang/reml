//! Tests Unicode results, rejection behavior, and ownership.
use super::*;

#[test]
fn display_width_measures_unicode_columns_instead_of_utf8_bytes() {
    assert_eq!(
        reml_runtime_std_text_display_width(crate::parse::ffi::reml_string_t {
            data: "A🙂".as_ptr(),
            length: "A🙂".len() as i64,
        }),
        3
    );
}

#[test]
fn portable_text_test_only_third_checks_scalar_width_and_document_ownership() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let boxed = |value: char| unsafe { reml_box_char(value as u32) };
    let latin = boxed('A');
    let greek = boxed('λ');
    let combining = boxed('\u{301}');
    let emoji = boxed('🙂');
    let supplementary = boxed('𐐀');

    assert!(reml_runtime_std_text_char_is_xid_start_v1(latin));
    assert!(reml_runtime_std_text_char_is_xid_start_v1(greek));
    assert!(reml_runtime_std_text_char_is_xid_start_v1(supplementary));
    assert!(!reml_runtime_std_text_char_is_xid_start_v1(combining));
    assert!(reml_runtime_std_text_char_is_xid_continue_v1(combining));
    assert!(!reml_runtime_std_text_char_is_xid_continue_v1(emoji));
    assert_eq!(reml_runtime_std_text_char_utf8_len_v1(latin), 1);
    assert_eq!(reml_runtime_std_text_char_utf8_len_v1(greek), 2);
    assert_eq!(reml_runtime_std_text_char_utf8_len_v1(emoji), 4);

    let text = "A🙂β";
    let text = crate::parse::ffi::reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    };
    let scalar = reml_runtime_std_text_char_at_v1(text, 1);
    assert_eq!(unsafe { reml_unbox_char(scalar) }, '🙂' as u32);
    assert!(reml_runtime_std_text_char_at_v1(text, -1).is_null());
    assert!(reml_runtime_std_text_char_at_v1(text, 3).is_null());

    let width = "A界e\u{301}";
    assert_eq!(
        reml_runtime_std_text_display_width(crate::parse::ffi::reml_string_t {
            data: width.as_ptr(),
            length: width.len() as i64,
        }),
        4
    );

    unsafe {
        dec_ref(scalar);
        for value in [latin, greek, combining, emoji, supplementary] {
            dec_ref(value);
        }
    }
}

#[test]
fn portable_text_test_only_seventh_checks_scalar_case_and_registry_ownership() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let registry_releases = TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES.load(Ordering::SeqCst);
    let abi = |value: &'static str| crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    };

    assert_eq!(
        reml_runtime_std_text_string_char_len_v1(abi("A🙂e\u{301}")),
        4
    );
    let scalar = reml_runtime_std_text_string_char_at_v1(abi("A🙂B"), 1);
    assert_eq!(runtime_text_char_from_value(scalar), Some('🙂'));
    assert!(reml_runtime_std_text_string_char_at_v1(abi("A"), -1).is_null());
    assert!(reml_runtime_std_text_string_char_at_v1(abi("A"), 1).is_null());

    let repeated = reml_runtime_std_text_string_repeat_v1(abi("界"), 3);
    assert_eq!(unsafe { runtime_string_from_abi(repeated) }, "界界界");
    let invalid_repeat = reml_runtime_std_text_string_repeat_v1(abi("x"), -1);
    assert!(invalid_repeat.data.is_null());

    let middle = reml_runtime_std_text_string_slice_v1(abi("A🙂界B"), 1, 3);
    let tail = reml_runtime_std_text_string_slice_from_v1(abi("A🙂界B"), 2);
    assert_eq!(unsafe { runtime_string_from_abi(middle) }, "🙂界");
    assert_eq!(unsafe { runtime_string_from_abi(tail) }, "界B");
    assert!(reml_runtime_std_text_string_slice_v1(abi("A"), 1, 0)
        .data
        .is_null());

    let lower = reml_runtime_std_text_string_to_lowercase_v1(abi("İA"));
    let upper = reml_runtime_std_text_string_to_uppercase_v1(abi("ßa"));
    assert_eq!(unsafe { runtime_string_from_abi(lower) }, "i\u{307}a");
    assert_eq!(unsafe { runtime_string_from_abi(upper) }, "SSA");

    let registry = reml_runtime_std_text_template_filter_registry_empty_v1();
    assert_eq!(
        unsafe { reml_get_type_tag(registry) },
        REML_TAG_FOREIGN_OWNER
    );
    assert!(matches!(
        unsafe { runtime_text_owner_payload(registry) },
        Some(RuntimeTextOpaqueOwner::TemplateFilterRegistry(_))
    ));

    unsafe {
        dec_ref(scalar);
        for value in [repeated, middle, tail, lower, upper] {
            reml_string_release(value);
        }
        dec_ref(registry);
    }
    assert_eq!(
        TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES.load(Ordering::SeqCst),
        registry_releases + 1
    );
}

#[test]
fn portable_text_test_only_eighth_checks_unicode_semantics_and_ownership() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let sequence_releases = TEXT_GRAPHEME_SEQ_OWNER_RELEASES.load(Ordering::SeqCst);
    let abi = |value: &'static str| crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    };

    assert!(reml_runtime_std_text_unicode_eq_bytes_v1(
        abi("é"),
        abi("é")
    ));
    assert!(!reml_runtime_std_text_unicode_eq_bytes_v1(
        abi("e\u{301}"),
        abi("é")
    ));
    assert!(!reml_runtime_std_text_unicode_eq_codepoint_v1(
        abi("e\u{301}"),
        abi("é")
    ));
    assert_eq!(
        reml_runtime_std_text_unicode_grapheme_display_width_v1(abi("A界")),
        3
    );

    let sequence = reml_runtime_std_text_unicode_grapheme_graphemes_v1(abi("e\u{301}👩‍💻"));
    assert!(matches!(
        unsafe { runtime_text_owner_payload(sequence) },
        Some(RuntimeTextOpaqueOwner::GraphemeSeq(value)) if value.len() == 2
    ));

    let nfc = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let normalized = reml_runtime_std_text_unicode_normalize_v1(abi("e\u{301}"), nfc);
    assert!(unsafe { reml_is_ctor_tag(normalized, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { runtime_string_from_abi(reml_unbox_string(reml_adt_payload(normalized))) },
        "é"
    );
    let invalid_form =
        reml_runtime_std_text_unicode_normalize_v1(abi("value"), std::ptr::null_mut());
    assert!(unsafe { reml_is_ctor_tag(invalid_form, RESULT_TAG_ERR) });

    let identifier = reml_runtime_std_text_unicode_prepare_identifier_v1(abi("Reml"));
    assert!(unsafe { reml_is_ctor_tag(identifier, RESULT_TAG_OK) });
    let invalid_identifier = reml_runtime_std_text_unicode_prepare_identifier_v1(abi("e\u{301}"));
    assert!(unsafe { reml_is_ctor_tag(invalid_identifier, RESULT_TAG_ERR) });

    let folded = reml_runtime_std_text_unicode_to_casefold_v1(abi("Straße Ａ"));
    assert!(unsafe { reml_is_ctor_tag(folded, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { runtime_string_from_abi(reml_unbox_string(reml_adt_payload(folded))) },
        "strasse ａ"
    );

    unsafe {
        for value in [
            sequence,
            nfc,
            normalized,
            invalid_form,
            identifier,
            invalid_identifier,
            folded,
        ] {
            dec_ref(value);
        }
    }
    assert_eq!(
        TEXT_GRAPHEME_SEQ_OWNER_RELEASES.load(Ordering::SeqCst),
        sequence_releases + 1
    );
}
