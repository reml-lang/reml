//! Unicode scalar classification, scalar and byte boundaries, and borrowed predicate ABI.
use crate::collections_callback_abi::runtime_iter_predicate;
use crate::native_value_codec::{runtime_string_from_abi, runtime_string_to_abi};
use crate::{dec_ref, reml_box_char, reml_get_type_tag, reml_unbox_char, REML_TAG_CHAR};
use std::ffi::c_void;

pub(crate) fn runtime_text_char_from_value(value: *mut c_void) -> Option<char> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_CHAR {
        return None;
    }
    char::from_u32(unsafe { reml_unbox_char(value) })
}

fn runtime_text_char_general_category(
    value: *mut c_void,
    group: icu_properties::props::GeneralCategoryGroup,
) -> bool {
    let Some(scalar) = runtime_text_char_from_value(value) else {
        return false;
    };
    let category =
        icu_properties::CodePointMapData::<icu_properties::props::GeneralCategory>::new()
            .get(scalar);
    group.contains(category)
}

#[export_name = "reml_std_text_char_is_alphabetic_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_alphabetic_v1(value: *mut c_void) -> bool {
    runtime_text_char_from_value(value).is_some_and(|scalar| {
        icu_properties::CodePointSetData::new::<icu_properties::props::Alphabetic>()
            .contains(scalar)
    })
}

#[export_name = "reml_std_text_char_is_alphanumeric_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_alphanumeric_v1(value: *mut c_void) -> bool {
    runtime_text_char_from_value(value).is_some_and(|scalar| {
        icu_properties::CodePointSetData::new::<icu_properties::props::Alnum>().contains(scalar)
    })
}

#[export_name = "reml_std_text_char_is_digit_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_digit_v1(value: *mut c_void) -> bool {
    runtime_text_char_general_category(
        value,
        icu_properties::props::GeneralCategoryGroup::DecimalNumber,
    )
}

#[export_name = "reml_std_text_char_is_numeric_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_numeric_v1(value: *mut c_void) -> bool {
    runtime_text_char_general_category(value, icu_properties::props::GeneralCategoryGroup::Number)
}

#[export_name = "reml_std_text_char_is_punctuation_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_punctuation_v1(value: *mut c_void) -> bool {
    runtime_text_char_general_category(
        value,
        icu_properties::props::GeneralCategoryGroup::Punctuation,
    )
}

#[export_name = "reml_std_text_char_is_symbol_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_symbol_v1(value: *mut c_void) -> bool {
    runtime_text_char_general_category(value, icu_properties::props::GeneralCategoryGroup::Symbol)
}

#[export_name = "reml_std_text_char_is_whitespace_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_whitespace_v1(value: *mut c_void) -> bool {
    runtime_text_char_from_value(value).is_some_and(|scalar| {
        icu_properties::CodePointSetData::new::<icu_properties::props::WhiteSpace>()
            .contains(scalar)
    })
}

#[export_name = "reml_std_text_char_is_xid_continue_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_xid_continue_v1(value: *mut c_void) -> bool {
    runtime_text_char_from_value(value).is_some_and(|scalar| {
        icu_properties::CodePointSetData::new::<icu_properties::props::XidContinue>()
            .contains(scalar)
    })
}

#[export_name = "reml_std_text_char_is_xid_start_v1"]
pub extern "C" fn reml_runtime_std_text_char_is_xid_start_v1(value: *mut c_void) -> bool {
    runtime_text_char_from_value(value).is_some_and(|scalar| {
        icu_properties::CodePointSetData::new::<icu_properties::props::XidStart>().contains(scalar)
    })
}

#[export_name = "reml_std_text_char_utf8_len_v1"]
pub extern "C" fn reml_runtime_std_text_char_utf8_len_v1(value: *mut c_void) -> i64 {
    runtime_text_char_from_value(value).map_or(0, |scalar| scalar.len_utf8() as i64)
}

