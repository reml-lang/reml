use std::ffi::{c_void, CString};

use reml_runtime::parse_ffi::reml_string_t;
use reml_runtime::test::{assert_snapshot_with, take_test_diagnostics, SnapshotPolicy};

#[path = "../src/test_threads.rs"]
mod test_threads;

const RESULT_TAG_OK: i32 = 0;
const RESULT_TAG_ERR: i32 = 1;

unsafe extern "C" {
    fn reml_is_ctor_tag(ptr: *mut c_void, tag: i32) -> bool;
    fn reml_adt_payload(ptr: *mut c_void) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_field_access(target: *mut c_void, field: *const i8) -> *mut c_void;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_box_string(value: reml_string_t) -> *mut c_void;
    fn reml_unbox_string(ptr: *mut c_void) -> reml_string_t;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_array_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_tuple_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    fn reml_result_ok_payload(payload: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_parse_symbol"]
    fn reml_parse_symbol(
        space: *mut reml_runtime::parse_ffi::reml_parse_parser_t,
        token: *const reml_string_t,
    ) -> *mut reml_runtime::parse_ffi::reml_parse_parser_t;
    #[link_name = "reml_std_parse_space"]
    fn reml_parse_space() -> *mut reml_runtime::parse_ffi::reml_parse_parser_t;
    #[link_name = "reml_std_parse_parser_release"]
    fn reml_parse_parser_release(parser: *mut reml_runtime::parse_ffi::reml_parse_parser_t);
    #[link_name = "reml_std_parse_int10_v1"]
    fn parse_int10() -> *mut reml_runtime::parse_ffi::reml_parse_parser_t;
    #[link_name = "reml_std_parse_ok_value"]
    fn reml_parse_ok_value(value: *mut c_void)
        -> *mut reml_runtime::parse_ffi::reml_parse_parser_t;
}

fn reml_str(text: &str) -> (CString, reml_string_t) {
    let value = CString::new(text).expect("string should not contain NUL");
    let reml = reml_string_t {
        data: value.as_ptr() as *const u8,
        length: text.len() as i64,
    };
    (value, reml)
}

fn decode_ok_payload(result: *mut c_void) -> *mut c_void {
    assert!(
        unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) },
        "result should be Ok"
    );
    unsafe { reml_adt_payload(result) }
}

fn decode_err_message(result: *mut c_void) -> Option<String> {
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
        return None;
    }
    let payload = unsafe { reml_adt_payload(result) };
    if payload.is_null() {
        return None;
    }
    let message = unsafe { reml_field_access(payload, c"0".as_ptr()) };
    if message.is_null() {
        return None;
    }
    let raw = unsafe { reml_unbox_string(message) };
    if raw.data.is_null() || raw.length <= 0 {
        return Some(String::new());
    }
    let bytes = unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}

extern "C" fn identity_renderer(
    _env: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1, "identity renderer should receive one argument");
    assert!(!argv.is_null(), "identity renderer argv should not be null");
    unsafe { *argv }
}

extern "C" fn rebox_identity_renderer(
    _env: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(
        argc, 1,
        "rebox identity renderer should receive one argument"
    );
    assert!(
        !argv.is_null(),
        "rebox identity renderer argv should not be null"
    );
    let value = unsafe { *argv };
    assert!(
        !value.is_null(),
        "rebox identity renderer value should not be null"
    );
    let raw = unsafe { reml_unbox_string(value) };
    unsafe { reml_box_string(raw) }
}

extern "C" fn fuzz_ok_callback(
    _env: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1, "fuzz ok callback should receive one argument");
    assert!(!argv.is_null(), "fuzz ok callback argv should not be null");
    let unit = reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    unsafe { reml_result_ok_payload(reml_box_string(unit)) }
}

fn boxed_static_str(text: &'static str) -> *mut c_void {
    let value = reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    };
    unsafe { reml_box_string(value) }
}

