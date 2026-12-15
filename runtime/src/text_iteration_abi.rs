//! Owned text list and iterator construction, borrowed join limits, and native ownership.
use crate::collections_iter_owner::{
    runtime_box_iter_values_owned, runtime_iter_values_from_input,
};
use crate::collections_error_abi::runtime_collect_error;
use crate::text_scalar_abi::runtime_text_char_from_value;
use crate::text_unicode_error_abi::p50_text_unicode_error_result;
use crate::{
    dec_ref, net_string_from_value, reml_box_char, reml_box_i64, reml_call_propagating,
    reml_panic_generation, reml_result_ok_payload, reml_tuple_from, runtime_box_string,
    runtime_list_push_back_owned_local, runtime_string_from_abi, runtime_string_to_abi,
    List_u002Eempty, List_u002Eiter,
};
use reml_contracts::stdlib::v3::collect_error_kind_tag;
use reml_text_core::generate::{generate, CapacityError, GenerateError};
use reml_text_core::join;
use std::ffi::c_void;

fn runtime_text_split_parts(source: &str, separator: &str) -> Vec<String> {
    if separator.is_empty() {
        source.chars().map(|scalar| scalar.to_string()).collect()
    } else {
        source.split(separator).map(str::to_owned).collect()
    }
}

fn runtime_text_char_list(source: &str) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for scalar in source.chars() {
        let boxed = unsafe { reml_box_char(scalar as u32) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }
    list
}

fn runtime_text_split_list(source: &str, separator: &str) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for part in runtime_text_split_parts(source, separator) {
        let boxed = unsafe { runtime_box_string(&part) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }
    list
}

fn runtime_text_iter_from_owned_list(list: *mut c_void) -> *mut c_void {
    let iter = unsafe { List_u002Eiter(list) };
    unsafe { dec_ref(list) };
    iter
}

fn runtime_text_owned_iter(parts: impl IntoIterator<Item = String>) -> *mut c_void {
    let values = parts
        .into_iter()
        .map(|part| unsafe { runtime_box_string(&part) })
        .collect();
    runtime_box_iter_values_owned(values)
}

#[export_name = "std_u002Etext_u002Esplit_whitespace"]
pub extern "C" fn reml_runtime_std_text_split_whitespace(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    let mut list = unsafe { List_u002Eempty() };
    for token in source.split_whitespace() {
        let boxed = unsafe { runtime_box_string(token) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }
    list
}

#[export_name = "reml_std_text_join_v1"]
pub extern "C" fn reml_runtime_std_text_join_v1(
    parts: *mut c_void,
    separator: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let Some(parts) = (unsafe { runtime_iter_values_from_input(parts) }) else {
        return unsafe { p50_text_unicode_error_result(4, join::INVALID_ITER, None, join::PHASE) };
    };
    let separator = unsafe { runtime_string_from_abi(separator) };
    let mut rendered = String::new();
    if let Err(error) = join_parts_into(&mut rendered, parts, &separator) {
        return error;
    }
    unsafe { reml_result_ok_payload(runtime_box_string(&rendered)) }
}

#[export_name = "reml_std_text_generate_v1"]
pub unsafe extern "C" fn reml_runtime_std_text_generate_v1(
    count: i64,
    init: *mut c_void,
) -> *mut c_void {
    enum InitError {
        Panic,
        InvalidScalar,
    }

    let before = unsafe { reml_panic_generation() };
    let text = generate(i128::from(count), |index| {
        let argument = unsafe { reml_box_i64(index) };
        let mut args = [argument];
        let value = unsafe { reml_call_propagating(init, 1, args.as_mut_ptr()) };
        let scalar = runtime_text_char_from_value(value);
        unsafe {
            dec_ref(value);
            dec_ref(argument);
        }
        if unsafe { reml_panic_generation() } != before {
            return Err(InitError::Panic);
        }
        scalar.ok_or(InitError::InvalidScalar)
    });
    let (kind, message) = match text {
        Ok(text) => {
            let boxed = unsafe { runtime_box_string(&text) };
            if !boxed.is_null() {
                return unsafe { reml_result_ok_payload(boxed) };
            }
            CapacityError::Allocation.collect_failure()
        }
        Err(GenerateError::Capacity(error)) => error.collect_failure(),
        Err(GenerateError::Callback(InitError::Panic)) => return std::ptr::null_mut(),
        Err(GenerateError::Callback(InitError::InvalidScalar)) => {
            ("InvalidEncoding", "初期化関数は char を返す必要があります")
        }
    };
    let tag = collect_error_kind_tag(kind).expect("標準 CollectErrorKind");
    unsafe { runtime_collect_error(tag, message) }
}

#[export_name = "reml_std_text_lines_v1"]
pub extern "C" fn reml_runtime_std_text_lines_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    runtime_text_owned_iter(text.lines().map(str::to_owned))
}