#[export_name = "reml_std_text_char_at_v1"]
pub extern "C" fn reml_runtime_std_text_char_at_v1(
    text: crate::parse::ffi::reml_string_t,
    index: i64,
) -> *mut c_void {
    if index < 0 {
        return std::ptr::null_mut();
    }
    let text = unsafe { runtime_string_from_abi(text) };
    let Some(scalar) = text.chars().nth(index as usize) else {
        return std::ptr::null_mut();
    };
    unsafe { reml_box_char(scalar as u32) }
}

#[export_name = "reml_std_text_from_char_v1"]
pub extern "C" fn reml_runtime_std_text_from_char_v1(
    value: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let rendered = runtime_text_char_from_value(value)
        .map(|scalar| scalar.to_string())
        .unwrap_or_default();
    unsafe { runtime_string_to_abi(&rendered) }
}

#[export_name = "reml_std_text_len_v1"]
pub extern "C" fn reml_runtime_std_text_len_v1(value: crate::parse::ffi::reml_string_t) -> i64 {
    let value = unsafe { runtime_string_from_abi(value) };
    i64::try_from(value.chars().count()).unwrap_or(i64::MAX)
}

#[export_name = "reml_std_text_string_to_lowercase"]
pub extern "C" fn reml_runtime_std_text_string_to_lowercase(
    value: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    let source = unsafe { runtime_string_from_abi(value) };
    unsafe { runtime_string_to_abi(&reml_text_core::unicode_case::to_lowercase(&source)) }
}

#[export_name = "reml_std_text_string_to_uppercase"]
pub extern "C" fn reml_runtime_std_text_string_to_uppercase(
    value: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    let source = unsafe { runtime_string_from_abi(value) };
    unsafe { runtime_string_to_abi(&reml_text_core::unicode_case::to_uppercase(&source)) }
}

#[export_name = "reml_std_text_string_all_v1"]
pub extern "C" fn reml_runtime_std_text_string_all_v1(
    value: crate::parse::ffi::reml_string_t,
    predicate: *mut c_void,
) -> bool {
    if predicate.is_null() {
        return false;
    }
    let value = unsafe { runtime_string_from_abi(value) };
    crate::callback::propagating(|| {
        value
            .chars()
            .all(|scalar| scalar_matches(predicate, scalar))
    })
}

fn runtime_invalid_string_abi() -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    }
}

fn runtime_scalar_byte_offset(value: &str, index: usize) -> Option<usize> {
    if index == value.chars().count() {
        Some(value.len())
    } else {
        value.char_indices().nth(index).map(|(offset, _)| offset)
    }
}

#[export_name = "reml_std_text_string_char_at_v1"]
pub extern "C" fn reml_runtime_std_text_string_char_at_v1(
    text: crate::parse::ffi::reml_string_t,
    index: i64,
) -> *mut c_void {
    if index < 0 {
        return std::ptr::null_mut();
    }
    let text = unsafe { runtime_string_from_abi(text) };
    text.chars()
        .nth(index as usize)
        .map_or(std::ptr::null_mut(), |scalar| unsafe {
            reml_box_char(scalar as u32)
        })
}

#[export_name = "reml_std_text_string_char_len_v1"]
pub extern "C" fn reml_runtime_std_text_string_char_len_v1(
    text: crate::parse::ffi::reml_string_t,
) -> i64 {
    let text = unsafe { runtime_string_from_abi(text) };
    i64::try_from(text.chars().count()).unwrap_or(i64::MAX)
}

#[export_name = "reml_std_text_string_repeat_v1"]
pub extern "C" fn reml_runtime_std_text_string_repeat_v1(
    text: crate::parse::ffi::reml_string_t,
    count: i64,
) -> crate::parse::ffi::reml_string_t {
    const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;
    let text = unsafe { runtime_string_from_abi(text) };
    let Some(count) = bounded_repeat_count(text.len(), count, MAX_TEXT_BYTES) else {
        return runtime_invalid_string_abi();
    };
    unsafe { runtime_string_to_abi(&text.repeat(count)) }
}

#[export_name = "reml_std_text_string_slice_v1"]
pub extern "C" fn reml_runtime_std_text_string_slice_v1(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
    end: i64,
) -> crate::parse::ffi::reml_string_t {
    text_string_slice(text, start, end, false)
}

