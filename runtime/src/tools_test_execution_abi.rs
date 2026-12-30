//! Public `std.tools.test` constructors, comparisons, table and fuzz execution, and native ownership.
use crate::bytes_array_abi::runtime_box_bytes_array;
use crate::{
    config_i64_from_value, dec_ref, inc_ref, net_bytes_from_value, net_field_ptr, ok_result,
    reml_adt_new, reml_adt_payload, reml_box_bool, reml_box_i64, reml_box_string,
    reml_field_access, reml_get_type_tag, reml_is_ctor_tag, reml_record_from,
    reml_result_err_payload, reml_source_metadata_register_record, reml_tuple_from,
    reml_unbox_bool, reml_unbox_char, reml_unbox_float, reml_unbox_i64, reml_unbox_string,
    runtime_build_guard_diagnostic_payload, runtime_collect_ptr_list, runtime_config_unit_payload,
    runtime_string_from_abi, RemlAdt, RemlArray, RemlRecord, RemlTuple, REML_TAG_ADT,
    REML_TAG_ARRAY, REML_TAG_BOOL, REML_TAG_CHAR, REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_RECORD,
    REML_TAG_STRING, REML_TAG_TUPLE, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::ffi::c_void;
use std::path::{Path, PathBuf};

#[export_name = "Test_u002Eassert_snapshot"]
pub extern "C" fn std_tools_test_assert_snapshot(
    name: crate::parse::ffi::reml_string_t,
    actual: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let name = unsafe { runtime_string_from_abi(name) };
    let actual = unsafe { runtime_string_from_abi(actual) };
    let root = std::env::var_os("REML_SNAPSHOT_ROOT").map(PathBuf::from);
    let mut result = verify_file_snapshot(
        root.as_deref().unwrap_or_else(|| Path::new("snapshots")),
        &name,
        &actual,
    );
    if root.is_none()
        && result
            .as_ref()
            .is_err_and(|error| error.kind == crate::test::TestErrorKind::SnapshotMissing)
    {
        result =
            crate::test::assert_snapshot_with(crate::test::SnapshotPolicy::verify(), name, actual);
    }
    match result {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(error) => {
            crate::test::record_test_diagnostic(&error);
            let diagnostic = error.to_diagnostic();
            unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
        }
    }
}

fn verify_file_snapshot(root: &Path, name: &str, actual: &str) -> crate::test::TestResult {
    use crate::test::{TestError, TestErrorKind};
    use reml_runtime_core::snapshot_review::{Observation, Scope, CAPTURE_NAME, NATIVE_CAPTURE};
    let harness = |error: reml_runtime_core::snapshot_review::Error| {
        TestError::new(TestErrorKind::HarnessFailure, error.to_string())
    };
    let root = Scope::Tools.root(Some(root)).map_err(harness)?;
    let observation = Observation::read(Scope::Tools, root, name, actual).map_err(harness)?;
    if std::env::var(CAPTURE_NAME).as_deref() == Ok(name) {
        if let Some(path) = std::env::var_os(NATIVE_CAPTURE) {
            observation.capture(Path::new(&path)).map_err(harness)?;
        }
    }
    if observation.matches() {
        Ok(())
    } else if observation.before.is_none() {
        Err(TestError::new(
            TestErrorKind::SnapshotMissing,
            "snapshot missing",
        ))
    } else {
        Err(TestError::new(
            TestErrorKind::SnapshotMismatch,
            "snapshot mismatch",
        ))
    }
}

unsafe fn std_tools_test_values_equal(lhs: *mut c_void, rhs: *mut c_void, depth: usize) -> bool {
    if lhs == rhs {
        return true;
    }
    if lhs.is_null() || rhs.is_null() || depth > 256 {
        return false;
    }
    let (lhs_tag, rhs_tag) = unsafe { (reml_get_type_tag(lhs), reml_get_type_tag(rhs)) };
    if lhs_tag != rhs_tag {
        return false;
    }
    match lhs_tag {
        REML_TAG_INT => unsafe { reml_unbox_i64(lhs) == reml_unbox_i64(rhs) },
        REML_TAG_FLOAT => unsafe { reml_unbox_float(lhs) == reml_unbox_float(rhs) },
        REML_TAG_BOOL => unsafe { reml_unbox_bool(lhs) == reml_unbox_bool(rhs) },
        REML_TAG_CHAR => unsafe { reml_unbox_char(lhs) == reml_unbox_char(rhs) },
        REML_TAG_STRING => unsafe {
            runtime_string_from_abi(reml_unbox_string(lhs))
                == runtime_string_from_abi(reml_unbox_string(rhs))
        },
        REML_TAG_TUPLE => unsafe { test_tuple_values_equal(lhs, rhs, depth) },
        REML_TAG_ARRAY => unsafe { test_array_values_equal(lhs, rhs, depth) },
        REML_TAG_RECORD => unsafe { test_record_values_equal(lhs, rhs, depth) },
        REML_TAG_ADT => unsafe { test_adt_values_equal(lhs, rhs, depth) },
        _ => false,
    }
}

#[export_name = "Test_u002Eassert_eq"]
pub extern "C" fn std_tools_test_assert_eq(
    actual: *mut c_void,
    expected: *mut c_void,
) -> *mut c_void {
    if unsafe { std_tools_test_values_equal(actual, expected, 0) } {
        ok_result(unsafe { runtime_config_unit_payload() })
    } else {
        crate::tools_test_error_abi::std_tools_test_error_result(std_tools_test_equality_error(
            actual, expected,
        ))
    }
}

#[export_name = "Test_u002Efail"]
pub extern "C" fn std_tools_test_fail(name: crate::parse::ffi::reml_string_t) -> i64 {
    let name = unsafe { runtime_string_from_abi(name) };
    let _ = crate::test::test(name.clone(), || {
        Err(crate::test::TestError::new(
            crate::test::TestErrorKind::AssertionFailed,
            name.clone(),
        ))
    });
    println!("{name}");
    1
}

#[export_name = "Test_u002Echeck"]
pub extern "C" fn std_tools_test_check(
    condition: bool,
    name: crate::parse::ffi::reml_string_t,
) -> bool {
    let name = unsafe { runtime_string_from_abi(name) };
    let result = crate::test::test(name.clone(), || {
        if condition {
            Ok(())
        } else {
            Err(crate::test::TestError::new(
                crate::test::TestErrorKind::AssertionFailed,
                name.clone(),
            ))
        }
    });
    if result.is_err() {
        println!("{name}");
    }
    result.is_ok()
}

fn std_tools_test_equality_error(
    actual: *mut c_void,
    expected: *mut c_void,
) -> crate::test::TestError {
    crate::test::TestError::new(
        crate::test::TestErrorKind::AssertionFailed,
        "assert_eq failed",
    )
    .with_context(
        "actual",
        format!("{:?}", crate::parse::ffi::parse_value_from_ptr(actual)),
    )
    .with_context(
        "expected",
        format!("{:?}", crate::parse::ffi::parse_value_from_ptr(expected)),
    )
}

#[export_name = "Test_u002Eassert_eq_case"]
pub extern "C" fn std_tools_test_assert_eq_case(
    name: crate::parse::ffi::reml_string_t,
    actual: *mut c_void,
    expected: *mut c_void,
) -> *mut c_void {
    let name = unsafe { runtime_string_from_abi(name) };
    let result = crate::test::test(name, || {
        if unsafe { std_tools_test_values_equal(actual, expected, 0) } {
            Ok(())
        } else {
            Err(std_tools_test_equality_error(actual, expected))
        }
    });
    match result {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(error) => {
            let diagnostic = error.to_diagnostic();
            let payload = unsafe { runtime_build_guard_diagnostic_payload(&diagnostic) };
            unsafe { reml_result_err_payload(payload) }
        }
    }
}

#[export_name = "Test_u002Eassert_round_trip_case"]
pub extern "C" fn std_tools_test_assert_round_trip_case(
    name: crate::parse::ffi::reml_string_t,
    original: *mut c_void,
    reparsed: *mut c_void,
) -> *mut c_void {
    std_tools_test_assert_eq_case(name, original, reparsed)
}

#[export_name = "Test_u002Ematcher_u002Eany"]
pub extern "C" fn std_tools_test_matcher_any() -> *mut c_void {
    unsafe { reml_adt_new(0, std::ptr::null_mut()) }
}

#[export_name = "Test_u002Ematcher_u002Eexact"]
pub extern "C" fn std_tools_test_matcher_exact(value: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(1, value) }
}

