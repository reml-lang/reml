use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_VALUE_RELEASES: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn release_test_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut u8) });
        TEST_VALUE_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
}

fn owned_test_value(value: u8) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast();
    unsafe { reml_foreign_owner_new(payload, release_test_value as *mut c_void) }
}

fn text(value: &str) -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

#[test]
fn tools_dto_graph_preserves_shared_owners_and_owned_nested_payloads() {
    let position = std_tools_lsp_position(2, 4);
    let position_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(position as *const StdToolsLspPositionHandle)
    });
    unsafe { std_tools_lsp_position_retain(position) };
    assert_eq!(Arc::strong_count(&position_ref), 2);
    unsafe {
        std_tools_lsp_position_release(position);
        std_tools_lsp_position_release(position);
    }

    let range = std_tools_lsp_range(1, 2, 3, 4);
    let severity = std_tools_lsp_severity_warning();
    let severity_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(severity as *const StdToolsLspSeverityHandle)
    });
    unsafe { std_tools_lsp_severity_retain(severity) };
    assert_eq!(Arc::strong_count(&severity_ref), 2);
    unsafe { std_tools_lsp_severity_release(severity) };
    let diagnostic = std_tools_lsp_diagnostic(range, severity, text("warning"));
    unsafe {
        std_tools_lsp_range_release(range);
        std_tools_lsp_severity_release(severity);
    }
    unsafe { std_tools_lsp_diagnostic_retain(diagnostic) };
    unsafe {
        std_tools_lsp_diagnostic_release(diagnostic);
        assert_eq!(
            crate::tools_lsp_syntax_abi::std_tools_lsp_diagnostic_from_ptr(diagnostic)
                .expect("retained diagnostic")
                .range
                .start
                .line,
            1,
        );
        std_tools_lsp_diagnostic_release(diagnostic);
    }

    let primary = std_tools_lsp_range(5, 6, 7, 8);
    let related = std_tools_lsp_range(9, 10, 11, 12);
    let severity = std_tools_lsp_severity_information();
    let related_diagnostic = std_tools_lsp_diagnostic_related(
        primary,
        severity,
        text("primary"),
        text("file:///related.reml"),
        related,
        text("related"),
    );
    unsafe {
        std_tools_lsp_range_release(primary);
        std_tools_lsp_range_release(related);
        std_tools_lsp_severity_release(severity);
    }
    unsafe {
        assert_eq!(
            crate::tools_lsp_syntax_abi::std_tools_lsp_diagnostic_from_ptr(related_diagnostic)
                .expect("related diagnostic")
                .related_information
                .len(),
            1,
        );
        std_tools_lsp_diagnostic_release(related_diagnostic);
    }

    let default_model = std_tools_syntax_collect(std::ptr::null_mut());
    let default_model_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(default_model as *const StdToolsSyntaxDeriveModelHandle)
    });
    assert!(default_model_ref.value.completions.is_empty());
    unsafe { std_tools_syntax_derive_model_release(default_model) };

    let model = std_tools_syntax_collect_with_source(
        std::ptr::null_mut(),
        text("module Example"),
        std::ptr::null_mut(),
    );
    let model_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(model as *const StdToolsSyntaxDeriveModelHandle)
    });
    unsafe { std_tools_syntax_derive_model_retain(model) };
    assert_eq!(Arc::strong_count(&model_ref), 2);
    unsafe { std_tools_syntax_derive_model_release(model) };

    let capabilities = std_tools_syntax_standard_capabilities(model);
    let capabilities_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(capabilities as *const StdToolsSyntaxCapabilitiesHandle)
    });
    unsafe { std_tools_syntax_lsp_capabilities_retain(capabilities) };
    assert_eq!(Arc::strong_count(&capabilities_ref), 2);
    unsafe { std_tools_syntax_lsp_capabilities_release(capabilities) };

    let server = std_tools_lsp_server();
    let applied = std_tools_syntax_apply_standard_capabilities(model, server);
    unsafe {
        std_tools_syntax_derive_model_release(model);
        std_tools_lsp_server_release(server);
    }
    let applied_ref = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(applied as *const StdToolsSyntaxServerHandle)
    });
    assert!(applied_ref.value.capabilities().completion);
    unsafe {
        std_tools_syntax_lsp_capabilities_release(capabilities);
        std_tools_lsp_server_release(applied);
    }
}

