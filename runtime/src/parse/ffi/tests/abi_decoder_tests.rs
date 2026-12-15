use super::{
    box_string_from_str, c_void, configured_limit, confusable_script, dec_ref,
    decode_linked_list_nodes, decode_string_literal_body, dedent_multiline_body, field_ptr,
    parse_error_into_ptr, parse_error_ref_from_ptr, parse_result_identity, parser_from_ptr,
    register_parse_result_span, reml_adt_new, reml_adt_t, reml_box_i64, reml_call,
    reml_closure_new, reml_list_node_t, reml_option_is_none_value,
    reml_parse_bytes_length_prefixed_u8, reml_parse_bytes_u16_be, reml_parse_bytes_u16_le,
    reml_parse_char, reml_parse_do_notation, reml_parse_error_release, reml_parse_expect_keyword,
    reml_parse_expect_symbol, reml_parse_fail_with_expectations, reml_parse_map,
    reml_parse_observe, reml_parse_observe_bytes, reml_parse_ok_value, reml_parse_parse_u64,
    reml_parse_parser_release, reml_parse_recover_until, reml_parse_require_nfc,
    reml_parse_result_release, reml_parse_result_retain, reml_parse_result_span,
    reml_parse_result_t, reml_parse_resume, reml_parse_run_bytes, reml_parse_run_config_builder,
    reml_parse_run_config_release, reml_parse_run_config_t, reml_parse_run_stream,
    reml_parse_run_stream_v2, reml_parse_run_v2, reml_parse_span_empty, reml_parse_status_t,
    reml_parse_stream_cancel, reml_parse_stream_config, reml_parse_stream_config_release_v2,
    reml_parse_stream_config_v2, reml_parse_stream_continuation,
    reml_parse_stream_continuation_release, reml_parse_stream_continuation_release_v2,
    reml_parse_stream_continuation_v2, reml_parse_stream_demand_hint, reml_parse_stream_feeder,
    reml_parse_stream_feeder_bytes, reml_parse_stream_feeder_error_v2, reml_parse_stream_finish,
    reml_parse_stream_finish_v2, reml_parse_stream_outcome, reml_parse_stream_outcome_release,
    reml_parse_stream_outcome_release_v2, reml_parse_stream_received_bytes_v2,
    reml_parse_stream_reclaimed_bytes_v2, reml_parse_stream_rest_v2, reml_parse_stream_resume,
    reml_parse_stream_resume_bytes, reml_parse_stream_resume_bytes_v2, reml_parse_stream_resume_v2,
    reml_parse_stream_run, reml_parse_stream_run_v2_session, reml_parse_stream_status,
    reml_parse_stream_status_v2, reml_parse_stream_to_result, reml_parse_stream_to_result_v2,
    reml_parse_string_case_insensitive, reml_parse_string_release, reml_parse_symbol,
    reml_parse_then, reml_parse_warn_confusable, reml_std_parse_none_of_v1,
    reml_std_parse_numeric_overflow_error_v1, reml_std_parse_numeric_parse_error_v1,
    reml_std_parse_one_of_v1, reml_std_parse_peek_v1, reml_std_parse_skip_many_v1,
    reml_std_parse_spaces0_v1, reml_std_parse_string_raw_hash_v1, reml_std_parse_string_v1,
    reml_std_parse_take_codepoints_v1, reml_std_parse_take_v1, reml_string_t, reml_unbox_char,
    reml_unbox_i64, run_config_is_default, runtime_nfkc_casefold, span_from_value, string_from_ptr,
    string_from_ptr_checked, string_from_value, string_value_from_str, InputPosition,
    ListDecodeError, List_u002Eempty, List_u002Epush_back, ParseError,
};
use crate::parse::run;
use crate::run_config::RunConfig;

#[test]
fn string_lit_decoder_returns_text_and_decodes_escapes() {
    lexical::string_lit_decoder_returns_text_and_decodes_escapes();
}

#[test]
fn take_and_raw_hash_reject_negative_counts_and_return_text_for_zero() {
    lexical::take_and_raw_hash_reject_negative_counts_and_return_text_for_zero();
}

#[test]
fn string_decoder_keeps_legacy_empty_fallback_for_invalid_length() {
    lexical::string_decoder_keeps_legacy_empty_fallback_for_invalid_length();
}

#[test]
fn string_decoder_decodes_valid_utf8_through_common_adapter() {
    lexical::string_decoder_decodes_valid_utf8_through_common_adapter();
}

