use super::{
    box_string_from_str, dec_ref, execute_shared_plan, field_ptr, inc_ref,
    lossless_cst_from_source, parse_error_ref_from_ptr, parser_from_ptr, primitive_runtime_plan,
    register_runtime_plan, reml_parse_attempt, reml_parse_between, reml_parse_cut,
    reml_parse_error_release, reml_parse_many, reml_parse_ok, reml_parse_opt, reml_parse_or,
    reml_parse_panic_block, reml_parse_panic_until, reml_parse_parser_release,
    reml_parse_recover_missing, reml_parse_recover_until, reml_parse_recover_with_insert,
    reml_parse_recursive, reml_parse_repeat, reml_parse_rule, reml_parse_rule_with,
    reml_parse_sync_to, reml_parse_then, reml_parse_trace, reml_std_parse_hspace0_v1,
    reml_std_parse_int10_v1, reml_std_parse_string_v1, reml_std_parse_trim_v1,
    reml_std_parse_trim_with_v1, reml_std_parse_unicode_category_v1,
    reml_std_parse_unicode_property_v1, reml_std_parse_unicode_script_v1,
    reml_std_parse_vspace0_v1, reml_std_parse_whitespace_v1, run_registered_plan,
    runtime_plan_from_ptr, string_from_value, structured_diagnostic_count,
    structured_diagnostics_json, CallbackError, CallbackHost, PlanExecutionLimits, PlanNode,
    PlanVerifyLimits, RunConfig, WhitespaceClass,
};
use crate::parse::run;
use reml_parse_plan::CallbackRef;
use reml_parse_plan::{PlanValue, RecoveryStrategy};

fn recovery_config(mode: &str) -> RunConfig {
    let mut config = RunConfig::default();
    let mut recover = serde_json::Map::new();
    recover.insert("mode".into(), serde_json::Value::String(mode.into()));
    recover.insert("max_diagnostics".into(), serde_json::Value::from(8));
    config.extensions.insert("recover".into(), recover);
    config
}

#[test]
fn recovery_helpers_store_canonical_strategies_in_shared_plans() {
    recovery::recovery_helpers_store_canonical_strategies_in_shared_plans();
}

#[test]
fn both_rule_entries_store_context_in_shared_plans() {
    recursion::both_rule_entries_store_context_in_shared_plans();
}

#[test]
fn recursive_builder_runs_once_and_installs_completed_plan_in_placeholder() {
    recursion::recursive_builder_runs_once_and_installs_completed_plan_in_placeholder();
}

#[test]
fn repeat_validates_none_sentinel_and_finite_bounds_and_preserves_shared_plan() {
    controls::repeat_validates_none_sentinel_and_finite_bounds_and_preserves_shared_plan();
}

#[test]
fn both_run_entries_reject_wrong_input_kind_with_same_stable_code() {
    runners::both_run_entries_reject_wrong_input_kind_with_same_stable_code();
}

static P50_BIND_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static P50_DO_BUILD_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static P50_LOCATION_MAP_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static P50_RECURSIVE_BUILD_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn p50_bind_callback(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    _argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    P50_BIND_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    reml_std_parse_string_v1(&string_arg("b")).cast()
}

unsafe extern "C" fn p50_do_build_callback(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    _argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    P50_DO_BUILD_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    reml_std_parse_string_v1(&string_arg("done")).cast()
}

unsafe extern "C" fn p50_location_map_callback(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    P50_LOCATION_MAP_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let value = unsafe { *argv };
    unsafe { inc_ref(value) };
    value
}

unsafe extern "C" fn p50_recursive_builder(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    _argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    P50_RECURSIVE_BUILD_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    reml_std_parse_string_v1(&string_arg("leaf")).cast()
}

unsafe extern "C" fn recursive_nested_builder(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    let self_parser = unsafe { *argv }.cast::<super::reml_parse_parser_t>();
    let open = reml_std_parse_string_v1(&string_arg("("));
    let close = reml_std_parse_string_v1(&string_arg(")"));
    let leaf = reml_std_parse_string_v1(&string_arg("x"));
    let nested = reml_parse_between(open, self_parser, close);
    let result = reml_parse_or(leaf, nested);
    for parser in [open, close, leaf, nested] {
        reml_parse_parser_release(parser);
    }
    result.cast()
}

#[test]
fn recursive_self_reference_executes_rule_plan_with_depth_budget() {
    recursion::recursive_self_reference_executes_rule_plan_with_depth_budget();
}

struct RejectCallbacks;

#[test]
fn lossless_cst_preserves_complete_lines_and_trailing_padding_byte_for_byte() {
    cst::lossless_cst_preserves_complete_lines_and_trailing_padding_byte_for_byte();
}

impl CallbackHost for RejectCallbacks {
    fn invoke(
        &mut self,
        _callback: &CallbackRef,
        _value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        Err(CallbackError {
            code: "test.callback.unexpected".into(),
            message: "callback-free differential fixture invoked a callback".into(),
        })
    }
}

