//! Tests byte sequence results, rejection behavior, and ownership.
use super::*;

pub(super) fn portable_text_second_checks_owned_iteration_and_unicode_errors() {
    let iter_releases_before = RUNTIME_ITER_VALUE_RELEASES.load(Ordering::SeqCst);
    let items =
        runtime_box_iter_values_owned(vec![unsafe { runtime_box_string("alpha") }, unsafe {
            runtime_box_string("β")
        }]);
    let joined = reml_runtime_std_text_join_v1(
        items,
        crate::parse::ffi::reml_string_t {
            data: "|".as_ptr(),
            length: 1,
        },
    );
    assert!(unsafe { reml_is_ctor_tag(joined, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { net_string_from_value(reml_adt_payload(joined)) }.as_deref(),
        Some("alpha|β")
    );
    unsafe {
        dec_ref(joined);
        dec_ref(items);
    }

    let lines = reml_runtime_std_text_lines_v1(crate::parse::ffi::reml_string_t {
        data: "a\r\nβ\n".as_ptr(),
        length: "a\r\nβ\n".len() as i64,
    });
    assert_eq!(
        unsafe { runtime_iter_values_from_input(lines) }
            .expect("owned line iter")
            .into_iter()
            .map(|value| unsafe { net_string_from_value(value).unwrap() })
            .collect::<Vec<_>>(),
        ["a", "β"]
    );
    unsafe { dec_ref(lines) };

    let pair = reml_runtime_std_text_split_once_v1(
        crate::parse::ffi::reml_string_t {
            data: "left::right::tail".as_ptr(),
            length: "left::right::tail".len() as i64,
        },
        crate::parse::ffi::reml_string_t {
            data: "::".as_ptr(),
            length: 2,
        },
    );
    let tuple = unsafe { &*(pair as *const RemlTuple) };
    assert_eq!(tuple.len, 2);
    assert_eq!(
        unsafe { net_string_from_value(*tuple.items.add(0)) }.as_deref(),
        Some("left")
    );
    assert_eq!(
        unsafe { net_string_from_value(*tuple.items.add(1)) }.as_deref(),
        Some("right::tail")
    );
    unsafe { dec_ref(pair) };

    let graphemes = reml_runtime_std_text_unicode_graphemes_v1(crate::parse::ffi::reml_string_t {
        data: "e\u{301}👩‍💻".as_ptr(),
        length: "e\u{301}👩‍💻".len() as i64,
    });
    assert_eq!(
        unsafe { runtime_iter_values_from_input(graphemes) }
            .expect("owned grapheme iter")
            .into_iter()
            .map(|value| unsafe { net_string_from_value(value).unwrap() })
            .collect::<Vec<_>>(),
        ["e\u{301}", "👩‍💻"]
    );
    unsafe { dec_ref(graphemes) };

    let invalid = unsafe { net_box_bytes(&[0x61, 0xff]) };
    let decoded = reml_runtime_std_text_utf8_decode_v1(invalid);
    assert!(unsafe { reml_is_ctor_tag(decoded, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(decoded) };
    assert!(unsafe { reml_is_ctor_tag(net_field_ptr(error, 0), 0) });
    assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(error, 2)) }, 1);
    assert_eq!(
        unsafe { net_string_from_value(net_field_ptr(error, 3)) }.as_deref(),
        Some("std.text.utf8.decode")
    );
    unsafe {
        dec_ref(decoded);
        dec_ref(invalid);
    }
    assert!(
        RUNTIME_ITER_VALUE_RELEASES.load(Ordering::SeqCst) >= iter_releases_before + 3,
        "join input, lines, and graphemes iter owners must each release exactly once"
    );
}

pub(super) fn portable_text_test_only_first_checks_builders_and_byte_boundaries() {
    let left = crate::parse::ffi::reml_string_t {
        data: "Re".as_ptr(),
        length: 2,
    };
    let right = crate::parse::ffi::reml_string_t {
        data: "ml🙂".as_ptr(),
        length: "ml🙂".len() as i64,
    };
    let appended = reml_runtime_std_text_append_v1(left, right);
    assert_eq!(unsafe { runtime_string_from_abi(appended) }, "Reml🙂");
    assert_eq!(reml_runtime_std_text_byte_len_v1(appended), 8);
    unsafe { reml_string_release(appended) };

    let bytes = reml_runtime_std_text_utf8_encode_v1(right);
    assert_eq!(
        unsafe { net_bytes_from_value(bytes) }.unwrap(),
        "ml🙂".as_bytes()
    );
    let decoded = reml_runtime_std_text_utf8_decode_v1(bytes);
    assert!(unsafe { reml_is_ctor_tag(decoded, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { net_string_from_value(reml_adt_payload(decoded)) }.as_deref(),
        Some("ml🙂")
    );
    unsafe {
        dec_ref(decoded);
        dec_ref(bytes);
    }

    let builder = reml_runtime_std_text_builder_new_v1();
    assert!(!builder.is_null());
    assert!(reml_runtime_std_text_builder_push_str_v1(builder, left).is_null());
    assert!(reml_runtime_std_text_builder_push_str_v1(builder, right).is_null());
    let finished = reml_runtime_std_text_builder_finish_v1(builder);
    assert_eq!(unsafe { runtime_string_from_abi(finished) }, "Reml🙂");
    unsafe {
        reml_string_release(finished);
        dec_ref(builder);
    }

    let mut values = std::ptr::null_mut();
    for byte in [0_i64, 127, 255] {
        let boxed = unsafe { reml_box_i64(byte) };
        values = unsafe { runtime_list_push_back_owned_local(values, boxed) };
        unsafe { dec_ref(boxed) };
    }
    let converted = reml_runtime_std_text_bytes_from_list_v1(values);
    assert!(unsafe { reml_is_ctor_tag(converted, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { net_bytes_from_value(reml_adt_payload(converted)) }.unwrap(),
        [0, 127, 255]
    );
    unsafe {
        dec_ref(converted);
        dec_ref(values);
    }

    let invalid_value = unsafe { reml_box_i64(256) };
    let invalid_list =
        unsafe { runtime_list_push_back_owned_local(std::ptr::null_mut(), invalid_value) };
    unsafe { dec_ref(invalid_value) };
    let invalid = reml_runtime_std_text_bytes_from_list_v1(invalid_list);
    assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
    unsafe {
        dec_ref(invalid);
        dec_ref(invalid_list);
    }
}

pub(super) fn portable_text_test_only_second_checks_byte_copies_and_unicode_categories() {
    let mut source = b"abc".to_vec();
    let bytes = reml_runtime_std_text_utf8_encode_v1(crate::parse::ffi::reml_string_t {
        data: source.as_ptr(),
        length: source.len() as i64,
    });
    source[0] = b'z';
    assert_eq!(unsafe { net_bytes_from_value(bytes) }.unwrap(), b"abc");
    unsafe { dec_ref(bytes) };

    let boxed = |value: char| unsafe { reml_box_char(value as u32) };
    let alphabetic = boxed('λ');
    let supplementary = boxed('𐐀');
    let decimal = boxed('٣');
    let numeric = boxed('Ⅻ');
    let punctuation = boxed('。');
    let symbol = boxed('✓');
    let whitespace = boxed('\u{3000}');

    assert!(reml_runtime_std_text_char_is_alphabetic_v1(alphabetic));
    assert!(reml_runtime_std_text_char_is_alphabetic_v1(supplementary));
    assert!(reml_runtime_std_text_char_is_alphanumeric_v1(decimal));
    assert!(reml_runtime_std_text_char_is_digit_v1(decimal));
    assert!(!reml_runtime_std_text_char_is_digit_v1(numeric));
    assert!(reml_runtime_std_text_char_is_numeric_v1(numeric));
    assert!(reml_runtime_std_text_char_is_punctuation_v1(punctuation));
    assert!(!reml_runtime_std_text_char_is_symbol_v1(punctuation));
    assert!(reml_runtime_std_text_char_is_symbol_v1(symbol));
    assert!(!reml_runtime_std_text_char_is_punctuation_v1(symbol));
    assert!(reml_runtime_std_text_char_is_whitespace_v1(whitespace));

    let non_char = unsafe { reml_box_i64(1) };
    assert!(!reml_runtime_std_text_char_is_alphabetic_v1(non_char));
    for value in [
        alphabetic,
        supplementary,
        decimal,
        numeric,
        punctuation,
        symbol,
        whitespace,
        non_char,
    ] {
        unsafe { dec_ref(value) };
    }
}