#[export_name = "Test_u002Ematcher_u002Epattern"]
pub extern "C" fn std_tools_test_matcher_pattern(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    unsafe {
        let payload = reml_box_string(value);
        let matcher = reml_adt_new(2, payload);
        dec_ref(payload);
        matcher
    }
}

#[export_name = "Test_u002Ematcher_u002Elist"]
pub extern "C" fn std_tools_test_matcher_list(values: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(3, values) }
}

#[export_name = "Test_u002Ematcher_u002Erecord"]
pub extern "C" fn std_tools_test_matcher_record(fields: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(4, fields) }
}

#[export_name = "Test_u002Eat_u002Eoffset"]
pub extern "C" fn std_tools_test_at_offset(offset: i64) -> *mut c_void {
    unsafe {
        let payload = reml_box_i64(offset);
        let at = reml_adt_new(0, payload);
        dec_ref(payload);
        at
    }
}

#[export_name = "Test_u002Eat_u002Eoffset_v2"]
pub extern "C" fn std_tools_test_at_offset_v2(offset: i64) -> *mut c_void {
    if offset < 0 {
        return expectation_error("パーサーの期待位置には0以上の値を指定してください");
    }
    ok_result(std_tools_test_at_offset(offset))
}

fn expectation_error(message: &str) -> *mut c_void {
    let diagnostic =
        crate::test::TestError::new(crate::test::TestErrorKind::HarnessFailure, message)
            .to_diagnostic();
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

#[export_name = "Test_u002Eerror_expectation"]
pub extern "C" fn std_tools_test_error_expectation(
    code: crate::parse::ffi::reml_string_t,
    at: *mut c_void,
    message: *mut c_void,
) -> *mut c_void {
    let code = unsafe { reml_box_string(code) };
    let mut fields = [at, code, message];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { dec_ref(code) };
    const SCHEMA: &[u8] = b"at\x1fcode\x1fmessage";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
    }
    record
}