#[test]
fn four_lsp_severity_providers_share_typed_arc_until_final_drop() {
    for (provider, expected) in [
        (
            std_tools_lsp_severity_error as extern "C" fn() -> *mut c_void,
            crate::lsp::DiagnosticSeverity::Error,
        ),
        (
            std_tools_lsp_severity_warning as extern "C" fn() -> *mut c_void,
            crate::lsp::DiagnosticSeverity::Warning,
        ),
        (
            std_tools_lsp_severity_information as extern "C" fn() -> *mut c_void,
            crate::lsp::DiagnosticSeverity::Information,
        ),
        (
            std_tools_lsp_severity_hint as extern "C" fn() -> *mut c_void,
            crate::lsp::DiagnosticSeverity::Hint,
        ),
    ] {
        let severity = provider();
        let severity_ref = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(severity as *const StdToolsLspSeverityHandle)
        });
        assert_eq!(severity_ref.value, expected);
        unsafe { std_tools_lsp_severity_retain(severity) };
        assert_eq!(Arc::strong_count(&severity_ref), 2);
        unsafe {
            std_tools_lsp_severity_release(severity);
            std_tools_lsp_severity_release(severity);
        }
    }
}

#[test]
fn nested_tools_test_constructors_retain_children_until_the_final_case_is_released() {
    TEST_VALUE_RELEASES.store(0, Ordering::SeqCst);

    let child = owned_test_value(7);
    let exact = std_tools_test_matcher_exact(child);
    unsafe { dec_ref(child) };

    let mut matchers = [exact];
    let matcher_array = unsafe { reml_array_from(1, matchers.as_mut_ptr()) };
    unsafe { dec_ref(exact) };
    let list = std_tools_test_matcher_list(matcher_array);
    unsafe { dec_ref(matcher_array) };

    let expectation = std_tools_test_expectation_ast_rest(list, text("tail"));
    unsafe { dec_ref(list) };
    let case = std_tools_test_case(text("nested"), text("source"), expectation);
    unsafe { dec_ref(expectation) };

    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);
    unsafe { inc_ref(case) };
    unsafe { dec_ref(case) };
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);
    unsafe { dec_ref(case) };
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 1);
}

#[test]
fn all_tools_test_constructors_return_owned_results_that_can_be_released() {
    let any = std_tools_test_matcher_any();
    let pattern = std_tools_test_matcher_pattern(text("Node { ... }"));
    let mut matcher_fields = [pattern];
    let matcher_fields = unsafe { reml_array_from(1, matcher_fields.as_mut_ptr()) };
    unsafe { dec_ref(pattern) };
    let record = std_tools_test_matcher_record(matcher_fields);
    unsafe { dec_ref(matcher_fields) };

    let ast = std_tools_test_expectation_ast(any);
    let ast_span = std_tools_test_expectation_ast_span(record, 1, 3);
    let recovered = std_tools_test_expectation_recovered(any, true);
    let metrics = std_tools_test_expectation_metrics(any, 2);

    let at = std_tools_test_at_offset(4);
    let message = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let error_record = std_tools_test_error_expectation(text("parse.error"), at, message);
    let error = std_tools_test_expectation_error(error_record);

    let golden_record = std_tools_test_golden_case(
        text("case"),
        text("input.reml"),
        text("expected.ast"),
        text("expected.err"),
    );
    let golden = std_tools_test_expectation_golden(golden_record);

    for owner in [ast, ast_span, recovered, metrics, error, golden] {
        unsafe { dec_ref(owner) };
    }
    for input in [any, record, at, message, error_record, golden_record] {
        unsafe { dec_ref(input) };
    }
}