#[no_mangle]
pub extern "C" fn reml_text_scalar_slice_propagating(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
    end: i64,
) -> crate::parse::ffi::reml_string_t {
    text_string_slice(text, start, end, true)
}

fn text_string_slice(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
    end: i64,
    report_failure: bool,
) -> crate::parse::ffi::reml_string_t {
    let text = unsafe { runtime_string_from_abi(text) };
    let Some(rendered) = scalar_slice(&text, start, end) else {
        return invalid_scalar_slice(report_failure);
    };
    unsafe { runtime_string_to_abi(rendered) }
}

#[export_name = "reml_std_text_string_slice_from_v1"]
pub extern "C" fn reml_runtime_std_text_string_slice_from_v1(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
) -> crate::parse::ffi::reml_string_t {
    text_string_slice_from(text, start, false)
}

#[no_mangle]
pub extern "C" fn reml_text_scalar_slice_from_propagating(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
) -> crate::parse::ffi::reml_string_t {
    text_string_slice_from(text, start, true)
}

fn text_string_slice_from(
    text: crate::parse::ffi::reml_string_t,
    start: i64,
    report_failure: bool,
) -> crate::parse::ffi::reml_string_t {
    let text = unsafe { runtime_string_from_abi(text) };
    let Some(start) = usize::try_from(start)
        .ok()
        .and_then(|start| runtime_scalar_byte_offset(&text, start))
    else {
        return invalid_scalar_slice(report_failure);
    };
    unsafe { runtime_string_to_abi(&text[start..]) }
}

fn invalid_scalar_slice(report_failure: bool) -> crate::parse::ffi::reml_string_t {
    if report_failure {
        extern "C" {
            fn reml_panic_raise(data: *const u8, length: i64);
        }
        let message = b"string scalar slice range is outside the string";
        unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
    }
    runtime_invalid_string_abi()
}

#[export_name = "reml_std_text_string_to_lowercase_v1"]
pub extern "C" fn reml_runtime_std_text_string_to_lowercase_v1(
    text: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    reml_runtime_std_text_string_to_lowercase(text)
}

#[export_name = "reml_std_text_string_to_uppercase_v1"]
pub extern "C" fn reml_runtime_std_text_string_to_uppercase_v1(
    text: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    reml_runtime_std_text_string_to_uppercase(text)
}

// Borrow the predicate. Release scalar arguments in their original order after releasing the callback result.
fn scalar_matches(predicate: *mut c_void, scalar: char) -> bool {
    let boxed = unsafe { reml_box_char(scalar as u32) };
    let matched = runtime_iter_predicate(predicate, boxed);
    unsafe { dec_ref(boxed) };
    matched
}

// Keep the original validation order: count limit, byte product overflow, then output byte limit.
fn bounded_repeat_count(byte_len: usize, count: i64, max_bytes: usize) -> Option<usize> {
    let count = usize::try_from(count)
        .ok()
        .filter(|count| *count <= max_bytes)?;
    let output_len = byte_len.checked_mul(count)?;
    if output_len > max_bytes {
        return None;
    }
    Some(count)
}

// Borrow the caller's owned string. Evaluate both scalar offsets and continue to accept the end boundary.
fn scalar_slice(value: &str, start: i64, end: i64) -> Option<&str> {
    let (start, end) = usize::try_from(start)
        .ok()
        .zip(usize::try_from(end).ok())
        .filter(|(start, end)| start <= end)?;
    let (start, end) =
        runtime_scalar_byte_offset(value, start).zip(runtime_scalar_byte_offset(value, end))?;
    Some(&value[start..end])
}