fn string_arg(value: &str) -> reml_string_t {
    reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

static P50_PARSE_MAP_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn p50_parse_map_identity(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    P50_PARSE_MAP_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let value = unsafe { *argv };
    unsafe { super::inc_ref(value) };
    value
}

#[test]
fn explicit_parse_literal_routes_preserve_value_and_failure_semantics() {
    lexical::explicit_parse_literal_routes_preserve_value_and_failure_semantics();
}

#[test]
fn one_of_and_none_of_return_scalars_and_map_rejects_invalid_callbacks() {
    lexical::one_of_and_none_of_return_scalars_and_map_rejects_invalid_callbacks();
}

#[test]
fn ok_retains_borrowed_input_and_returns_an_independent_owner_per_run() {
    owners::ok_retains_borrowed_input_and_returns_an_independent_owner_per_run();
}

#[test]
fn numeric_error_preserves_radix_and_span_without_silent_correction() {
    numeric::numeric_error_preserves_radix_and_span_without_silent_correction();
}

#[test]
fn explicit_parse_diagnostics_numeric_and_normalization_are_lossless() {
    numeric::explicit_parse_diagnostics_numeric_and_normalization_are_lossless();
}

#[test]
fn explicit_parse_value_constructors_have_stable_shapes() {
    value_constructors::explicit_parse_value_constructors_have_stable_shapes();
}

#[test]
fn peek_returns_unconsumed_unicode_scalar_and_none_at_eof() {
    lexical::peek_returns_unconsumed_unicode_scalar_and_none_at_eof();
}

#[test]
fn linked_list_decoder_preserves_order() {
    lists::linked_list_decoder_preserves_order();
}

#[test]
fn linked_list_decoder_rejects_self_cycle() {
    lists::linked_list_decoder_rejects_self_cycle();
}

#[test]
fn linked_list_decoder_rejects_multi_node_cycle() {
    lists::linked_list_decoder_rejects_multi_node_cycle();
}

#[test]
fn linked_list_decoder_rejects_node_limit_overrun() {
    lists::linked_list_decoder_rejects_node_limit_overrun();
}

#[test]
fn unavailable_streaming_runtime_fails_closed_with_capability_diagnostic() {
    streams::unavailable_streaming_runtime_fails_closed_with_capability_diagnostic();
}

#[test]
fn canonical_streaming_handles_all_splits_finish_cancel_and_stale_handles() {
    streams::canonical_streaming_handles_all_splits_finish_cancel_and_stale_handles();
}

#[test]
fn p50_parse_test_only_020_validates_config_and_copies_feeder_input() {
    streams::p50_parse_test_only_020_validates_config_and_copies_feeder_input();
}

#[test]
fn p50_parse_test_only_021_preserves_resume_modes_and_v2_queries() {
    streams::p50_parse_test_only_021_preserves_resume_modes_and_v2_queries();
}

#[test]
fn stream_v2_returns_early_remainder_and_reclaims_discarded_state() {
    streams::stream_v2_returns_early_remainder_and_reclaims_discarded_state();
}

#[test]
fn stream_v2_preserves_bounded_recovery_and_diagnostic_excerpts() {
    streams::stream_v2_preserves_bounded_recovery_and_diagnostic_excerpts();
}

#[test]
fn stream_v2_exposes_snapshots_and_unavailable_excerpts() {
    streams::stream_v2_exposes_snapshots_and_unavailable_excerpts();
}

#[test]
fn canonical_binary_handles_endian_tlv_truncation_and_all_stream_splits() {
    streams::canonical_binary_handles_endian_tlv_truncation_and_all_stream_splits();
}

#[test]
fn canonical_streaming_cancel_race_has_one_terminal_transition() {
    streams::canonical_streaming_cancel_race_has_one_terminal_transition();
}

#[test]
fn stream_carriers_release_shared_feeders_and_unique_continuations_safely() {
    streams::stream_carriers_release_shared_feeders_and_unique_continuations_safely();
}

#[test]
fn last_pending_outcome_drop_reclaims_unclaimed_sessions() {
    streams::last_pending_outcome_drop_reclaims_unclaimed_sessions();
}

#[test]
fn versioned_run_distinguishes_null_parser_from_invalid_utf8() {
    versioned::versioned_run_distinguishes_null_parser_from_invalid_utf8();
}

#[test]
fn owned_parse_string_has_matching_release() {
    owners::owned_parse_string_has_matching_release();
}

#[test]
fn parse_result_aliases_share_nested_owners_and_span_until_last_release() {
    owners::parse_result_aliases_share_nested_owners_and_span_until_last_release();
}

#[test]
fn run_config_builder_stores_limit_extension_in_shared_plan_budget() {
    config::run_config_builder_stores_limit_extension_in_shared_plan_budget();
}

#[test]
fn run_config_builder_borrows_input_and_returns_independent_snapshot() {
    config::run_config_builder_borrows_input_and_returns_independent_snapshot();
}

#[test]
fn observe_abi_returns_bounded_text_and_bytes_reports() {
    observation::observe_abi_returns_bounded_text_and_bytes_reports();
}

#[test]
fn observe_abi_preserves_composed_whitespace_and_discard_repeat_plans() {
    observation::observe_abi_preserves_composed_whitespace_and_discard_repeat_plans();
}

#[path = "abi_decoder_tests/config.rs"]
mod config;
#[path = "abi_decoder_tests/lexical.rs"]
mod lexical;
#[path = "abi_decoder_tests/lists.rs"]
mod lists;
#[path = "abi_decoder_tests/numeric.rs"]
mod numeric;
#[path = "abi_decoder_tests/observation.rs"]
mod observation;
#[path = "abi_decoder_tests/owners.rs"]
mod owners;
#[path = "abi_decoder_tests/streams.rs"]
mod streams;
#[path = "abi_decoder_tests/value_constructors.rs"]
mod value_constructors;
#[path = "abi_decoder_tests/versioned.rs"]
mod versioned;