#[export_name = "reml_std_text_split_v1"]
pub extern "C" fn reml_runtime_std_text_split_v1(
    text: crate::parse::ffi::reml_string_t,
    separator: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    reml_runtime_std_text_split(text, separator)
}

#[export_name = "reml_std_text_split_once_v1"]
pub extern "C" fn reml_runtime_std_text_split_once_v1(
    text: crate::parse::ffi::reml_string_t,
    separator: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    let separator = unsafe { runtime_string_from_abi(separator) };
    let Some((left, right)) = text.split_once(&separator) else {
        return std::ptr::null_mut();
    };
    let mut fields = [unsafe { runtime_box_string(left) }, unsafe {
        runtime_box_string(right)
    }];
    let pair = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    pair
}

#[export_name = "reml_std_text_trim_v1"]
pub extern "C" fn reml_runtime_std_text_trim_v1(
    text: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    reml_runtime_std_text_trim(text)
}

#[export_name = "reml_std_text_unicode_chars_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_chars_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    reml_runtime_std_text_unicode_chars(text)
}

#[export_name = "reml_std_text_unicode_graphemes_v1"]
pub extern "C" fn reml_runtime_std_text_unicode_graphemes_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    runtime_text_owned_iter(
        unicode_segmentation::UnicodeSegmentation::graphemes(text.as_str(), true)
            .map(str::to_owned),
    )
}

#[export_name = "reml_std_text_string_chars"]
pub extern "C" fn reml_runtime_std_text_string_chars(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    runtime_text_char_list(&source)
}

#[export_name = "reml_std_text_unicode_chars"]
pub extern "C" fn reml_runtime_std_text_unicode_chars(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    runtime_text_iter_from_owned_list(runtime_text_char_list(&source))
}

#[export_name = "reml_std_text_string_split"]
pub extern "C" fn reml_runtime_std_text_string_split(
    value: crate::parse::ffi::reml_string_t,
    separator: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    let separator = unsafe { runtime_string_from_abi(separator) };
    runtime_text_split_list(&source, &separator)
}

#[export_name = "reml_std_text_split"]
pub extern "C" fn reml_runtime_std_text_split(
    value: crate::parse::ffi::reml_string_t,
    separator: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    let separator = unsafe { runtime_string_from_abi(separator) };
    runtime_text_iter_from_owned_list(runtime_text_split_list(&source, &separator))
}

#[export_name = "reml_std_text_trim"]
pub extern "C" fn reml_runtime_std_text_trim(
    value: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    let source = unsafe { runtime_string_from_abi(value) };
    unsafe { runtime_string_to_abi(source.trim()) }
}

#[export_name = "reml_std_text_split_whitespace_v1"]
pub extern "C" fn reml_runtime_std_text_split_whitespace_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    reml_runtime_std_text_split_whitespace(value)
}