#[export_name = "Test_u002Egolden_case"]
pub extern "C" fn std_tools_test_golden_case(
    case_id: crate::parse::ffi::reml_string_t,
    input_path: crate::parse::ffi::reml_string_t,
    expected_ast_path: crate::parse::ffi::reml_string_t,
    expected_error_path: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let mut fields = [
        unsafe { reml_box_string(case_id) },
        unsafe { reml_box_string(expected_ast_path) },
        unsafe { reml_box_string(expected_error_path) },
        unsafe { reml_box_string(input_path) },
    ];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    const SCHEMA: &[u8] = b"case_id\x1fexpected_ast_path\x1fexpected_error_path\x1finput_path";
    unsafe { reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64) };
    record
}

#[export_name = "Test_u002Eexpectation_u002East"]
pub extern "C" fn std_tools_test_expectation_ast(matcher: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(0, matcher) }
}

#[export_name = "Test_u002Eexpectation_u002East_rest"]
pub extern "C" fn std_tools_test_expectation_ast_rest(
    matcher: *mut c_void,
    rest: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let rest = unsafe { reml_box_string(rest) };
    let mut values = [matcher, rest];
    let payload = unsafe { reml_tuple_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        dec_ref(rest);
        let expectation = reml_adt_new(2, payload);
        dec_ref(payload);
        expectation
    }
}