fn string_arg(value: &str) -> super::reml_string_t {
    super::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

fn assert_reference_equivalent(parser: *mut super::reml_parse_parser_t, input: &str) {
    let reference = run(
        &parser_from_ptr(parser).expect("valid reference parser"),
        input,
        &RunConfig::default(),
    );
    let handle = runtime_plan_from_ptr(parser).expect("registered canonical plan");
    let canonical = execute_shared_plan(
        handle.plan(),
        input,
        &PlanVerifyLimits::default(),
        &PlanExecutionLimits::default(),
        &mut RejectCallbacks,
    );
    assert_eq!(
        reference.value.is_some(),
        canonical.value.is_some(),
        "success/failure drift for input {input:?}: {canonical:?}"
    );
    assert_eq!(
        reference.diagnostics.is_empty(),
        canonical.diagnostics.is_empty(),
        "diagnostic presence drift for input {input:?}: {canonical:?}"
    );
    if let Some(span) = reference.span {
        assert_eq!(
            span.end.byte, canonical.offset,
            "cursor drift for {input:?}"
        );
    }
}

#[test]
fn primitive_repetition_control_and_utf8_match_reference_execution() {
    controls::primitive_repetition_control_and_utf8_match_reference_execution();
}

#[test]
fn p50_parse_test_only_001_and_then_retains_callback_and_invokes_it_once() {
    callbacks::p50_parse_test_only_001_and_then_retains_callback_and_invokes_it_once();
}
#[test]
fn p50_parse_test_only_001_attempt_bol_and_between_preserve_boundary_semantics() {
    controls::p50_parse_test_only_001_attempt_bol_and_between_preserve_boundary_semantics();
}

#[test]
fn p50_parse_test_only_001_four_binary_values_preserve_checked_boundaries() {
    binary::p50_parse_test_only_001_four_binary_values_preserve_checked_boundaries();
}

#[test]
fn p50_parse_test_only_002_eight_binary_values_preserve_checked_rules_and_ownership() {
    binary::p50_parse_test_only_002_eight_binary_values_preserve_checked_rules_and_ownership();
}

#[test]
fn p50_parse_test_only_003_preserves_binary_failure_lifecycle_and_ownership() {
    binary::p50_parse_test_only_003_preserves_binary_failure_lifecycle_and_ownership();
}

#[test]
fn p50_parse_test_only_004_preserves_callback_carriers_and_failures() {
    callbacks::p50_parse_test_only_004_preserves_callback_carriers_and_failures();
}

#[test]
fn p50_parse_test_only_005_preserves_unit_profile_cst_ownership_and_failures() {
    profile_owner::p50_parse_test_only_005_preserves_unit_profile_cst_ownership_and_failures();
}

#[test]
fn p50_parse_test_only_006_preserves_commit_lexical_and_callback_ownership() {
    lexical_owner::p50_parse_test_only_006_preserves_commit_lexical_and_callback_ownership();
}

#[test]
fn p50_parse_test_only_007_preserves_failure_unicode_and_lexical_ownership() {
    lexical_owner::p50_parse_test_only_007_preserves_failure_unicode_and_lexical_ownership();
}

#[test]
fn p50_parse_test_only_008_eight_values_preserve_profile_indent_and_integer_ownership() {
    profile_owner::p50_parse_test_only_008_eight_values_preserve_profile_indent_and_integer_ownership();
}

#[test]
fn p50_parse_test_only_009_preserves_tuple_keyword_label_and_layout_ownership() {
    lexical_owner::p50_parse_test_only_009_preserves_tuple_keyword_label_and_layout_ownership();
}

#[test]
fn p50_parse_test_only_010_preserves_lexeme_line_ending_and_located_ownership() {
    lexical_owner::p50_parse_test_only_010_preserves_lexeme_line_ending_and_located_ownership();
}

#[test]
fn canonical_run_enforces_eof_like_reference_execution() {
    runners::canonical_run_enforces_eof_like_reference_execution();
}

#[test]
fn between_lowers_to_shared_plan_and_preserves_middle_value() {
    controls::between_lowers_to_shared_plan_and_preserves_middle_value();
}

#[test]
fn p50_parse_test_only_024_take_while_and_till_retain_callbacks_and_shared_plans() {
    callbacks::p50_parse_test_only_024_take_while_and_till_retain_callbacks_and_shared_plans();
}

#[test]
fn optional_string_projects_to_nullable_native_value() {
    value_projection::optional_string_projects_to_nullable_native_value();
}

#[test]
fn registered_unknown_node_rejects_without_silent_legacy_fallback() {
    value_projection::registered_unknown_node_rejects_without_silent_legacy_fallback();
}

#[test]
fn structured_recovery_preserves_default_value_and_full_native_diagnostic() {
    recovery::structured_recovery_preserves_default_value_and_full_native_diagnostic();
}

#[test]
fn native_result_sidecar_preserves_all_recovery_diagnostics() {
    recovery::native_result_sidecar_preserves_all_recovery_diagnostics();
}

#[test]
fn p50_parse_test_only_026_preserves_trace_trim_and_unicode_vspace_shared_plans() {
    unicode_space::p50_parse_test_only_026_preserves_trace_trim_and_unicode_vspace_shared_plans();
}

#[test]
fn p50_parse_test_only_019_whitespace_batches_match_shared_plan_boundaries() {
    unicode_space::p50_parse_test_only_019_whitespace_batches_match_shared_plan_boundaries();
}

#[path = "canonical_execution_differential_tests/binary.rs"]
mod binary;
#[path = "canonical_execution_differential_tests/callbacks.rs"]
mod callbacks;
#[path = "canonical_execution_differential_tests/controls.rs"]
mod controls;
#[path = "canonical_execution_differential_tests/cst.rs"]
mod cst;
#[path = "canonical_execution_differential_tests/lexical_owner.rs"]
mod lexical_owner;
#[path = "canonical_execution_differential_tests/profile_owner.rs"]
mod profile_owner;
#[path = "canonical_execution_differential_tests/recovery.rs"]
mod recovery;
#[path = "canonical_execution_differential_tests/recursion.rs"]
mod recursion;
#[path = "canonical_execution_differential_tests/runners.rs"]
mod runners;
#[path = "canonical_execution_differential_tests/unicode_space.rs"]
mod unicode_space;
#[path = "canonical_execution_differential_tests/value_projection.rs"]
mod value_projection;