// Consume the snapshot vector in the original iterator scope. Keep each owned part alive through error construction.
fn join_parts_into(
    rendered: &mut String,
    parts: Vec<*mut c_void>,
    separator: &str,
) -> Result<(), *mut c_void> {
    for (index, part) in parts.into_iter().enumerate() {
        let Some(part) = (unsafe { net_string_from_value(part) }) else {
            return Err(unsafe {
                p50_text_unicode_error_result(4, join::INVALID_PART, Some(index), join::PHASE)
            });
        };
        let separator = if index == 0 { "" } else { separator };
        if let Err(limit) = join::append_part(rendered, separator, &part) {
            return Err(unsafe {
                p50_text_unicode_error_result(6, join::LIMIT_MESSAGE, limit.offset(), join::PHASE)
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod text_iteration_boundary_tests {
    use super::*;
    use crate::{
        inc_ref, net_field_ptr, reml_adt_payload, reml_is_ctor_tag, reml_string_release,
        reml_unbox_char, reml_unbox_i64, RemlTuple, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn abi(s: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: s.as_ptr(),
            length: s.len() as i64,
        }
    }
    fn iter_text(iter: *mut c_void) -> Vec<String> {
        unsafe { runtime_iter_values_from_input(iter) }
            .expect("owned iter")
            .into_iter()
            .map(|p| unsafe { net_string_from_value(p) }.expect("text"))
            .collect()
    }
    fn list_text(list: *mut c_void) -> Vec<String> {
        unsafe { crate::runtime_collect_ptr_list(list) }
            .into_iter()
            .map(|p| unsafe { net_string_from_value(p) }.expect("text"))
            .collect()
    }
    fn join_error(result: *mut c_void, kind: i32, offset: Option<i64>, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let record = unsafe { reml_adt_payload(result) };
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(record, 0), kind) });
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(record, 1)) }.as_deref(),
            Some(message)
        );
        let actual_offset = net_field_ptr(record, 2);
        assert_eq!(
            if actual_offset.is_null() {
                None
            } else {
                Some(unsafe { reml_unbox_i64(actual_offset) })
            },
            offset
        );
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(record, 3)) }.as_deref(),
            Some("std.text.join")
        );
    }

    #[test]
    fn text_lists_and_iterators_own_split_scalars_independently() {
        let source = unsafe { runtime_string_to_abi("a🙂🙂b") };
        let separator = unsafe { runtime_string_to_abi("🙂") };
        let list = reml_runtime_std_text_string_chars(source);
        let chars = reml_runtime_std_text_unicode_chars(source);
        let canonical = reml_runtime_std_text_unicode_chars_v1(source);
        let split_list = reml_runtime_std_text_string_split(source, separator);
        let split_iter = reml_runtime_std_text_split(source, separator);
        let split_canonical = reml_runtime_std_text_split_v1(source, separator);
        let scalar_split = reml_runtime_std_text_split(source, abi(""));
        let pair = reml_runtime_std_text_split_once_v1(source, separator);
        assert!(reml_runtime_std_text_split_once_v1(source, abi("missing")).is_null());
        unsafe {
            reml_string_release(source);
            reml_string_release(separator);
        }
        let values = unsafe { crate::runtime_collect_ptr_list(list) };
        let got: String = values
            .iter()
            .map(|p| char::from_u32(unsafe { reml_unbox_char(*p) }).unwrap())
            .collect();
        assert_eq!(got, "a🙂🙂b");
        unsafe {
            dec_ref(list);
        }
        for owner in [chars, canonical] {
            let values = unsafe { runtime_iter_values_from_input(owner) }.expect("char iter");
            let got: String = values
                .into_iter()
                .map(|p| char::from_u32(unsafe { reml_unbox_char(p) }).unwrap())
                .collect();
            assert_eq!(got, "a🙂🙂b");
            unsafe {
                dec_ref(owner);
            }
        }
        assert_eq!(list_text(split_list), ["a", "", "b"]);
        unsafe {
            dec_ref(split_list);
        }
        for owner in [split_iter, split_canonical] {
            assert_eq!(iter_text(owner), ["a", "", "b"]);
            unsafe {
                dec_ref(owner);
            }
        }
        assert_eq!(iter_text(scalar_split), ["a", "🙂", "🙂", "b"]);
        let pair_layout = unsafe { &*pair.cast::<RemlTuple>() };
        assert_eq!(pair_layout.len, 2);
        let first = unsafe { *pair_layout.items };
        let second = unsafe { *pair_layout.items.add(1) };
        unsafe {
            inc_ref(second);
        }
        assert_eq!(
            unsafe { net_string_from_value(first) }.as_deref(),
            Some("a")
        );
        unsafe {
            dec_ref(pair);
        }
        assert_eq!(
            unsafe { net_string_from_value(second) }.as_deref(),
            Some("🙂b")
        );
        unsafe {
            dec_ref(second);
            dec_ref(scalar_split);
        }
    }

    #[test]
    fn line_grapheme_whitespace_and_trim_operations_handle_unicode_and_empty_input() {
        let source = unsafe { runtime_string_to_abi("e\u{301}\r\n👩‍💻\n") };
        let lines = reml_runtime_std_text_lines_v1(source);
        let graphemes = reml_runtime_std_text_unicode_graphemes_v1(source);
        unsafe {
            reml_string_release(source);
        }
        assert_eq!(iter_text(lines), ["e\u{301}", "👩‍💻"]);
        assert_eq!(iter_text(graphemes), ["e\u{301}", "\r\n", "👩‍💻", "\n"]);
        unsafe {
            dec_ref(lines);
            dec_ref(graphemes);
        }
        let source = unsafe { runtime_string_to_abi("\u{2003}alpha\u{3000}β\t") };
        let words = reml_runtime_std_text_split_whitespace(source);
        let canonical = reml_runtime_std_text_split_whitespace_v1(source);
        let trimmed = reml_runtime_std_text_trim(source);
        let canonical_trim = reml_runtime_std_text_trim_v1(source);
        unsafe {
            reml_string_release(source);
        }
        assert_eq!(list_text(words), ["alpha", "β"]);
        unsafe {
            dec_ref(words);
        }
        assert_eq!(list_text(canonical), ["alpha", "β"]);
        unsafe {
            dec_ref(canonical);
        }
        for output in [trimmed, canonical_trim] {
            assert_eq!(unsafe { runtime_string_from_abi(output) }, "alpha\u{3000}β");
            unsafe {
                reml_string_release(output);
            }
        }
        assert!(reml_runtime_std_text_split_whitespace(abi("")).is_null());
        assert!(reml_runtime_std_text_string_chars(abi("")).is_null());
        let empty = reml_runtime_std_text_lines_v1(abi(""));
        assert!(iter_text(empty).is_empty());
        unsafe {
            dec_ref(empty);
        }
    }

    #[test]
    fn text_join_preserves_borrows_and_reports_mixed_types_and_byte_limit_offsets() {
        let parts =
            runtime_box_iter_values_owned(vec![unsafe { runtime_box_string("α") }, unsafe {
                runtime_box_string("🙂")
            }]);
        let separator = unsafe { runtime_string_to_abi("|") };
        let result = reml_runtime_std_text_join_v1(parts, separator);
        unsafe {
            reml_string_release(separator);
            dec_ref(parts);
        }
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        assert_eq!(
            unsafe { net_string_from_value(reml_adt_payload(result)) }.as_deref(),
            Some("α|🙂")
        );
        unsafe {
            dec_ref(result);
        }
        let empty = runtime_box_iter_values_owned(Vec::new());
        let result = reml_runtime_std_text_join_v1(empty, abi("ignored"));
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        assert_eq!(
            unsafe { net_string_from_value(reml_adt_payload(result)) }.as_deref(),
            Some("")
        );
        unsafe {
            dec_ref(result);
            dec_ref(empty);
        }
        let null_empty = reml_runtime_std_text_join_v1(std::ptr::null_mut(), abi("|"));
        assert!(unsafe { reml_is_ctor_tag(null_empty, RESULT_TAG_OK) });
        assert_eq!(
            unsafe { net_string_from_value(reml_adt_payload(null_empty)) }.as_deref(),
            Some("")
        );
        unsafe {
            dec_ref(null_empty);
        }
        let invalid = unsafe { crate::reml_box_i64(4) };
        let rejected = reml_runtime_std_text_join_v1(invalid, abi("|"));
        join_error(rejected, 4, None, "join expects Iter<Text>");
        unsafe {
            dec_ref(rejected);
            dec_ref(invalid);
        }
        let mixed = runtime_box_iter_values_owned(vec![
            unsafe { runtime_box_string("first") },
            unsafe { crate::reml_box_i64(4) },
            unsafe { runtime_box_string("last") },
        ]);
        let result = reml_runtime_std_text_join_v1(mixed, abi("|"));
        join_error(
            result,
            4,
            Some(1),
            "join iterator contains a non-text value",
        );
        assert_eq!(
            unsafe { runtime_iter_values_from_input(mixed) }
                .unwrap()
                .len(),
            3
        );
        unsafe {
            dec_ref(result);
            dec_ref(mixed);
        }
        const LIMIT: usize = 16 * 1024 * 1024;
        let input = "x".repeat(LIMIT);
        let parts =
            runtime_box_iter_values_owned(vec![unsafe { runtime_box_string(&input) }, unsafe {
                runtime_box_string("")
            }]);
        let valid = reml_runtime_std_text_join_v1(parts, abi(""));
        assert!(unsafe { reml_is_ctor_tag(valid, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(valid) };
        assert_eq!(
            unsafe { crate::reml_unbox_string(payload) }.length,
            LIMIT as i64
        );
        unsafe {
            dec_ref(valid);
        }
        let invalid = reml_runtime_std_text_join_v1(parts, abi("|"));
        join_error(
            invalid,
            6,
            Some(LIMIT as i64),
            "joined text exceeds the portable byte limit",
        );
        unsafe {
            dec_ref(invalid);
            dec_ref(parts);
        }
    }
}