#[export_name = "Test_u002Eexpectation_u002East_span"]
pub extern "C" fn std_tools_test_expectation_ast_span(
    matcher: *mut c_void,
    start: i64,
    end: i64,
) -> *mut c_void {
    let start = unsafe { reml_box_i64(start) };
    let end = unsafe { reml_box_i64(end) };
    let mut values = [matcher, start, end];
    let payload = unsafe { reml_tuple_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        dec_ref(start);
        dec_ref(end);
        let expectation = reml_adt_new(3, payload);
        dec_ref(payload);
        expectation
    }
}

#[export_name = "Test_u002Eexpectation_u002Erecovered"]
pub extern "C" fn std_tools_test_expectation_recovered(
    matcher: *mut c_void,
    recovered: bool,
) -> *mut c_void {
    let recovered = unsafe { reml_box_bool(u8::from(recovered)) };
    let mut values = [matcher, recovered];
    let payload = unsafe { reml_tuple_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        dec_ref(recovered);
        let expectation = reml_adt_new(4, payload);
        dec_ref(payload);
        expectation
    }
}

#[export_name = "Test_u002Eexpectation_u002East_span_v2"]
pub extern "C" fn std_tools_test_expectation_ast_span_v2(
    matcher: *mut c_void,
    start: i64,
    end: i64,
) -> *mut c_void {
    if start < 0 || end < start {
        return expectation_error(
            "パーサーの期待範囲には0以上で始点が終点以下の範囲を指定してください",
        );
    }
    ok_result(std_tools_test_expectation_ast_span(matcher, start, end))
}

#[export_name = "Test_u002Eexpectation_u002Emetrics"]
pub extern "C" fn std_tools_test_expectation_metrics(
    matcher: *mut c_void,
    min_recoveries: i64,
) -> *mut c_void {
    let min_recoveries = unsafe { reml_box_i64(min_recoveries) };
    let mut values = [matcher, min_recoveries];
    let payload = unsafe { reml_tuple_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        dec_ref(min_recoveries);
        let expectation = reml_adt_new(5, payload);
        dec_ref(payload);
        expectation
    }
}

#[export_name = "Test_u002Eexpectation_u002Emetrics_v2"]
pub extern "C" fn std_tools_test_expectation_metrics_v2(
    matcher: *mut c_void,
    min_recoveries: i64,
) -> *mut c_void {
    if min_recoveries < 0 {
        return expectation_error("パーサーの期待回復回数には0以上の値を指定してください");
    }
    ok_result(std_tools_test_expectation_metrics(matcher, min_recoveries))
}

#[export_name = "Test_u002Eexpectation_u002Eerror"]
pub extern "C" fn std_tools_test_expectation_error(expectation: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(1, expectation) }
}

#[export_name = "Test_u002Eexpectation_u002Egolden"]
pub extern "C" fn std_tools_test_expectation_golden(golden: *mut c_void) -> *mut c_void {
    unsafe { reml_adt_new(6, golden) }
}

#[export_name = "Test_u002Ecase"]
pub extern "C" fn std_tools_test_case(
    name: crate::parse::ffi::reml_string_t,
    source: crate::parse::ffi::reml_string_t,
    expectation: *mut c_void,
) -> *mut c_void {
    let name = unsafe { reml_box_string(name) };
    let source = unsafe { reml_box_string(source) };
    let mut fields = [expectation, name, source];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(name);
        dec_ref(source);
    }
    const SCHEMA: &[u8] = b"expect\x1fname\x1fsource";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
    }
    record
}