fn table_case_record(input: &'static str, expected: &'static str) -> *mut c_void {
    let mut fields = [boxed_static_str(expected), boxed_static_str(input)];
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

fn table_case_array() -> *mut c_void {
    let mut items = [
        table_case_record("alpha", "alpha"),
        table_case_record("beta", "beta"),
    ];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn fuzz_seed_array() -> *mut c_void {
    let mut items = [
        unsafe { reml_box_i64(b's' as i64) },
        unsafe { reml_box_i64(b'e' as i64) },
        unsafe { reml_box_i64(b'e' as i64) },
        unsafe { reml_box_i64(b'd' as i64) },
    ];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn fuzz_config_record() -> *mut c_void {
    let mut fields = [
        unsafe { reml_box_i64(8) },
        unsafe { reml_box_i64(4) },
        fuzz_seed_array(),
    ];
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

fn test_parser_error_expectation_record(code: &'static str) -> *mut c_void {
    let offset_ctor = unsafe { reml_adt_new(0, reml_box_i64(0)) };
    let mut fields = [offset_ctor, boxed_static_str(code)];
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

fn test_parser_case_array(code: &'static str) -> *mut c_void {
    let error_expect = unsafe { reml_adt_new(0, test_parser_error_expectation_record(code)) };
    let mut case_fields = [error_expect, boxed_static_str("y")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_any_case_array() -> *mut c_void {
    let any_ctor = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let ast_expect = unsafe { reml_adt_new(1, any_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_exact_int_case_array() -> *mut c_void {
    let exact_ctor = unsafe { reml_adt_new(1, reml_box_i64(1)) };
    let ast_expect = unsafe { reml_adt_new(0, exact_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_pattern_int_case_array() -> *mut c_void {
    let pattern_ctor = unsafe { reml_adt_new(2, boxed_static_str("1")) };
    let ast_expect = unsafe { reml_adt_new(0, pattern_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_list_pattern_int_case_array() -> *mut c_void {
    let pattern_ctor = unsafe { reml_adt_new(2, boxed_static_str("1")) };
    let mut nested_items = [pattern_ctor];
    let list_payload =
        unsafe { reml_array_from(nested_items.len() as i64, nested_items.as_mut_ptr()) };
    let list_ctor = unsafe { reml_adt_new(3, list_payload) };
    let ast_expect = unsafe { reml_adt_new(0, list_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_record_tag_only_case_array() -> *mut c_void {
    let pattern_ctor = unsafe { reml_adt_new(2, boxed_static_str("\"expr\"")) };
    let mut pair_items = [boxed_static_str("0"), pattern_ctor];
    let pair = unsafe { reml_tuple_from(pair_items.len() as i64, pair_items.as_mut_ptr()) };
    let mut record_fields = [pair];
    let record_payload =
        unsafe { reml_array_from(record_fields.len() as i64, record_fields.as_mut_ptr()) };
    let record_ctor = unsafe { reml_adt_new(4, record_payload) };
    let ast_expect = unsafe { reml_adt_new(0, record_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_record_items_list_pattern_case_array() -> *mut c_void {
    let pattern_ctor = unsafe { reml_adt_new(2, boxed_static_str("Ctor0(Ctor2(1), Ctor2(2))")) };
    let mut nested_items = [pattern_ctor];
    let list_payload =
        unsafe { reml_array_from(nested_items.len() as i64, nested_items.as_mut_ptr()) };
    let list_ctor = unsafe { reml_adt_new(3, list_payload) };
    let mut pair_items = [boxed_static_str("0"), list_ctor];
    let pair = unsafe { reml_tuple_from(pair_items.len() as i64, pair_items.as_mut_ptr()) };
    let mut record_fields = [pair];
    let record_payload =
        unsafe { reml_array_from(record_fields.len() as i64, record_fields.as_mut_ptr()) };
    let record_ctor = unsafe { reml_adt_new(4, record_payload) };
    let ast_expect = unsafe { reml_adt_new(0, record_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

fn test_parser_ast_record_tag_items_case_array() -> *mut c_void {
    let items_pattern = unsafe { reml_adt_new(2, boxed_static_str("Ctor0(Ctor2(1), Ctor2(2))")) };
    let mut nested_items = [items_pattern];
    let list_payload =
        unsafe { reml_array_from(nested_items.len() as i64, nested_items.as_mut_ptr()) };
    let list_ctor = unsafe { reml_adt_new(3, list_payload) };
    let mut items_pair_fields = [boxed_static_str("0"), list_ctor];
    let items_pair = unsafe {
        reml_tuple_from(
            items_pair_fields.len() as i64,
            items_pair_fields.as_mut_ptr(),
        )
    };

    let tag_pattern = unsafe { reml_adt_new(2, boxed_static_str("\"expr\"")) };
    let mut tag_pair_fields = [boxed_static_str("1"), tag_pattern];
    let tag_pair =
        unsafe { reml_tuple_from(tag_pair_fields.len() as i64, tag_pair_fields.as_mut_ptr()) };

    let mut record_fields = [items_pair, tag_pair];
    let record_payload =
        unsafe { reml_array_from(record_fields.len() as i64, record_fields.as_mut_ptr()) };
    let record_ctor = unsafe { reml_adt_new(4, record_payload) };
    let ast_expect = unsafe { reml_adt_new(0, record_ctor) };
    let mut case_fields = [ast_expect, boxed_static_str("ignored")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) }
}

#[test]
fn std_tools_test_assert_snapshot_facade_verifies_recorded_snapshot() {
    let _ = take_test_diagnostics();

    let snapshot_name = "std_tools_test_assert_snapshot_facade_runtime_owner";
    let snapshot_value = "alpha";
    assert_snapshot_with(SnapshotPolicy::record(), snapshot_name, snapshot_value)
        .expect("record mode should seed the in-memory snapshot store");

    let (_name_owned, name) = reml_str(snapshot_name);
    let (_actual_owned, actual) = reml_str(snapshot_value);
    let result = reml_runtime::std_tools_test_assert_snapshot(name, actual);
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "unit payload should use the canonical empty string representation"
    );
    assert_eq!(payload_text.length, 0);
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_assert_snapshot_facade_rejects_missing_snapshot_in_verify_mode() {
    let _ = take_test_diagnostics();

    let snapshot_name = "std_tools_test_assert_snapshot_facade_fresh_name";
    let snapshot_value = "alpha";
    let (_name_owned, name) = reml_str(snapshot_name);
    let (_actual_owned, actual) = reml_str(snapshot_value);
    let result = reml_runtime::std_tools_test_assert_snapshot(name, actual);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    assert_eq!(take_test_diagnostics().len(), 1);
}

#[test]
fn std_tools_test_table_test_facade_accepts_str_cases_with_identity_renderer() {
    let _ = take_test_diagnostics();

    let renderer =
        unsafe { reml_closure_new(std::ptr::null_mut(), identity_renderer as *mut c_void) };
    assert!(
        !renderer.is_null(),
        "table_test identity renderer closure should be created"
    );

    let cases = table_case_array();
    assert!(!cases.is_null(), "table_test case array should be created");

    let result = reml_runtime::std_tools_test_table_test(cases, renderer);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("table_test should succeed, got Err: {message}");
    }
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "table_test success path should keep the canonical unit payload"
    );
    assert_eq!(payload_text.length, 0);
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_table_test_facade_accepts_str_cases_with_rebox_identity_renderer() {
    let _ = take_test_diagnostics();

    let renderer =
        unsafe { reml_closure_new(std::ptr::null_mut(), rebox_identity_renderer as *mut c_void) };
    assert!(
        !renderer.is_null(),
        "table_test rebox identity renderer closure should be created"
    );

    let cases = table_case_array();
    assert!(!cases.is_null(), "table_test case array should be created");

    let result = reml_runtime::std_tools_test_table_test(cases, renderer);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("table_test rebox identity should succeed, got Err: {message}");
    }
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "table_test rebox success path should keep the canonical unit payload"
    );
    assert_eq!(payload_text.length, 0);
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_fuzz_bytes_facade_accepts_basic_success_config() {
    let _ = take_test_diagnostics();

    let callback =
        unsafe { reml_closure_new(std::ptr::null_mut(), fuzz_ok_callback as *mut c_void) };
    assert!(
        !callback.is_null(),
        "fuzz_bytes callback closure should be created"
    );

    let config = fuzz_config_record();
    assert!(
        !config.is_null(),
        "fuzz_bytes config record should be created"
    );

    let result = reml_runtime::std_tools_test_fuzz_bytes(config, callback);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("fuzz_bytes should succeed, got Err: {message}");
    }
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "fuzz_bytes success path should keep the canonical unit payload"
    );
    assert_eq!(payload_text.length, 0);
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_error_expectation_case() {
    let _ = take_test_diagnostics();

    let (_token_owned, token) = reml_str("x");
    let space = unsafe { reml_parse_space() };
    assert!(
        !space.is_null(),
        "test_parser space parser should be created"
    );
    let parser = unsafe { reml_parse_symbol(space, &token) };
    assert!(!parser.is_null(), "test_parser parser should be created");

    let cases = test_parser_case_array("parser.syntax.expected_tokens");
    assert!(!cases.is_null(), "test_parser case array should be created");

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser should succeed, got Err: {message}");
    }
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "test_parser success path should keep the canonical unit payload"
    );
    assert_eq!(payload_text.length, 0);
    unsafe {
        reml_parse_parser_release(parser);
        reml_parse_parser_release(space);
    }
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_error_expectation_case_for_int10() {
    let _ = take_test_diagnostics();

    let parser = unsafe { parse_int10() };
    assert!(
        !parser.is_null(),
        "test_parser int10 parser should be created"
    );

    let cases = test_parser_case_array("parser.syntax.error");
    assert!(!cases.is_null(), "test_parser case array should be created");

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser int10 should succeed, got Err: {message}");
    }
    let payload = decode_ok_payload(result);
    let payload_text = unsafe { reml_unbox_string(payload) };

    assert!(
        payload_text.data.is_null(),
        "test_parser int10 success path should keep the canonical unit payload"
    );
    assert_eq!(payload_text.length, 0);
    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_generated_like_offset_tag() {
    let _ = take_test_diagnostics();

    let parser = unsafe { parse_int10() };
    assert!(
        !parser.is_null(),
        "test_parser int10 parser should be created for generated-like offset tag"
    );

    let offset_ctor = unsafe { reml_adt_new(1, reml_box_i64(0)) };
    let mut error_fields = [offset_ctor, boxed_static_str("parser.syntax.error")];
    let error_payload =
        unsafe { reml_record_from(error_fields.len() as i64, error_fields.as_mut_ptr()) };
    let error_expect = unsafe { reml_adt_new(0, error_payload) };
    let mut case_fields = [error_expect, boxed_static_str("y")];
    let case = unsafe { reml_record_from(case_fields.len() as i64, case_fields.as_mut_ptr()) };
    let mut items = [case];
    let cases = unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) };

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser generated-like offset tag should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_any_case() {
    let _ = take_test_diagnostics();

    let parser = unsafe { reml_parse_ok_value(reml_box_i64(1)) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created"
    );

    let cases = test_parser_ast_any_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-any case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-any should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_exact_int_case() {
    let _ = take_test_diagnostics();

    let parser = unsafe { reml_parse_ok_value(reml_box_i64(1)) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-exact-int"
    );

    let cases = test_parser_ast_exact_int_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-exact-int case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-exact-int should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_pattern_int_case() {
    let _ = take_test_diagnostics();

    let parser = unsafe { reml_parse_ok_value(reml_box_i64(1)) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-pattern-int"
    );

    let cases = test_parser_ast_pattern_int_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-pattern-int case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-pattern-int should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_list_pattern_int_case() {
    let _ = take_test_diagnostics();

    let mut parser_items = [unsafe { reml_box_i64(1) }];
    let parser_value =
        unsafe { reml_array_from(parser_items.len() as i64, parser_items.as_mut_ptr()) };
    let parser = unsafe { reml_parse_ok_value(parser_value) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-list-pattern-int"
    );

    let cases = test_parser_ast_list_pattern_int_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-list-pattern-int case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-list-pattern-int should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_record_tag_only_case() {
    let _ = take_test_diagnostics();

    let mut parser_fields = [boxed_static_str("expr")];
    let parser_value =
        unsafe { reml_record_from(parser_fields.len() as i64, parser_fields.as_mut_ptr()) };
    let parser = unsafe { reml_parse_ok_value(parser_value) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-record-tag-only"
    );

    let cases = test_parser_ast_record_tag_only_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-record-tag-only case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-record-tag-only should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_record_items_list_pattern_case() {
    let _ = take_test_diagnostics();

    let lhs = unsafe { reml_adt_new(2, reml_box_i64(1)) };
    let rhs = unsafe { reml_adt_new(2, reml_box_i64(2)) };
    let mut add_items = [lhs, rhs];
    let add_value = unsafe { reml_adt_new(0, reml_tuple_from(2, add_items.as_mut_ptr())) };
    let mut items_array = [add_value];
    let items_value =
        unsafe { reml_array_from(items_array.len() as i64, items_array.as_mut_ptr()) };
    let mut parser_fields = [items_value, boxed_static_str("expr")];
    let parser_value =
        unsafe { reml_record_from(parser_fields.len() as i64, parser_fields.as_mut_ptr()) };
    let parser = unsafe { reml_parse_ok_value(parser_value) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-record-items-list-pattern"
    );

    let cases = test_parser_ast_record_items_list_pattern_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-record-items-list-pattern case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-record-items-list-pattern should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}

#[test]
fn std_tools_test_test_parser_facade_accepts_ast_record_tag_items_case() {
    let _ = take_test_diagnostics();

    let lhs = unsafe { reml_adt_new(2, reml_box_i64(1)) };
    let rhs = unsafe { reml_adt_new(2, reml_box_i64(2)) };
    let mut add_items = [lhs, rhs];
    let add_value = unsafe { reml_adt_new(0, reml_tuple_from(2, add_items.as_mut_ptr())) };
    let mut items_array = [add_value];
    let items_value =
        unsafe { reml_array_from(items_array.len() as i64, items_array.as_mut_ptr()) };
    let mut parser_fields = [items_value, boxed_static_str("expr")];
    let parser_value =
        unsafe { reml_record_from(parser_fields.len() as i64, parser_fields.as_mut_ptr()) };
    let parser = unsafe { reml_parse_ok_value(parser_value) };
    assert!(
        !parser.is_null(),
        "test_parser ok_value parser should be created for ast-record-tag-items"
    );

    let cases = test_parser_ast_record_tag_items_case_array();
    assert!(
        !cases.is_null(),
        "test_parser ast-record-tag-items case array should be created"
    );

    let result = reml_runtime::std_tools_test_test_parser(parser, cases);
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let message = decode_err_message(result).unwrap_or_else(|| "<unknown>".into());
        panic!("test_parser ast-record-tag-items should succeed, got Err: {message}");
    }

    unsafe { reml_parse_parser_release(parser) };
    let _ = take_test_diagnostics();
}
