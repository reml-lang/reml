//! `std.text.regex` の値と操作を公開 ABI で受け渡す。照合は `reml_pattern_table::regex` が行う。

use crate::diagnostic_payload_abi::runtime_build_guard_diagnostic_payload;
use crate::native_value_access::p50_record_field;
use crate::native_value_ownership::{runtime_owned_list, runtime_owned_record};
use crate::parse::ffi::reml_string_t;
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
use crate::{
    net_string_from_value, ok_result, reml_adt_new, reml_adt_payload, reml_box_bool, reml_box_i64,
    reml_box_u64, reml_foreign_owner_new, reml_foreign_owner_payload, reml_is_ctor_tag,
    reml_result_err_payload, reml_unbox_bool, reml_unbox_i64, runtime_box_string,
};
use reml_pattern_table::regex::{
    Error, ErrorKind, Options, Regex, Replacement, DEFAULT_MAX_AST_NODES,
};
use std::ffi::c_void;
use std::ops::Range;

type Value = *mut c_void;

unsafe extern "C" {
    fn reml_option_some(value: Value) -> Value;
    fn reml_option_payload(option: Value) -> Value;
}

extern "C" fn release_regex(payload: Value) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<Regex>()) });
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_options_default_v1() -> Value {
    unsafe { runtime_owned_record(vec![reml_box_bool(0), reml_box_i64(DEFAULT_MAX_AST_NODES)]) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_compile_v1(
    pattern: reml_string_t,
    options: Value,
) -> Value {
    let options = unsafe {
        Options {
            literal: reml_unbox_bool(field(options, 0)),
            max_ast_nodes: reml_unbox_i64(field(options, 1)),
        }
    };
    match unsafe { with_text(pattern, |pattern| Regex::compile(pattern, options)) } {
        Ok(regex) => {
            let payload = Box::into_raw(Box::new(regex)).cast();
            ok_result(unsafe { reml_foreign_owner_new(payload, release_regex as Value) })
        }
        Err(error) => unsafe { error_result(error) },
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_is_match_v1(
    regex: Value,
    text: reml_string_t,
) -> bool {
    unsafe { with_text(text, |text| borrow(regex).is_match(text)) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_find_v1(regex: Value, text: reml_string_t) -> Value {
    unsafe { with_text(text, |text| option_match(text, borrow(regex).find(text))) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_captures_v1(
    regex: Value,
    text: reml_string_t,
) -> Value {
    unsafe {
        with_text(text, |text| {
            let Some(groups) = borrow(regex).captures(text) else {
                return std::ptr::null_mut();
            };
            let groups = groups
                .into_iter()
                .map(|group| option_match(text, group))
                .collect();
            reml_option_some(runtime_owned_record(vec![runtime_owned_list(groups)]))
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_replace_v1(
    regex: Value,
    text: reml_string_t,
    replacement: Value,
    limit: Value,
) -> Value {
    unsafe {
        let template = net_string_from_value(reml_adt_payload(replacement))
            .expect("a Replacement holds a string");
        let replacement = if reml_is_ctor_tag(replacement, 0) {
            Replacement::Literal(&template)
        } else {
            Replacement::Expand(&template)
        };
        let limit = (!limit.is_null()).then(|| reml_unbox_i64(reml_option_payload(limit)) as u64);
        match with_text(text, |text| borrow(regex).replace(text, replacement, limit)) {
            Ok(replaced) => ok_result(runtime_box_string(&replaced)),
            Err(error) => error_result(error),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_text_regex_to_diagnostic_v1(error: Value) -> Value {
    unsafe {
        let kind = (0..)
            .map_while(ErrorKind::from_tag)
            .find(|kind| reml_is_ctor_tag(field(error, 0), kind.parts().1))
            .expect("a RegexError holds a RegexErrorKind");
        runtime_build_guard_diagnostic_payload(&GuardDiagnostic {
            code: kind.diagnostic_code(),
            domain: "text",
            severity: DiagnosticSeverity::Error,
            message: net_string_from_value(field(error, 1)).expect("a RegexError holds a message"),
            notes: Vec::new(),
            extensions: serde_json::Map::new(),
            audit_metadata: serde_json::Map::new(),
        })
    }
}

unsafe fn borrow<'a>(owner: Value) -> &'a Regex {
    unsafe { &*reml_foreign_owner_payload(owner).cast() }
}

unsafe fn field(record: Value, index: usize) -> Value {
    p50_record_field(record, index, 2).expect("a regex record has two fields")
}

unsafe fn with_text<T>(text: reml_string_t, read: impl FnOnce(&str) -> T) -> T {
    let input = crate::abi::AbiStrInput::new(text.data, text.length);
    read(unsafe { input.decode_utf8() }.expect("a Reml string is UTF-8"))
}

unsafe fn option_match(text: &str, range: Option<Range<usize>>) -> Value {
    range.map_or(std::ptr::null_mut(), |range| unsafe {
        reml_option_some(runtime_owned_record(vec![
            reml_box_u64(range.end as u64),
            reml_box_u64(range.start as u64),
            runtime_box_string(&text[range]),
        ]))
    })
}

unsafe fn error_result(error: Error) -> Value {
    unsafe {
        reml_result_err_payload(runtime_owned_record(vec![
            reml_adt_new(error.kind.parts().1, std::ptr::null_mut()),
            runtime_box_string(&error.message),
        ]))
    }
}