unsafe fn std_tools_test_table_case_values(
    cases_ptr: *mut c_void,
) -> Result<Vec<*mut c_void>, crate::test::TestError> {
    if cases_ptr.is_null() {
        return Ok(Vec::new());
    }
    if unsafe { reml_get_type_tag(cases_ptr) } == REML_TAG_ARRAY {
        let array = unsafe { &*(cases_ptr as *const RemlArray) };
        if array.len < 0 || array.items.is_null() {
            return Err(crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "table_test cases array is invalid",
            ));
        }
        let mut values = Vec::with_capacity(array.len as usize);
        for index in 0..array.len as usize {
            values.push(unsafe { *array.items.add(index) });
        }
        return Ok(values);
    }
    Ok(unsafe { runtime_collect_ptr_list(cases_ptr) })
}

unsafe fn std_tools_test_table_cases_from_input(
    cases_ptr: *mut c_void,
) -> Result<Vec<crate::test::TableCase<*mut c_void>>, crate::test::TestError> {
    let values = unsafe { std_tools_test_table_case_values(cases_ptr) }?;
    let mut cases = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        cases.push(unsafe { decode_table_case(value, index) }?);
    }
    Ok(cases)
}

unsafe fn std_tools_test_fuzz_config_from_input(
    config_ptr: *mut c_void,
) -> Result<crate::test::FuzzConfig, crate::test::TestError> {
    if config_ptr.is_null() {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "fuzz_bytes config is null",
        ));
    }
    let max_bytes =
        unsafe { config_i64_from_value(net_field_ptr(config_ptr, 0)) }.map_err(|_| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "fuzz_bytes max_bytes must be Int",
            )
        })?;
    let max_cases =
        unsafe { config_i64_from_value(net_field_ptr(config_ptr, 1)) }.map_err(|_| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "fuzz_bytes max_cases must be Int",
            )
        })?;
    let seed = unsafe { net_bytes_from_value(net_field_ptr(config_ptr, 2)) }.map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "fuzz_bytes seed must be bytes",
        )
    })?;
    Ok(crate::test::FuzzConfig {
        seed,
        max_cases: usize::try_from(max_cases.max(0)).unwrap_or(0),
        max_bytes: usize::try_from(max_bytes.max(0)).unwrap_or(0),
    })
}

#[export_name = "Test_u002Etable_test"]
pub extern "C" fn std_tools_test_table_test(
    cases: *mut c_void,
    render: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if render.is_null() {
            return crate::tools_test_error_abi::std_tools_test_error_result(
                crate::test::TestError::new(
                    crate::test::TestErrorKind::HarnessFailure,
                    "table_test renderer is null",
                ),
            );
        }
        let cases = match unsafe { std_tools_test_table_cases_from_input(cases) } {
            Ok(cases) => cases,
            Err(error) => return crate::tools_test_error_abi::std_tools_test_error_result(error),
        };

        let selected = generated_case_selection(reml_contracts::testing::GeneratedCaseKind::Table);
        for (index, case) in cases.iter().enumerate() {
            if !selected(index) {
                continue;
            }
            let actual = match unsafe { render_table_case(case, render, index) } {
                Ok(actual) => actual,
                Err(error) => {
                    return crate::tools_test_error_abi::std_tools_test_error_result(error)
                }
            };
            if actual != case.expected {
                return crate::tools_test_error_abi::std_tools_test_error_result(
                    crate::test::TestError::new(
                        crate::test::TestErrorKind::AssertionFailed,
                        "table_test mismatch",
                    )
                    .with_context("case_index", index.to_string())
                    .with_context("expected", case.expected.clone())
                    .with_context("actual", actual),
                );
            }
        }

        ok_result(unsafe { runtime_config_unit_payload() })
    })
}