#[cfg(test)]
mod text_scalar_boundary_tests {
    use super::*;
    use crate::{
        inc_ref, reml_box_bool, reml_foreign_owner_new, reml_foreign_owner_payload,
        reml_string_release, reml_unbox_char,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }
    static PROBE_RELEASES: AtomicUsize = AtomicUsize::new(0);
    struct Probe {
        values: Vec<*mut c_void>,
        reject: Option<char>,
        null_result: bool,
    }
    unsafe extern "C" fn release_probe(payload: *mut c_void) {
        let probe = unsafe { Box::from_raw(payload.cast::<Probe>()) };
        for value in probe.values {
            unsafe { dec_ref(value) };
        }
        PROBE_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
    unsafe extern "C" fn predicate(
        env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        assert!(!argv.is_null());
        let value = unsafe { *argv };
        let scalar = runtime_text_char_from_value(value).expect("borrowed scalar");
        let payload = unsafe { reml_foreign_owner_payload(env) };
        let probe = unsafe { &mut *payload.cast::<Probe>() };
        probe.values.push(value);
        let matched = probe.reject != Some(scalar);
        let null = probe.null_result;
        unsafe { inc_ref(value) };
        if null {
            std::ptr::null_mut()
        } else {
            unsafe { reml_box_bool(u8::from(matched)) }
        }
    }
    fn abi(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    fn take_string(value: crate::parse::ffi::reml_string_t) -> String {
        let rendered = unsafe { runtime_string_from_abi(value) };
        unsafe { reml_string_release(value) };
        rendered
    }

    #[test]
    fn scalar_callbacks_preserve_order_short_circuiting_and_borrows_across_calls() {
        let releases = PROBE_RELEASES.load(Ordering::SeqCst);
        for (reject, null, input, expected, visited) in [
            (None, false, "A🙂e\u{301}", true, "A🙂e\u{301}"),
            (Some('1'), false, "A1界", false, "A1"),
            (None, true, "界B", false, "界"),
            (None, false, "", true, ""),
        ] {
            let env = unsafe {
                reml_foreign_owner_new(
                    Box::into_raw(Box::new(Probe {
                        values: Vec::new(),
                        reject,
                        null_result: null,
                    }))
                    .cast(),
                    release_probe as *mut c_void,
                )
            };
            let closure = unsafe { reml_closure_new(env, predicate as *mut c_void) };
            let source = unsafe { runtime_string_to_abi(input) };
            assert_eq!(
                reml_runtime_std_text_string_all_v1(source, closure),
                expected
            );
            unsafe { reml_string_release(source) };
            let payload = unsafe { reml_foreign_owner_payload(env) };
            let values = unsafe { &*payload.cast::<Probe>() };
            let seen: String = values
                .values
                .iter()
                .map(|v| char::from_u32(unsafe { reml_unbox_char(*v) }).unwrap())
                .collect();
            assert_eq!(seen, visited);
            assert!(reml_runtime_std_text_string_all_v1(abi(""), closure));
            unsafe {
                dec_ref(closure);
                dec_ref(env);
            }
        }
        assert!(!reml_runtime_std_text_string_all_v1(
            abi(""),
            std::ptr::null_mut()
        ));
        assert_eq!(PROBE_RELEASES.load(Ordering::SeqCst), releases + 4);
    }

    #[test]
    fn scalar_slices_respect_bounds_and_lossy_native_input() {
        let source = unsafe { runtime_string_to_abi("A🙂e\u{301}界") };
        assert_eq!(reml_runtime_std_text_string_char_len_v1(source), 5);
        assert_eq!(reml_runtime_std_text_len_v1(source), 5);
        let middle = reml_runtime_std_text_string_slice_v1(source, 1, 4);
        let tail = reml_runtime_std_text_string_slice_from_v1(source, 4);
        let empty = reml_runtime_std_text_string_slice_v1(source, 5, 5);
        for (start, end) in [(-1, 2), (2, 1), (0, 6), (6, 6)] {
            assert!(reml_runtime_std_text_string_slice_v1(source, start, end)
                .data
                .is_null());
        }
        for start in [-1, 6] {
            assert!(reml_runtime_std_text_string_slice_from_v1(source, start)
                .data
                .is_null());
        }
        assert!(empty.data.is_null());
        let at = reml_runtime_std_text_string_char_at_v1(source, 1);
        let char_at = reml_runtime_std_text_char_at_v1(source, 3);
        assert_eq!(runtime_text_char_from_value(at), Some('🙂'));
        assert_eq!(runtime_text_char_from_value(char_at), Some('\u{301}'));
        for index in [-1, 5] {
            assert!(reml_runtime_std_text_string_char_at_v1(source, index).is_null());
            assert!(reml_runtime_std_text_char_at_v1(source, index).is_null());
        }
        unsafe {
            reml_string_release(source);
        }
        assert_eq!(take_string(middle), "🙂e\u{301}");
        assert_eq!(take_string(tail), "界");
        unsafe {
            dec_ref(at);
            dec_ref(char_at);
        }
        let invalid = [b'A', 0xff, b'B'];
        let input = crate::parse::ffi::reml_string_t {
            data: invalid.as_ptr(),
            length: 3,
        };
        assert_eq!(reml_runtime_std_text_string_char_len_v1(input), 3);
        assert_eq!(
            take_string(reml_runtime_std_text_string_slice_v1(input, 1, 2)),
            "�"
        );
    }

    #[test]
    fn scalar_repeat_limits_classification_and_case_conversion_preserve_owned_results() {
        const LIMIT: i64 = 16 * 1024 * 1024;
        for (input, count) in [("x", -1), ("", LIMIT + 1), ("界", LIMIT / 3 + 1)] {
            assert!(reml_runtime_std_text_string_repeat_v1(abi(input), count)
                .data
                .is_null());
        }
        assert!(reml_runtime_std_text_string_repeat_v1(abi("界"), 0)
            .data
            .is_null());
        assert!(reml_runtime_std_text_string_repeat_v1(abi(""), LIMIT)
            .data
            .is_null());
        let bound = reml_runtime_std_text_string_repeat_v1(abi("x"), LIMIT);
        assert_eq!(bound.length, LIMIT);
        assert_eq!(unsafe { *bound.data }, b'x');
        assert_eq!(unsafe { *bound.data.add(LIMIT as usize - 1) }, b'x');
        unsafe {
            reml_string_release(bound);
        }
        assert_eq!(
            take_string(reml_runtime_std_text_string_repeat_v1(abi("界"), 2)),
            "界界"
        );
        let source = unsafe { runtime_string_to_abi("İßA") };
        let lower = reml_runtime_std_text_string_to_lowercase_v1(source);
        let upper = reml_runtime_std_text_string_to_uppercase_v1(source);
        let lower_legacy = reml_runtime_std_text_string_to_lowercase(source);
        let upper_legacy = reml_runtime_std_text_string_to_uppercase(source);
        unsafe {
            reml_string_release(source);
        }
        for value in [lower, lower_legacy] {
            assert_eq!(take_string(value), "i\u{307}ßa");
        }
        for value in [upper, upper_legacy] {
            assert_eq!(take_string(value), "İSSA");
        }
        let wrong = unsafe { crate::reml_box_i64(1) };
        for input in [std::ptr::null_mut(), wrong] {
            assert!(runtime_text_char_from_value(input).is_none());
            assert!(!reml_runtime_std_text_char_is_alphabetic_v1(input));
            assert!(!reml_runtime_std_text_char_is_alphanumeric_v1(input));
            assert!(!reml_runtime_std_text_char_is_digit_v1(input));
            assert!(!reml_runtime_std_text_char_is_numeric_v1(input));
            assert!(!reml_runtime_std_text_char_is_punctuation_v1(input));
            assert!(!reml_runtime_std_text_char_is_symbol_v1(input));
            assert!(!reml_runtime_std_text_char_is_whitespace_v1(input));
            assert!(!reml_runtime_std_text_char_is_xid_start_v1(input));
            assert!(!reml_runtime_std_text_char_is_xid_continue_v1(input));
            assert_eq!(reml_runtime_std_text_char_utf8_len_v1(input), 0);
            assert!(reml_runtime_std_text_from_char_v1(input).data.is_null());
        }
        let symbol = unsafe { reml_box_char('🙂' as u32) };
        assert!(reml_runtime_std_text_char_is_symbol_v1(symbol));
        assert_eq!(
            take_string(reml_runtime_std_text_from_char_v1(symbol)),
            "🙂"
        );
        unsafe {
            dec_ref(symbol);
            dec_ref(wrong);
        }
    }
}

#[export_name = "reml_std_text_empty_v1"]
pub extern "C" fn reml_runtime_std_text_empty_v1() -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi("") }
}

