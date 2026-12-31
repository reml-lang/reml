use super::{
    box_string_from_str, c_void, configured_limit, confusable_script, dec_ref,
    decode_linked_list_nodes, decode_string_literal_body, dedent_multiline_body, field_ptr,
    parse_error_into_ptr, parse_error_ref_from_ptr, parse_result_identity, parser_from_ptr,
    register_parse_result_span, reml_adt_new, reml_adt_t, reml_box_i64, reml_closure_new,
    reml_list_node_t, reml_option_is_none_value, reml_parse_bytes_length_prefixed_u8,
    reml_parse_bytes_u16_be, reml_parse_bytes_u16_le, reml_parse_char, reml_parse_do_notation,
    reml_parse_error_release, reml_parse_expect_keyword, reml_parse_expect_symbol,
    reml_parse_fail_with_expectations, reml_parse_map, reml_parse_observe,
    reml_parse_observe_bytes, reml_parse_ok_value, reml_parse_parse_u64, reml_parse_parser_release,
    reml_parse_recover_until, reml_parse_require_nfc, reml_parse_result_release,
    reml_parse_result_retain, reml_parse_result_span, reml_parse_result_t, reml_parse_resume,
    reml_parse_run_bytes, reml_parse_run_config_builder, reml_parse_run_config_release,
    reml_parse_run_config_t, reml_parse_run_stream, reml_parse_run_stream_v2, reml_parse_run_v2,
    reml_parse_span_empty, reml_parse_status_t, reml_parse_stream_cancel, reml_parse_stream_config,
    reml_parse_stream_config_release_v2, reml_parse_stream_config_v2,
    reml_parse_stream_continuation, reml_parse_stream_continuation_release,
    reml_parse_stream_continuation_release_v2, reml_parse_stream_continuation_v2,
    reml_parse_stream_demand_hint, reml_parse_stream_feeder, reml_parse_stream_feeder_bytes,
    reml_parse_stream_feeder_error_v2, reml_parse_stream_finish, reml_parse_stream_finish_v2,
    reml_parse_stream_outcome, reml_parse_stream_outcome_release,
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
use crate::reml_call;
use crate::run_config::RunConfig;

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