#[export_name = "Test_u002Efuzz_bytes"]
pub extern "C" fn std_tools_test_fuzz_bytes(
    config: *mut c_void,
    callback: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if callback.is_null() {
            return crate::tools_test_error_abi::std_tools_test_error_result(
                crate::test::TestError::new(
                    crate::test::TestErrorKind::HarnessFailure,
                    "fuzz_bytes callback is null",
                ),
            );
        }
        let config = match unsafe { std_tools_test_fuzz_config_from_input(config) } {
            Ok(config) => config,
            Err(error) => return crate::tools_test_error_abi::std_tools_test_error_result(error),
        };

        let selected = generated_case_selection(reml_contracts::testing::GeneratedCaseKind::Fuzz);
        let result = crate::test::fuzz_bytes_with_selection(&config, selected, |bytes| unsafe {
            invoke_fuzz_callback(callback, bytes)
        });

        match result {
            Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
            Err(error) => crate::tools_test_error_abi::std_tools_test_error_result(error),
        }
    })
}

fn generated_case_selection(
    kind: reml_contracts::testing::GeneratedCaseKind,
) -> impl Fn(usize) -> bool {
    thread_local! {
        static GROUPS: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
    }
    let selected = std::env::var(reml_contracts::testing::NATIVE_TEST_CASE_ENV).ok();
    let group = selected.as_ref().map(|_| {
        GROUPS.with(|groups| {
            let mut counts = groups.get();
            let index = counts[kind as usize];
            counts[kind as usize] += 1;
            groups.set(counts);
            index
        })
    });
    move |index| {
        group.is_none_or(|group| selected.as_deref() == Some(kind.case_id(group, index).as_str()))
    }
}

unsafe fn test_tuple_values_equal(lhs: *mut c_void, rhs: *mut c_void, depth: usize) -> bool {
    let lhs = unsafe { &*(lhs as *const RemlTuple) };
    let rhs = unsafe { &*(rhs as *const RemlTuple) };
    lhs.len == rhs.len
        && (0..lhs.len.max(0) as usize).all(|index| unsafe {
            std_tools_test_values_equal(*lhs.items.add(index), *rhs.items.add(index), depth + 1)
        })
}

unsafe fn test_array_values_equal(lhs: *mut c_void, rhs: *mut c_void, depth: usize) -> bool {
    let lhs = unsafe { &*(lhs as *const RemlArray) };
    let rhs = unsafe { &*(rhs as *const RemlArray) };
    lhs.len == rhs.len
        && (0..lhs.len.max(0) as usize).all(|index| unsafe {
            std_tools_test_values_equal(*lhs.items.add(index), *rhs.items.add(index), depth + 1)
        })
}

unsafe fn test_record_values_equal(lhs: *mut c_void, rhs: *mut c_void, depth: usize) -> bool {
    let lhs = unsafe { &*(lhs as *const RemlRecord) };
    let rhs = unsafe { &*(rhs as *const RemlRecord) };
    lhs.field_count == rhs.field_count
        && (0..lhs.field_count.max(0) as usize).all(|index| unsafe {
            std_tools_test_values_equal(*lhs.values.add(index), *rhs.values.add(index), depth + 1)
        })
}

unsafe fn test_adt_values_equal(lhs: *mut c_void, rhs: *mut c_void, depth: usize) -> bool {
    let lhs = unsafe { &*(lhs as *const RemlAdt) };
    let rhs = unsafe { &*(rhs as *const RemlAdt) };
    lhs.tag == rhs.tag
        && unsafe { std_tools_test_values_equal(lhs.payload, rhs.payload, depth + 1) }
}

unsafe fn render_table_case(
    case: &crate::test::TableCase<*mut c_void>,
    render: *mut c_void,
    index: usize,
) -> Result<String, crate::test::TestError> {
    unsafe { inc_ref(case.input) };
    let mut args = [case.input];
    let rendered_ptr = unsafe { crate::callback::call(render, &mut args) };
    let Some(actual) = crate::capability_abi_decode::capability_abi_string_from_ptr(rendered_ptr)
    else {
        unsafe { release_table_render_values(rendered_ptr, args[0]) };
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "table_test renderer must return Str",
        )
        .with_context("case_index", index.to_string()));
    };
    unsafe { release_table_render_values(rendered_ptr, args[0]) };

    Ok(actual)
}