#[test]
fn tools_test_consumers_borrow_inputs_and_own_success_and_error_results() {
    TEST_VALUE_RELEASES.store(0, Ordering::SeqCst);
    let child = owned_test_value(9);

    let equal = std_tools_test_assert_eq(child, child);
    assert!(unsafe { reml_is_ctor_tag(equal, RESULT_TAG_OK) });
    unsafe { dec_ref(equal) };
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);

    let other = unsafe { reml_box_i64(10) };
    let unequal_unnamed = std_tools_test_assert_eq(child, other);
    assert!(unsafe { reml_is_ctor_tag(unequal_unnamed, RESULT_TAG_ERR) });
    let diagnostic = unsafe { reml_adt_payload(unequal_unnamed) };
    let diagnostic = unsafe { &*(diagnostic as *const super::RemlRecord) };
    assert_eq!(diagnostic.field_count, 23);
    let code = unsafe { runtime_string_from_abi(reml_unbox_string(*diagnostic.values.add(7))) };
    assert_eq!(code, "test.failed");
    unsafe { dec_ref(unequal_unnamed) };
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);

    let unequal = std_tools_test_assert_eq_case(text("neq"), child, other);
    assert!(unsafe { reml_is_ctor_tag(unequal, RESULT_TAG_ERR) });
    let diagnostic = unsafe { reml_adt_payload(unequal) };
    let diagnostic = unsafe { &*(diagnostic as *const super::RemlRecord) };
    assert_eq!(diagnostic.field_count, 23);
    let code = unsafe { runtime_string_from_abi(reml_unbox_string(*diagnostic.values.add(7))) };
    assert_eq!(code, "test.failed");
    unsafe {
        dec_ref(unequal);
        dec_ref(other);
    }
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);

    let round_trip = std_tools_test_assert_round_trip_case(text("round"), child, child);
    assert!(unsafe { reml_is_ctor_tag(round_trip, RESULT_TAG_OK) });
    unsafe { dec_ref(round_trip) };

    let snapshot = std_tools_test_assert_snapshot(
        text("stdlib_tools_lifecycle_missing_snapshot"),
        text("value"),
    );
    assert!(unsafe { reml_is_ctor_tag(snapshot, RESULT_TAG_ERR) });
    unsafe { dec_ref(snapshot) };

    for invalid in [
        std_tools_test_table_test(std::ptr::null_mut(), std::ptr::null_mut()),
        std_tools_test_fuzz_bytes(std::ptr::null_mut(), std::ptr::null_mut()),
        std_tools_test_test_parser(std::ptr::null_mut(), std::ptr::null_mut()),
    ] {
        assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
        unsafe { dec_ref(invalid) };
    }

    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 0);
    unsafe { dec_ref(child) };
    assert_eq!(TEST_VALUE_RELEASES.load(Ordering::SeqCst), 1);
}

#[test]
fn tools_test_ranges_reject_negative_and_reversed_bounds() {
    let at = std_tools_test_at_offset(-1);
    let at_error = unsafe { crate::tools_test_dsl_abi::std_tools_test_at_spec_from_input(at) }
        .expect_err("negative byte offset must fail closed");
    assert!(at_error.message.contains("non-negative"));
    unsafe { dec_ref(at) };

    let invalid_case = |expectation: *mut c_void| {
        let case = std_tools_test_case(text("invalid-range"), text("1"), expectation);
        let mut cases = [case];
        let array = unsafe { reml_array_from(1, cases.as_mut_ptr()) };
        unsafe {
            dec_ref(case);
            dec_ref(expectation);
        }
        let result =
            unsafe { crate::tools_test_dsl_abi::std_tools_test_dsl_cases_from_input(array) };
        unsafe { dec_ref(array) };
        result.expect_err("invalid expectation range must fail closed")
    };

    let matcher = std_tools_test_matcher_any();
    let error = invalid_case(std_tools_test_expectation_ast_span(matcher, -1, 2));
    assert!(error.message.contains("start must be non-negative"));

    let error = invalid_case(std_tools_test_expectation_ast_span(matcher, 3, 2));
    assert!(error.message.contains("must not exceed end"));

    let error = invalid_case(std_tools_test_expectation_metrics(matcher, -1));
    assert!(error.message.contains("minimum must be non-negative"));
    unsafe { dec_ref(matcher) };
}
