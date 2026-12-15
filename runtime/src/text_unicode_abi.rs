//! ABI for Unicode normalization, identifiers, pattern search and replacement, and grapheme statistics.
use crate::text_carrier_abi;
use crate::text_carrier_abi::{
    runtime_build_grapheme_stats_payload, runtime_text_grapheme_seq_owner,
};
use crate::text_unicode_error_abi::{
    p50_text_unicode_error_result, runtime_public_unicode_error, runtime_text_unicode_error,
};
use crate::{
    dec_ref, net_string_from_value, ok_result, reml_adt_payload, reml_box_i64, reml_get_type_tag,
    reml_is_ctor_tag, reml_result_ok_payload, reml_tuple_from, runtime_box_string,
    runtime_string_from_abi, REML_TAG_ADT,
};
use std::ffi::c_void;
use unicode_segmentation::UnicodeSegmentation;

unsafe fn runtime_text_pattern_from_value(value: *mut c_void) -> Option<crate::text::TextPattern> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
        return None;
    }
    let payload = unsafe { reml_adt_payload(value) };
    if unsafe { reml_is_ctor_tag(value, 0) } {
        let literal = unsafe { net_string_from_value(payload) }?;
        return Some(crate::text::TextPattern::Literal(
            crate::text::String::from_std(literal),
        ));
    }
    if unsafe { reml_is_ctor_tag(value, 1) } {
        return unsafe { text_carrier_abi::clone_grapheme_sequence(payload) }
            .map(crate::text::TextPattern::GraphemeSeq);
    }
    None
}

fn runtime_normalization_form_from_ctor(
    value: *mut c_void,
) -> Option<crate::text::NormalizationForm> {
    let is_tag = |tag| unsafe { reml_is_ctor_tag(value, tag) };
    if is_tag(0) {
        Some(crate::text::NormalizationForm::Nfc)
    } else if is_tag(1) {
        Some(crate::text::NormalizationForm::Nfd)
    } else if is_tag(2) {
        Some(crate::text::NormalizationForm::Nfkc)
    } else if is_tag(3) {
        Some(crate::text::NormalizationForm::Nfkd)
    } else {
        None
    }
}

#[export_name = "reml_std_text_find_v1"]
pub extern "C" fn reml_runtime_std_text_find_v1(
    text: crate::parse::ffi::reml_string_t,
    pattern: *mut c_void,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    let Some(pattern) = (unsafe { runtime_text_pattern_from_value(pattern) }) else {
        return std::ptr::null_mut();
    };
    crate::text::find(&crate::text::Str::from(text.as_str()), &pattern)
        .and_then(|index| i64::try_from(index).ok())
        .map_or(std::ptr::null_mut(), |index| unsafe { reml_box_i64(index) })
}

#[export_name = "reml_std_text_replace_v1"]
pub extern "C" fn reml_runtime_std_text_replace_v1(
    text: crate::parse::ffi::reml_string_t,
    pattern: *mut c_void,
    replacement: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    let replacement = unsafe { runtime_string_from_abi(replacement) };
    let Some(pattern) = (unsafe { runtime_text_pattern_from_value(pattern) }) else {
        return unsafe {
            p50_text_unicode_error_result(
                4,
                "replace expects a valid TextPattern",
                None,
                "std.text.replace",
            )
        };
    };
    match crate::text::replace(
        &crate::text::Str::from(text.as_str()),
        &pattern,
        &crate::text::Str::from(replacement.as_str()),
    ) {
        Ok(value) => unsafe { reml_result_ok_payload(runtime_box_string(value.as_str())) },
        Err(error) => unsafe { runtime_public_unicode_error(error) },
    }
}

#[export_name = "reml_std_text_log_grapheme_stats_v1"]
pub extern "C" fn reml_runtime_std_text_log_grapheme_stats_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    match crate::text::log_grapheme_stats(&crate::text::Str::from(text.as_str())) {
        Ok(stats) => unsafe {
            reml_result_ok_payload(runtime_build_grapheme_stats_payload(&stats))
        },
        Err(error) => unsafe { runtime_public_unicode_error(error) },
    }
}

#[export_name = "reml_std_text_display_width_v1"]
pub extern "C" fn reml_runtime_std_text_display_width(
    value: crate::parse::ffi::reml_string_t,
) -> i64 {
    let value = unsafe { runtime_string_from_abi(value) };
    i64::try_from(unicode_width::UnicodeWidthStr::width(value.as_str())).unwrap_or(i64::MAX)
}