unsafe fn release_table_render_values(rendered_ptr: *mut c_void, input: *mut c_void) {
    if rendered_ptr != input {
        dec_ref(rendered_ptr);
    }
    dec_ref(input);
}

unsafe fn decode_owned_fuzz_result(value: *mut c_void) -> Result<(), crate::test::TestError> {
    if value.is_null() {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "fuzz_bytes callback returned null",
        ));
    }
    if unsafe { reml_is_ctor_tag(value, RESULT_TAG_OK) } {
        unsafe { dec_ref(value) };
        return Ok(());
    }
    if unsafe { reml_is_ctor_tag(value, RESULT_TAG_ERR) } {
        let payload = unsafe { reml_adt_payload(value) };
        let message =
            crate::capability_abi_decode::capability_abi_string_from_ptr(net_field_ptr(payload, 0))
                .unwrap_or_else(|| "fuzz_bytes callback failed".into());
        unsafe { dec_ref(value) };
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::AssertionFailed,
            message,
        ));
    }
    unsafe { dec_ref(value) };
    Err(crate::test::TestError::new(
        crate::test::TestErrorKind::HarnessFailure,
        "fuzz_bytes callback must return Result",
    ))
}

unsafe fn invoke_fuzz_callback(
    callback: *mut c_void,
    bytes: &[u8],
) -> Result<(), crate::test::TestError> {
    let mut args = [unsafe { runtime_box_bytes_array(bytes) }];
    let value = unsafe { crate::callback::call(callback, &mut args) };
    unsafe { dec_ref(args[0]) };

    unsafe { decode_owned_fuzz_result(value) }
}

unsafe fn decode_table_case(
    value: *mut c_void,
    index: usize,
) -> Result<crate::test::TableCase<*mut c_void>, crate::test::TestError> {
    if value.is_null() {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "table_test case is null",
        )
        .with_context("case_index", index.to_string()));
    }
    let expected_ptr = unsafe { reml_field_access(value, c"0".as_ptr()) };
    let input = unsafe { reml_field_access(value, c"1".as_ptr()) };
    let expected = crate::capability_abi_decode::capability_abi_string_from_ptr(expected_ptr);
    let expected = expected.ok_or_else(|| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "table_test expected must be Str",
        )
        .with_context("case_index", index.to_string())
    })?;
    Ok(crate::test::TableCase { input, expected })
}

