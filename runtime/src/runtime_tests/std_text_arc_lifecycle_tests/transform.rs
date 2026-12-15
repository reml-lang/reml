//! Tests text transformation results, rejection behavior, and ownership.
use super::*;

pub(super) fn split_whitespace_returns_strings_owned_independently_of_the_input() {
    let words = reml_runtime_std_text_split_whitespace(crate::parse::ffi::reml_string_t {
        data: "alpha beta".as_ptr(),
        length: "alpha beta".len() as i64,
    });
    assert_eq!(unsafe { reml_get_type_tag(words) }, REML_TAG_LIST);
    unsafe { inc_ref(words) };
    unsafe { dec_ref(words) };
    assert_eq!(
        unsafe { runtime_collect_ptr_list(words) }
            .into_iter()
            .map(|word| unsafe { runtime_string_from_abi(reml_unbox_string(word)) })
            .collect::<Vec<_>>(),
        ["alpha", "beta"]
    );
    unsafe { dec_ref(words) };

    let empty = reml_runtime_std_text_split_whitespace(crate::parse::ffi::reml_string_t {
        data: "".as_ptr(),
        length: 0,
    });
    assert!(empty.is_null());
    assert!(unsafe { runtime_collect_ptr_list(empty) }.is_empty());
}

pub(super) fn ordinary_text_lists_and_iterators_own_the_same_unicode_sequence_independently() {
    let input = crate::parse::ffi::reml_string_t {
        data: "A🙂e\u{301}".as_ptr(),
        length: "A🙂e\u{301}".len() as i64,
    };
    let list = reml_runtime_std_text_string_chars(input);
    let chars = unsafe { runtime_collect_ptr_list(list) };
    assert_eq!(
        chars
            .iter()
            .map(|value| char::from_u32(unsafe { reml_unbox_char(*value) }).unwrap())
            .collect::<Vec<_>>(),
        ['A', '🙂', 'e', '\u{301}']
    );
    unsafe { dec_ref(list) };

    let iter = reml_runtime_std_text_unicode_chars(input);
    let chars = unsafe { runtime_iter_values_from_input(iter) }.expect("owned char iter");
    assert_eq!(
        chars
            .iter()
            .map(|value| char::from_u32(unsafe { reml_unbox_char(*value) }).unwrap())
            .collect::<Vec<_>>(),
        ['A', '🙂', 'e', '\u{301}']
    );
    unsafe { dec_ref(iter) };
}

pub(super) fn ordinary_text_splitting_trimming_and_case_respect_unicode_boundaries() {
    let source = crate::parse::ffi::reml_string_t {
        data: "a🙂🙂b".as_ptr(),
        length: "a🙂🙂b".len() as i64,
    };
    let separator = crate::parse::ffi::reml_string_t {
        data: "🙂".as_ptr(),
        length: "🙂".len() as i64,
    };
    let list = reml_runtime_std_text_string_split(source, separator);
    assert_eq!(
        unsafe { runtime_collect_ptr_list(list) }
            .into_iter()
            .map(|value| unsafe { runtime_string_from_abi(reml_unbox_string(value)) })
            .collect::<Vec<_>>(),
        ["a", "", "b"]
    );
    unsafe { dec_ref(list) };

    let empty = crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    let iter = reml_runtime_std_text_split(source, empty);
    assert_eq!(
        unsafe { runtime_iter_values_from_input(iter) }
            .expect("owned split iter")
            .into_iter()
            .map(|value| unsafe { runtime_string_from_abi(reml_unbox_string(value)) })
            .collect::<Vec<_>>(),
        ["a", "🙂", "🙂", "b"]
    );
    unsafe { dec_ref(iter) };

    let trim_input = crate::parse::ffi::reml_string_t {
        data: "\u{2003}Straße\u{3000}".as_ptr(),
        length: "\u{2003}Straße\u{3000}".len() as i64,
    };
    let trimmed = reml_runtime_std_text_trim(trim_input);
    assert_eq!(unsafe { runtime_string_from_abi(trimmed) }, "Straße");
    unsafe { reml_string_release(trimmed) };

    let upper = reml_runtime_std_text_string_to_uppercase(crate::parse::ffi::reml_string_t {
        data: "Straße".as_ptr(),
        length: "Straße".len() as i64,
    });
    assert_eq!(unsafe { runtime_string_from_abi(upper) }, "STRASSE");
    unsafe { reml_string_release(upper) };
}