#[export_name = "reml_std_text_unicode_eq_bytes_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_eq_bytes_v1(
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> bool {
    let left = unsafe { runtime_string_from_abi(left) };
    let right = unsafe { runtime_string_from_abi(right) };
    crate::text::eq_bytes(
        &crate::text::Str::from(left.as_str()),
        &crate::text::Str::from(right.as_str()),
    )
}

#[export_name = "reml_std_text_unicode_eq_codepoint_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_eq_codepoint_v1(
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> bool {
    let left = unsafe { runtime_string_from_abi(left) };
    let right = unsafe { runtime_string_from_abi(right) };
    crate::text::eq_codepoint(
        &crate::text::Str::from(left.as_str()),
        &crate::text::Str::from(right.as_str()),
    )
}

#[export_name = "reml_std_text_unicode_eq_canonical_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_eq_canonical_v1(
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> bool {
    let left = unsafe { runtime_string_from_abi(left) };
    let right = unsafe { runtime_string_from_abi(right) };
    crate::text::eq_canonical(
        &crate::text::Str::from(left.as_str()),
        &crate::text::Str::from(right.as_str()),
    )
}

#[export_name = "reml_std_text_unicode_find_canonical_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_find_canonical_v1(
    text: crate::parse::ffi::reml_string_t,
    needle: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    let needle = unsafe { runtime_string_from_abi(needle) };
    let Some(range) = reml_text_core::find_canonical(&text, &needle) else {
        return std::ptr::null_mut();
    };
    let mut fields = [unsafe { reml_box_i64(range.start as i64) }, unsafe {
        reml_box_i64(range.end as i64)
    }];
    let pair = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    pair
}

#[export_name = "reml_std_text_unicode_grapheme_display_width_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_grapheme_display_width_v1(
    text: crate::parse::ffi::reml_string_t,
) -> i64 {
    reml_runtime_std_text_display_width(text)
}

#[export_name = "reml_std_text_unicode_grapheme_slice_by_grapheme_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_grapheme_slice_by_grapheme_v1(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
    end: i64,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    let slice = usize::try_from(start)
        .ok()
        .zip(usize::try_from(end).ok())
        .and_then(|(start, end)| {
            reml_text_core::slice_at_boundaries(
                &text,
                start..end,
                text.grapheme_indices(true).map(|(offset, _)| offset),
            )
        });
    match slice {
        Some(slice) => unsafe { reml_result_ok_payload(runtime_box_string(slice)) },
        None => unsafe {
            p50_text_unicode_error_result(
                4,
                "書記素の切り出し範囲が文字列の外にあります",
                None,
                "std.text.unicode.grapheme.slice_by_grapheme",
            )
        },
    }
}

#[export_name = "reml_std_text_unicode_grapheme_graphemes_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_grapheme_graphemes_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    match crate::text::segment_graphemes(&crate::text::Str::from(text.as_str())) {
        Ok(sequence) => runtime_text_grapheme_seq_owner(sequence),
        Err(_) => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_text_unicode_normalize_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_normalize_v1(
    text: crate::parse::ffi::reml_string_t,
    form: *mut c_void,
) -> *mut c_void {
    let text = crate::text::String::from_std(unsafe { runtime_string_from_abi(text) });
    let Some(form) = runtime_normalization_form_from_ctor(form) else {
        return unsafe {
            p50_text_unicode_error_result(
                4,
                "normalize expects a valid NormalizationForm",
                None,
                "std.text.unicode.normalize",
            )
        };
    };
    match crate::text::normalize(text, form) {
        Ok(normalized) => unsafe {
            reml_result_ok_payload(runtime_box_string(normalized.as_str()))
        },
        Err(error) => unsafe { runtime_text_unicode_error(&error) },
    }
}

#[export_name = "reml_std_text_unicode_prepare_identifier_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_prepare_identifier_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    match crate::text::prepare_identifier(&crate::text::Str::from(text.as_str())) {
        Ok(prepared) => unsafe { reml_result_ok_payload(runtime_box_string(prepared.as_str())) },
        Err(error) => unsafe { runtime_text_unicode_error(&error) },
    }
}