#[cfg(test)]
mod tools_execution_boundary_tests {
    use super::*;
    use crate::{net_box_string, reml_array_from, reml_foreign_owner_new, runtime_owned_record};
    use std::sync::atomic::{AtomicUsize, Ordering};
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    static COUNTS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static RETURNS: AtomicUsize = AtomicUsize::new(0);
    static RELEASES: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn release_return(value: *mut c_void) {
        drop(unsafe { Box::from_raw(value.cast::<u8>()) });
        RELEASES.fetch_add(1, Ordering::SeqCst);
    }
    extern "C" fn foreign_return(
        _env: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        RETURNS.fetch_add(1, Ordering::SeqCst);
        unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(1_u8)).cast(),
                release_return as *mut c_void,
            )
        }
    }
    fn reset_counts() {
        RETURNS.store(0, Ordering::SeqCst);
        RELEASES.store(0, Ordering::SeqCst);
    }

    #[test]
    fn tools_execution_snapshot_verifies_existing_files_without_writes() {
        use crate::test::TestErrorKind;
        // Snapshot roots must not contain symbolic links, but the default macOS directory does.
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let path = root.join("known.snap");
        std::fs::write(&path, "alpha\r\n").unwrap();
        assert!(verify_file_snapshot(&root, "known", "alpha").is_ok());
        assert_eq!(
            verify_file_snapshot(&root, "known", "beta")
                .unwrap_err()
                .kind,
            TestErrorKind::SnapshotMismatch
        );
        assert_eq!(
            verify_file_snapshot(&root, "missing", "alpha")
                .unwrap_err()
                .kind,
            TestErrorKind::SnapshotMissing
        );
        assert_eq!(
            verify_file_snapshot(&root, "../known", "alpha")
                .unwrap_err()
                .kind,
            TestErrorKind::HarnessFailure
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"alpha\r\n");
        assert!(!root.join("missing.snap").exists());
    }

    #[test]
    fn tools_execution_equality_keeps_identity_before_null_depth_and_aggregate_recursion() {
        let null = std::ptr::null_mut();
        assert!(unsafe { std_tools_test_values_equal(null, null, 257) });
        let left = unsafe { reml_box_i64(7) };
        let right = unsafe { reml_box_i64(7) };
        assert!(unsafe { std_tools_test_values_equal(left, left, 257) });
        assert!(!unsafe { std_tools_test_values_equal(left, right, 257) });
        assert!(unsafe { std_tools_test_values_equal(left, right, 256) });
        let mut l = [left];
        let mut r = [right];
        let la = unsafe { reml_array_from(1, l.as_mut_ptr()) };
        let ra = unsafe { reml_array_from(1, r.as_mut_ptr()) };
        assert!(unsafe { std_tools_test_values_equal(la, ra, 0) });
        assert!(!unsafe { std_tools_test_values_equal(la, ra, 256) });
        let lad = unsafe { reml_adt_new(17, la) };
        let rad = unsafe { reml_adt_new(17, ra) };
        assert!(unsafe { std_tools_test_values_equal(lad, rad, 0) });
        unsafe {
            for value in [lad, rad, la, ra, left, right] {
                dec_ref(value);
            }
        }
    }
    #[test]
    fn tools_execution_table_releases_invalid_owned_return_once_and_borrows_cases() {
        let _guard = COUNTS_LOCK.lock().unwrap();
        reset_counts();
        let record = unsafe {
            runtime_owned_record(vec![net_box_string("expected"), net_box_string("input")])
        };
        let mut items = [record];
        let cases = unsafe { reml_array_from(1, items.as_mut_ptr()) };
        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), foreign_return as *mut c_void) };
        let result = std_tools_test_table_test(cases, callback);
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        assert_eq!(RETURNS.load(Ordering::SeqCst), 1);
        assert_eq!(RELEASES.load(Ordering::SeqCst), 1);
        let decoded = unsafe { std_tools_test_table_cases_from_input(cases) }.unwrap();
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(decoded[0].input)
                .as_deref(),
            Some("input")
        );
        unsafe {
            for value in [result, callback, cases, record] {
                dec_ref(value);
            }
        }
    }
    #[test]
    fn tools_execution_fuzz_consumes_each_invalid_owned_return_without_changing_config() {
        let _guard = COUNTS_LOCK.lock().unwrap();
        reset_counts();
        let seed = unsafe { runtime_box_bytes_array(b"x") };
        let config = unsafe { runtime_owned_record(vec![reml_box_i64(1), reml_box_i64(1), seed]) };
        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), foreign_return as *mut c_void) };
        let result = std_tools_test_fuzz_bytes(config, callback);
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        assert!(RETURNS.load(Ordering::SeqCst) > 0);
        assert_eq!(
            RETURNS.load(Ordering::SeqCst),
            RELEASES.load(Ordering::SeqCst)
        );
        assert_eq!(
            unsafe { std_tools_test_fuzz_config_from_input(config) }
                .unwrap()
                .seed,
            b"x"
        );
        unsafe {
            for value in [result, callback, config] {
                dec_ref(value);
            }
        }
    }
}