pub(super) fn portable_text_test_only_fourth_checks_search_transform_documents_and_statistics() {
    let text_value = "A🙂B";
    let text = crate::parse::ffi::reml_string_t {
        data: text_value.as_ptr(),
        length: text_value.len() as i64,
    };
    assert_eq!(reml_runtime_std_text_len_v1(text), 3);
    assert!(!reml_runtime_std_text_is_empty_v1(text));
    assert!(reml_runtime_std_text_is_empty_v1(
        crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        }
    ));

    let empty = reml_runtime_std_text_empty_v1();
    assert_eq!(unsafe { runtime_string_from_abi(empty) }, "");
    let integer = reml_runtime_std_text_from_int_v1(-42);
    assert_eq!(unsafe { runtime_string_from_abi(integer) }, "-42");
    let scalar = unsafe { reml_box_char('界' as u32) };
    let scalar_text = reml_runtime_std_text_from_char_v1(scalar);
    assert_eq!(unsafe { runtime_string_from_abi(scalar_text) }, "界");

    let literal_payload = unsafe { runtime_box_string("🙂") };
    let literal = unsafe { reml_adt_new(0, literal_payload) };
    unsafe { dec_ref(literal_payload) };
    let hit = reml_runtime_std_text_find_v1(text, literal);
    assert_eq!(unsafe { reml_unbox_i64(hit) }, 1, "findはbyte offsetを返す");
    assert!(reml_runtime_std_text_find_v1(text, scalar).is_null());

    let stats_result = reml_runtime_std_text_log_grapheme_stats_v1(text);
    assert!(unsafe { reml_is_ctor_tag(stats_result, RESULT_TAG_OK) });
    let stats = unsafe { reml_adt_payload(stats_result) as *mut RemlRecord };
    assert_eq!(unsafe { (*stats).field_count }, 15);
    assert_eq!(unsafe { reml_unbox_i64((*stats).values.read()) }, 3);
    assert_eq!(unsafe { reml_unbox_i64((*stats).values.add(1).read()) }, 6);

    let source = "/// sample\nfn sample() {}";
    let extracted = reml_runtime_std_text_doc_extract_v1(crate::parse::ffi::reml_string_t {
        data: source.as_ptr(),
        length: source.len() as i64,
    });
    let page = unsafe { reml_adt_payload(extracted) };
    let doctest = reml_runtime_std_text_doc_run_doctest_v1(page);
    assert!(unsafe { reml_is_ctor_tag(doctest, RESULT_TAG_OK) });
    assert!(reml_runtime_std_text_doc_run_doctest_v1(scalar).is_null());

    unsafe {
        reml_string_release(empty);
        reml_string_release(integer);
        reml_string_release(scalar_text);
        for value in [doctest, extracted, stats_result, hit, literal, scalar] {
            dec_ref(value);
        }
    }
}

pub(super) fn portable_text_test_only_sixth_checks_string_results_and_predicate_short_circuiting() {
    let abi = |value: &'static str| crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    };

    let doc = reml_runtime_std_text_pretty_text_v1(abi("hello"));
    let rendered = reml_runtime_std_text_pretty_render_v1(doc, 80);
    assert_eq!(unsafe { runtime_string_from_abi(rendered) }, "hello");

    let literal_payload = unsafe { runtime_box_string("🙂") };
    let literal = unsafe { reml_adt_new(0, literal_payload) };
    unsafe { dec_ref(literal_payload) };
    let replaced = reml_runtime_std_text_replace_v1(abi("a🙂b"), literal, abi("!"));
    assert!(unsafe { reml_is_ctor_tag(replaced, RESULT_TAG_OK) });
    let replacement = unsafe { reml_adt_payload(replaced) };
    assert_eq!(
        unsafe { runtime_string_from_abi(reml_unbox_string(replacement)) },
        "a!b"
    );
    let invalid_replace = reml_runtime_std_text_replace_v1(abi("a"), doc, abi("b"));
    assert!(unsafe { reml_is_ctor_tag(invalid_replace, RESULT_TAG_ERR) });

    let range = unsafe {
        let mut fields = [reml_box_u64(5), reml_box_u64(0)];
        let range = reml_record_from(2, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        range
    };
    let prefix = reml_std_text_slice_by_byte_checked_v2(abi("A🙂B"), range);
    let suffix = reml_std_text_slice_from_byte_checked_v2(abi("A🙂B"), 5);
    unsafe {
        dec_ref(range);
        assert!(reml_is_ctor_tag(prefix, RESULT_TAG_OK));
        assert!(reml_is_ctor_tag(suffix, RESULT_TAG_OK));
        assert_eq!(
            runtime_string_from_abi(reml_unbox_string(reml_adt_payload(prefix))),
            "A🙂"
        );
        assert_eq!(
            runtime_string_from_abi(reml_unbox_string(reml_adt_payload(suffix))),
            "B"
        );
        dec_ref(prefix);
        dec_ref(suffix);
    }
    assert!(reml_runtime_std_text_starts_with_v1(
        abi("A🙂B"),
        abi("A🙂")
    ));

    let words = reml_runtime_std_text_split_whitespace_v1(abi("alpha\u{2003}beta"));
    assert_eq!(unsafe { runtime_collect_ptr_list(words) }.len(), 2);

    let predicate =
        unsafe { reml_closure_new(std::ptr::null_mut(), text_all_alphabetic as *mut c_void) };
    assert!(reml_runtime_std_text_string_all_v1(abi("Ab界"), predicate));
    assert!(!reml_runtime_std_text_string_all_v1(abi("A1"), predicate));
    assert!(!reml_runtime_std_text_string_all_v1(
        abi(""),
        std::ptr::null_mut()
    ));

    let options = RegexOptions_u002Edefault();
    let compiled = Regex_u002Ecompile(abi("a+"), options);
    assert!(unsafe { reml_is_ctor_tag(compiled, RESULT_TAG_OK) });
    let handle = unsafe { reml_adt_payload(compiled) };
    let mode = RegexRunMode_u002Edefault();
    let matched = reml_runtime_std_text_regex_run_v1(handle, abi("caa"), mode);
    let spans = p50_record_field(matched, 0, 4).expect("spans");
    assert_eq!(unsafe { runtime_collect_ptr_list(spans) }.len(), 1);

    unsafe {
        reml_string_release(rendered);
        for value in [
            doc,
            literal,
            replaced,
            invalid_replace,
            words,
            predicate,
            matched,
            compiled,
            options,
            mode,
        ] {
            dec_ref(value);
        }
    }
}