#[export_name = "reml_std_text_unicode_to_casefold_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_to_casefold_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = crate::text::String::from_std(unsafe { runtime_string_from_abi(text) });
    match crate::text::to_casefold(text) {
        Ok(folded) => unsafe { reml_result_ok_payload(runtime_box_string(folded.as_str())) },
        Err(error) => unsafe { runtime_text_unicode_error(&error) },
    }
}

#[no_mangle]
pub extern "C" fn Unicode_u002Enormalize(
    value: crate::parse::ffi::reml_string_t,
    form: *mut c_void,
) -> *mut c_void {
    let text = crate::text::String::from_std(unsafe { runtime_string_from_abi(value) });
    let Some(form) = runtime_normalization_form_from_ctor(form) else {
        return std::ptr::null_mut();
    };
    match crate::text::normalize(text, form) {
        Ok(normalized) => ok_result(unsafe { runtime_box_string(normalized.as_str()) }),
        Err(_) => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_text_unicode_normalize"]
pub extern "C" fn reml_std_text_unicode_normalize_export(
    value: crate::parse::ffi::reml_string_t,
    form: *mut c_void,
) -> *mut c_void {
    Unicode_u002Enormalize(value, form)
}

#[no_mangle]
pub extern "C" fn Unicode_u002Eprepare_identifier(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let owned = unsafe { runtime_string_from_abi(value) };
    let str_ref = crate::text::Str::from(owned.as_str());
    match crate::text::prepare_identifier(&str_ref) {
        Ok(identifier) => ok_result(unsafe { runtime_box_string(identifier.as_str()) }),
        Err(_) => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_text_unicode_prepare_identifier"]
pub extern "C" fn reml_std_text_unicode_prepare_identifier_export(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    Unicode_u002Eprepare_identifier(value)
}

#[cfg(test)]
mod text_unicode_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, net_field_ptr, reml_adt_new, reml_adt_payload, reml_is_ctor_tag,
        reml_string_release, reml_unbox_i64, runtime_string_to_abi, REML_TAG_RECORD,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn abi(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    fn result_text(result: *mut c_void) -> String {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let value =
            unsafe { net_string_from_value(reml_adt_payload(result)) }.expect("owned result text");
        unsafe {
            dec_ref(result);
        }
        value
    }
    fn error(result: *mut c_void, kind: i32, message: &str, phase: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let record = unsafe { reml_adt_payload(result) };
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(record, 0), kind) });
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(record, 1)) }.as_deref(),
            Some(message)
        );
        assert!(net_field_ptr(record, 2).is_null());
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(record, 3)) }.as_deref(),
            Some(phase)
        );
        unsafe {
            dec_ref(result);
        }
    }

    #[test]
    fn unicode_preserves_four_forms_and_legacy_and_canonical_rejection_rules() {
        for (tag, expected) in [(0, "éＡ"), (1, "e\u{301}Ａ"), (2, "éA"), (3, "e\u{301}A")] {
            let source = unsafe { runtime_string_to_abi("e\u{301}Ａ") };
            let form = unsafe { reml_adt_new(tag, std::ptr::null_mut()) };
            let outputs = [
                Unicode_u002Enormalize(source, form),
                reml_std_text_unicode_normalize_export(source, form),
                reml_runtime_std_text_unicode_normalize_v1(source, form),
            ];
            unsafe {
                dec_ref(form);
                reml_string_release(source);
            }
            for output in outputs {
                assert_eq!(result_text(output), expected);
            }
        }
        let invalid = unsafe { reml_adt_new(4, std::ptr::null_mut()) };
        for form in [std::ptr::null_mut(), invalid] {
            assert!(Unicode_u002Enormalize(abi("value"), form).is_null());
            assert!(reml_std_text_unicode_normalize_export(abi("value"), form).is_null());
            error(
                reml_runtime_std_text_unicode_normalize_v1(abi("value"), form),
                4,
                "normalize expects a valid NormalizationForm",
                "std.text.unicode.normalize",
            );
        }
        unsafe {
            dec_ref(invalid);
        }
        for output in [
            Unicode_u002Eprepare_identifier(abi("Reml")),
            reml_std_text_unicode_prepare_identifier_export(abi("Reml")),
            reml_runtime_std_text_unicode_prepare_identifier_v1(abi("Reml")),
        ] {
            assert_eq!(result_text(output), "Reml");
        }
        assert!(Unicode_u002Eprepare_identifier(abi("e\u{301}")).is_null());
        assert!(reml_std_text_unicode_prepare_identifier_export(abi("e\u{301}")).is_null());
        let invalid = reml_runtime_std_text_unicode_prepare_identifier_v1(abi("e\u{301}"));
        assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
        unsafe {
            dec_ref(invalid);
        }
        assert_eq!(
            result_text(reml_runtime_std_text_unicode_to_casefold_v1(abi(
                "Straße Ａ"
            ))),
            "strasse ａ"
        );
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
        assert_eq!(reml_runtime_std_text_display_width(abi("A界🙂")), 5);
        assert_eq!(
            reml_runtime_std_text_unicode_grapheme_display_width_v1(abi("A界🙂")),
            5
        );
    }

    #[test]
    fn patterns_borrow_literals_and_sequences_and_return_byte_indices_and_owned_replacements() {
        let _guard = crate::text_carrier_abi::TEXT_OWNER_TEST_LOCK
            .lock()
            .unwrap();
        let literal_payload = unsafe { runtime_box_string("🙂") };
        let literal = unsafe { reml_adt_new(0, literal_payload) };
        unsafe {
            dec_ref(literal_payload);
        }
        let source = unsafe { runtime_string_to_abi("α🙂B🙂") };
        let index = reml_runtime_std_text_find_v1(source, literal);
        assert_eq!(unsafe { reml_unbox_i64(index) }, 2);
        let replaced = reml_runtime_std_text_replace_v1(source, literal, abi("!"));
        assert!(reml_runtime_std_text_find_v1(abi("absent"), literal).is_null());
        unsafe {
            reml_string_release(source);
            dec_ref(literal);
            dec_ref(index);
        }
        assert_eq!(result_text(replaced), "α!B!");
        let sequence = reml_runtime_std_text_unicode_grapheme_graphemes_v1(abi("e\u{301}"));
        let pattern = unsafe { reml_adt_new(1, sequence) };
        unsafe {
            dec_ref(sequence);
        }
        let hit = reml_runtime_std_text_find_v1(abi("Ae\u{301}B"), pattern);
        assert_eq!(unsafe { reml_unbox_i64(hit) }, 1);
        let replaced = reml_runtime_std_text_replace_v1(abi("Ae\u{301}B"), pattern, abi("界"));
        unsafe {
            dec_ref(pattern);
            dec_ref(hit);
        }
        assert_eq!(result_text(replaced), "A界B");
        let invalid = unsafe { reml_adt_new(2, std::ptr::null_mut()) };
        for pattern in [std::ptr::null_mut(), invalid] {
            assert!(reml_runtime_std_text_find_v1(abi("A"), pattern).is_null());
            error(
                reml_runtime_std_text_replace_v1(abi("A"), pattern, abi("B")),
                4,
                "replace expects a valid TextPattern",
                "std.text.replace",
            );
        }
        unsafe {
            dec_ref(invalid);
        }
        let empty = unsafe { runtime_box_string("") };
        let pattern = unsafe { reml_adt_new(0, empty) };
        unsafe {
            dec_ref(empty);
        }
        let hit = reml_runtime_std_text_find_v1(abi("A"), pattern);
        assert_eq!(unsafe { reml_unbox_i64(hit) }, 0);
        let rejected = reml_runtime_std_text_replace_v1(abi("A"), pattern, abi("B"));
        unsafe {
            dec_ref(pattern);
            dec_ref(hit);
        }
        error(
            rejected,
            4,
            "empty pattern is not allowed",
            "text.replace.literal",
        );
    }

    #[test]
    fn grapheme_statistics_keep_fifteen_fields_and_outlive_the_input() {
        let _guard = crate::text_carrier_abi::TEXT_OWNER_TEST_LOCK
            .lock()
            .unwrap();
        let source = unsafe { runtime_string_to_abi("A🙂B") };
        let stats = reml_runtime_std_text_log_grapheme_stats_v1(source);
        unsafe {
            reml_string_release(source);
        }
        assert!(unsafe { reml_is_ctor_tag(stats, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(stats) };
        assert_eq!(unsafe { reml_get_type_tag(payload) }, REML_TAG_RECORD);
        assert_eq!(
            unsafe { (*payload.cast::<crate::RemlRecord>()).field_count },
            15
        );
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(payload, 0)) }, 3);
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(payload, 1)) }, 6);
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(payload, 2)) }, 4);
        assert!(unsafe { net_string_from_value(net_field_ptr(payload, 13)) }.is_some());
        unsafe {
            dec_ref(stats);
        }
    }
}