#[export_name = "reml_std_text_is_empty_v1"]
pub extern "C" fn reml_runtime_std_text_is_empty_v1(
    value: crate::parse::ffi::reml_string_t,
) -> bool {
    value.length <= 0
}

#[export_name = "std_u002Etext_u002Eis_empty"]
pub extern "C" fn reml_runtime_std_text_is_empty(value: crate::parse::ffi::reml_string_t) -> bool {
    value.length <= 0
}

#[export_name = "reml_std_text_contains_v1"]
pub extern "C" fn reml_runtime_std_text_contains_v1(
    text: crate::parse::ffi::reml_string_t,
    needle: crate::parse::ffi::reml_string_t,
) -> bool {
    let (text, needle) = unsafe { predicate_input_pair(text, needle) };
    text.contains(&needle)
}

#[export_name = "reml_std_text_ends_with_v1"]
pub extern "C" fn reml_runtime_std_text_ends_with_v1(
    text: crate::parse::ffi::reml_string_t,
    suffix: crate::parse::ffi::reml_string_t,
) -> bool {
    let (text, suffix) = unsafe { predicate_input_pair(text, suffix) };
    text.ends_with(&suffix)
}

#[export_name = "reml_std_text_starts_with_v1"]
pub extern "C" fn reml_runtime_std_text_starts_with_v1(
    value: crate::parse::ffi::reml_string_t,
    prefix: crate::parse::ffi::reml_string_t,
) -> bool {
    let (value, prefix) = unsafe { predicate_input_pair(value, prefix) };
    value.starts_with(&prefix)
}
// Decode owned inputs in left-to-right order and return them to the predicate caller's scope.
unsafe fn predicate_input_pair(
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> (String, String) {
    let left = unsafe { runtime_string_from_abi(left) };
    let right = unsafe { runtime_string_from_abi(right) };
    (left, right)
}

#[cfg(test)]
mod text_predicates_boundary_tests {
    use super::*;
    use crate::native_value_codec::runtime_release_string_abi;

    fn borrowed(bytes: &[u8]) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: bytes.as_ptr(),
            length: bytes.len() as i64,
        }
    }

    #[test]
    fn pair_decode_keeps_lossy_utf8_embedded_nul_and_empty_search() {
        let text = borrowed(b"a\0\xffz");
        assert!(reml_runtime_std_text_contains_v1(
            text,
            borrowed("�".as_bytes())
        ));
        assert!(reml_runtime_std_text_contains_v1(text, borrowed(b"\0")));
        assert!(reml_runtime_std_text_starts_with_v1(text, borrowed(b"a\0")));
        assert!(reml_runtime_std_text_ends_with_v1(text, borrowed(b"z")));
        assert!(!reml_runtime_std_text_ends_with_v1(text, borrowed(b"a")));
        assert!(!reml_runtime_std_text_starts_with_v1(text, borrowed(b"z")));
        for predicate in [
            reml_runtime_std_text_contains_v1,
            reml_runtime_std_text_starts_with_v1,
            reml_runtime_std_text_ends_with_v1,
        ] {
            assert!(predicate(text, borrowed(b"")));
            assert!(!predicate(borrowed(b""), borrowed(b"x")));
        }
    }

    #[test]
    fn length_only_empty_contract_differs_from_lossy_null_decode() {
        let null_positive = crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 5,
        };
        let negative = crate::parse::ffi::reml_string_t {
            data: b"x".as_ptr(),
            length: -1,
        };
        for is_empty in [
            reml_runtime_std_text_is_empty_v1,
            reml_runtime_std_text_is_empty,
        ] {
            assert!(!is_empty(null_positive));
            assert!(is_empty(negative));
            assert!(is_empty(borrowed(b"")));
        }
        for predicate in [
            reml_runtime_std_text_contains_v1,
            reml_runtime_std_text_starts_with_v1,
            reml_runtime_std_text_ends_with_v1,
        ] {
            assert!(predicate(null_positive, negative));
            assert!(predicate(borrowed(b"x"), null_positive));
        }
        unsafe {
            let empty = reml_runtime_std_text_empty_v1();
            assert!(empty.data.is_null());
            assert_eq!(empty.length, 0);
            runtime_release_string_abi(empty);
        }
    }
}
