//! Parser engine implementation and runtime-internal C bridge.
//!
//! The public `std.parse` ABI is defined and checked by `stdlib::parse::abi` and the generated
//! v3 provider projection. The exports in this file implement that provider.
//! The contract retains legacy spellings for compatibility only.

mod input_budget;
use input_budget::input_budget_failure;

mod unicode_security;
#[cfg(test)]
use unicode_security::confusable_script;
pub use unicode_security::{
    reml_parse_require_nfc, reml_parse_warn_confusable, reml_std_parse_forbid_bidi_controls_v1,
    reml_std_parse_identifier_v1,
};

mod numeric_errors;
pub use numeric_errors::{
    reml_parse_parse_u64, reml_std_parse_numeric_overflow_error_v1,
    reml_std_parse_numeric_parse_error_v1,
};

mod native_values;
#[cfg(test)]
use native_values::i64_from_value;
use native_values::{bool_from_value, field_ptr, record_field_count, usize_from_value};

mod parser_handles;
pub(crate) use parser_handles::parser_from_ptr;
use parser_handles::parser_into_ptr;
pub use parser_handles::{reml_parse_parser_release, reml_parse_parser_retain};

mod native_lists;
#[cfg(test)]
use native_lists::decode_linked_list_nodes;
pub(crate) use native_lists::string_list_from_value;
use native_lists::{list_nodes_from_value, ListDecodeError};

mod native_strings;
pub use native_strings::reml_parse_string_release;
use native_strings::{
    box_string_from_str, string_from_ptr, string_from_ptr_checked, string_from_value,
    string_value_from_str,
};

mod space_tokens;
pub use space_tokens::{
    reml_parse_keyword, reml_parse_keyword_with, reml_parse_symbol, reml_parse_symbol_with,
};

mod space_connection;
pub use space_connection::{
    reml_parse_lexeme, reml_parse_lexeme_with, reml_parse_padded, reml_parse_space_id,
    reml_parse_sync_to, reml_parse_with_space, reml_std_parse_token_v1, reml_std_parse_trim_v1,
    reml_std_parse_trim_with_v1,
};

mod locations;
pub use locations::{reml_parse_location_map, reml_parse_location_merge, reml_parse_position};

mod recovery_parsers;
pub use recovery_parsers::{
    reml_parse_panic_block, reml_parse_panic_until, reml_parse_recover, reml_parse_recover_missing,
    reml_parse_recover_until, reml_parse_recover_with_context, reml_parse_recover_with_default,
    reml_parse_recover_with_insert,
};

mod parser_boundaries;
use parser_boundaries::parser_as_unit;
pub use parser_boundaries::{
    reml_parse_between, reml_parse_delimited, reml_parse_located, reml_parse_preceded,
    reml_parse_spanned, reml_parse_terminated,
};
mod span_codec;
#[cfg(test)]
use span_codec::input_position_from_value;
use span_codec::make_span;
#[cfg(test)]
use span_codec::span_from_value;
pub use span_codec::{reml_parse_span_empty, reml_parse_span_new};

mod repetition_parsers;
#[cfg(test)]
use repetition_parsers::repeat_bounds;
pub use repetition_parsers::{
    reml_parse_many, reml_parse_many1, reml_parse_many_till, reml_parse_repeat,
    reml_parse_repeat_max_option_to_i64, reml_parse_sep_by, reml_parse_sep_by1,
    reml_std_parse_skip_many_v1,
};

mod unary_controls;
pub use unary_controls::{
    reml_parse_attempt, reml_parse_cut, reml_parse_cut_here, reml_parse_lookahead,
    reml_parse_not_followed_by, reml_parse_opt, reml_parse_trace,
};

mod callback_parsers;
pub use callback_parsers::{reml_parse_and_then, reml_parse_map, reml_parse_map_unit};

mod binary_parsers;
pub use binary_parsers::{
    reml_parse_choice, reml_parse_or, reml_parse_skip_l, reml_parse_skip_r, reml_parse_then,
};

mod label_parsers;
pub use label_parsers::{reml_parse_label, reml_parse_label_with};

mod terminal_parsers;
pub use terminal_parsers::{
    reml_parse_eof, reml_parse_fail, reml_parse_fail_error, reml_parse_fail_with_expectations,
    reml_parse_ok, reml_parse_ok_value,
};

mod do_notation;
pub use do_notation::reml_parse_do_notation;

mod token_parsers;
pub use token_parsers::{
    reml_parse_token_any, reml_parse_token_decode, reml_parse_token_kind, reml_parse_token_lexeme,
    reml_parse_token_position, reml_parse_token_view_any, reml_parse_token_view_kind,
    reml_parse_token_view_lexeme,
};

mod byte_parsers;
pub use byte_parsers::{
    reml_parse_bytes_any, reml_parse_bytes_bit_fields, reml_parse_bytes_bit_pattern,
    reml_parse_bytes_byte, reml_parse_bytes_byte_range, reml_parse_bytes_crc32,
    reml_parse_bytes_length_prefixed_u16_be, reml_parse_bytes_length_prefixed_u16_le,
    reml_parse_bytes_length_prefixed_u8, reml_parse_bytes_magic, reml_parse_bytes_remaining,
    reml_parse_bytes_signed, reml_parse_bytes_take, reml_parse_bytes_u16_be,
    reml_parse_bytes_u16_le, reml_parse_bytes_u32_be, reml_parse_bytes_u32_le, reml_parse_bytes_u8,
    reml_parse_bytes_unsigned_wide, reml_parse_bytes_varint, reml_parse_bytes_varint_wide,
    reml_parse_bytes_zigzag,
};

mod kind_runners;
pub use kind_runners::{
    reml_parse_observe, reml_parse_observe_bytes, reml_parse_run_bytes, reml_parse_run_tokens,
};

mod versioned_runner;
pub use versioned_runner::reml_parse_run_v2;

mod cst_runner;
#[cfg(test)]
use cst_runner::lossless_cst_from_source;
pub use cst_runner::reml_parse_run_with_cst;
pub(crate) use cst_runner::run_tooling_cst;

mod portable_runner;
pub use portable_runner::{reml_parse_parse_all_v1, reml_parse_parse_prefix_v1};

mod result_records;
pub(crate) use result_records::make_parse_error_value;
use result_records::make_partial_result_record;

mod partial_runner;
pub use partial_runner::reml_parse_run_partial;

mod text_runner;
pub use text_runner::reml_parse_run;

mod line_boundaries;
pub use line_boundaries::{reml_std_parse_bol_v1, reml_std_parse_eol_v1};

mod till_parser;
pub use till_parser::reml_std_parse_till_v1;

mod predicate_parsers;
pub use predicate_parsers::{
    reml_std_parse_satisfy_v1, reml_std_parse_take_while1_v1, reml_std_parse_take_while_v1,
};

mod input_slices;
use input_slices::invalid_text_parser;
pub use input_slices::{
    reml_std_parse_grapheme_v1, reml_std_parse_take_codepoints_v1, reml_std_parse_take_v1,
};

mod character_parsers;
pub use character_parsers::{
    reml_option_is_none_value, reml_parse_char, reml_std_parse_none_of_v1,
    reml_std_parse_one_of_v1, reml_std_parse_peek_v1,
};

mod text_literals;
#[cfg(test)]
use text_literals::casefold_for_tests as runtime_nfkc_casefold;
pub use text_literals::{
    reml_parse_expect_keyword, reml_parse_expect_symbol, reml_parse_string_case_insensitive,
    reml_std_parse_string_v1,
};

mod unicode_classes;
pub use unicode_classes::{
    reml_std_parse_unicode_category_v1, reml_std_parse_unicode_property_v1,
    reml_std_parse_unicode_script_v1,
};

mod comment_parsers;
pub use comment_parsers::{reml_std_parse_comment_block_v1, reml_std_parse_comment_line_v1};

mod whitespace_parsers;
pub use whitespace_parsers::{
    reml_parse_space, reml_std_parse_hspace0_v1, reml_std_parse_hspace1_v1,
    reml_std_parse_line_ending_v1, reml_std_parse_spaces0_v1, reml_std_parse_vspace0_v1,
    reml_std_parse_whitespace_v1,
};

mod position_layout;
pub use position_layout::{
    reml_parse_layout_token, reml_std_parse_column_v1, reml_std_parse_indent_eq_v1,
    reml_std_parse_indent_gt_v1, reml_std_parse_layout_v1,
};

mod floating_literals;
pub use floating_literals::reml_std_parse_float_v1;

mod integer_literals;
pub use integer_literals::{
    reml_std_parse_int10_v1, reml_std_parse_int_auto_v1, reml_std_parse_int_v1,
};

mod config_trivia;
#[cfg(test)]
use config_trivia::validate_config_trivia_profile;
pub use config_trivia::{
    reml_std_parse_config_lexeme_v1, reml_std_parse_config_symbol_v1,
    reml_std_parse_config_trivia_v1,
};

mod recursive_parser;
pub use recursive_parser::{
    reml_parse_rec_cell_new, reml_parse_rec_cell_parser, reml_parse_rec_cell_set,
    reml_parse_recursive, reml_parse_rule, reml_parse_rule_with,
};

mod plan_result_projection;

pub(in crate::parse) mod runtime_plan_execution;
pub(in crate::parse) const EFFECTIVE_PARSER_LIMITS: &str = "parser_effective_limits";
#[cfg(test)]
use reml_parse_plan::{
    execute as execute_shared_plan, ExecutionLimits as PlanExecutionLimits,
    VerifyLimits as PlanVerifyLimits,
};
#[cfg(test)]
use reml_parse_plan::{DiagnosticCause, DiagnosticSeverity, WhitespaceClass};
use runtime_plan_execution::{run_registered_plan, run_registered_plan_with_offset};

mod literal_parsers;
#[cfg(test)]
use literal_parsers::{decode_string_literal_body, dedent_multiline_body};
pub use literal_parsers::{
    reml_std_parse_char_lit_v1, reml_std_parse_string_lit_v1, reml_std_parse_string_multiline_v1,
    reml_std_parse_string_raw_hash_v1, reml_std_parse_string_raw_v1,
};

mod operator_builder;
#[cfg(test)]
use operator_builder::{
    inspect_legacy_op_builder as legacy_op_builder_arc_from_ptr,
    inspect_precedence_builder as precedence_builder_arc_from_ptr,
};
pub use operator_builder::{
    reml_op_level_add_infixl, reml_op_level_add_infixn, reml_op_level_add_infixr,
    reml_op_level_add_postfix, reml_op_level_add_prefix, reml_op_level_add_ternary,
    reml_parse_chainl1, reml_parse_chainr1, reml_parse_opbuilder_build, reml_parse_opbuilder_level,
    reml_parse_opbuilder_new, reml_parse_opbuilder_release, reml_parse_opbuilder_retain,
    reml_parse_precedence, reml_parse_precedence_build, reml_parse_precedence_builder_release,
    reml_parse_precedence_builder_retain, reml_parse_precedence_level,
};

mod registered_handles;

#[cfg(test)]
use stream_runtime::{
    reml_parse_stream_continuation, reml_parse_stream_continuation_v2,
    runtime_parse_stream_cancel_id, runtime_stream_id,
};
mod stream_runtime;
pub use stream_runtime::{
    reml_parse_resume, reml_parse_run_stream, reml_parse_run_stream_v2, reml_parse_stream_cancel,
    reml_parse_stream_cancel_v2, reml_parse_stream_config, reml_parse_stream_config_drop,
    reml_parse_stream_config_release, reml_parse_stream_config_release_v2,
    reml_parse_stream_config_retain, reml_parse_stream_config_v2,
    reml_parse_stream_continuation_drop, reml_parse_stream_continuation_release,
    reml_parse_stream_continuation_release_v2, reml_parse_stream_demand_hint,
    reml_parse_stream_feeder, reml_parse_stream_feeder_bytes, reml_parse_stream_feeder_drop,
    reml_parse_stream_feeder_error_v2, reml_parse_stream_feeder_release,
    reml_parse_stream_feeder_retain, reml_parse_stream_finish, reml_parse_stream_finish_v2,
    reml_parse_stream_outcome, reml_parse_stream_outcome_drop, reml_parse_stream_outcome_release,
    reml_parse_stream_outcome_release_v2, reml_parse_stream_outcome_retain,
    reml_parse_stream_received_bytes_v2, reml_parse_stream_reclaimed_bytes_v2,
    reml_parse_stream_rest_v2, reml_parse_stream_resume, reml_parse_stream_resume_bytes,
    reml_parse_stream_resume_bytes_v2, reml_parse_stream_resume_v2, reml_parse_stream_run,
    reml_parse_stream_run_v2_session, reml_parse_stream_status, reml_parse_stream_status_v2,
    reml_parse_stream_to_result, reml_parse_stream_to_result_v2, reml_parse_stream_with_lex,
};

#[cfg(test)]
use reml_parse_plan::InputKind;
#[cfg(test)]
use runtime_plans::{next_rule_id, register_runtime_plan};
mod runtime_plans;
use runtime_plans::{
    next_plan_identity, parser_into_ptr_with_plan, primitive_runtime_plan, runtime_plan_from_ptr,
    unary_runtime_plan, RuntimePlanHandle,
};

#[cfg(test)]
mod value_display_tests;

#[cfg(test)]
mod callback_host_tests;

#[cfg(test)]
use reml_parse_plan::{CallbackError, CallbackHost};

mod callback_host;
#[cfg(test)]
use callback_host::runtime_callback_result;

mod callback_carriers;
use callback_carriers::{OwnedClosurePtr, OwnedValuePtr};

mod plan_value_projection;
#[cfg(test)]
use plan_value_projection::{materialize_runtime_plan_result_value, runtime_plan_value_to_ptr};

mod value_display;
use value_display::source_metadata;

#[cfg(test)]
mod plan_value_projection_tests;

mod config_profiles;
#[cfg(test)]
use config_profiles::recovery_profile_arc_from_ptr;
pub use config_profiles::{
    reml_parse_parse_limits_default, reml_parse_parse_limits_new, reml_parse_parse_limits_release,
    reml_parse_parse_limits_retain, reml_parse_recovery_mode_collect,
    reml_parse_recovery_mode_fail_fast, reml_parse_recovery_profile_new,
    reml_parse_recovery_profile_release, reml_parse_recovery_profile_retain,
    reml_parse_recovery_profile_with_sync_token,
};

mod run_config;
#[cfg(test)]
use run_config::configured_limit;
use run_config::default_run_config;
#[cfg(test)]
use run_config::{apply_run_config_extension, run_config_arc_from_ptr, run_config_is_default};
pub use run_config::{
    reml_parse_run_config_builder, reml_parse_run_config_builder_finish,
    reml_parse_run_config_builder_with_extension, reml_parse_run_config_default,
    reml_parse_run_config_release, reml_parse_run_config_retain, reml_parse_run_config_with_lex,
    reml_parse_run_config_with_limits, reml_parse_run_config_with_recovery,
};

mod lexer_output;
pub use lexer_output::{
    reml_parse_lexer_output_drop, reml_parse_lexer_output_observe, reml_parse_lexer_output_release,
    reml_parse_lexer_output_retain, reml_parse_lexer_output_to_json, reml_parse_lexer_spec_decode,
    reml_parse_tokenize,
};

mod lex_profile;
use lex_profile::lex_profile_arc_from_ptr;
pub use lex_profile::{
    reml_parse_identifier_profile_ascii_compat, reml_parse_identifier_profile_unicode,
    reml_parse_lex_profile_new, reml_parse_lex_profile_release, reml_parse_lex_profile_retain,
};

mod error_ownership;
#[cfg(test)]
use error_ownership::structured_diagnostics_json;
use error_ownership::{
    parse_error_into_ptr, parse_error_ref_from_ptr, structured_diagnostic_count,
};
pub use error_ownership::{reml_parse_error_release, reml_parse_error_retain};

mod result_ownership;
#[cfg(test)]
use result_ownership::parse_result_identity;
use result_ownership::register_parse_result_span;
pub use result_ownership::{
    reml_parse_diagnostics_first_message, reml_parse_result_release, reml_parse_result_retain,
    reml_parse_result_span,
};

#[cfg(test)]
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};

#[cfg(test)]
use crate::parse::combinator::Reply;
use crate::parse::combinator::{self, InputPosition, ParseError, Parser};

use crate::run_config::RunConfig;

use reml_parse_plan::{compose_binary, PlanDiagnostic, PlanNode};

#[allow(non_camel_case_types)]
#[repr(C)]
/// Opaque parser handle exposed through the FFI.
pub struct reml_parse_parser_t {
    _private: [u8; 0],
}

#[allow(non_camel_case_types)]
#[repr(C)]
/// Opaque left-recursion cell handle exposed through the FFI.
pub struct reml_parse_rec_cell_t {
    _private: [u8; 0],
}

#[allow(non_camel_case_types)]
#[repr(C)]
/// Opaque RunConfig handle exposed through the FFI.
pub struct reml_parse_run_config_t {
    _private: [u8; 0],
}

#[allow(non_camel_case_types)]
#[repr(C)]
/// Opaque parse error handle exposed through the FFI.
pub struct reml_parse_error_t {
    _private: [u8; 0],
}

#[allow(non_camel_case_types)]
#[repr(C)]
#[derive(Clone, Copy)]
/// UTF-8 string representation used by the FFI.
pub struct reml_string_t {
    pub data: *const u8,
    pub length: i64,
}

#[allow(non_camel_case_types)]
#[repr(C)]
#[derive(Clone, Copy)]
/// Parse result returned through the FFI.
pub struct reml_parse_result_t {
    pub value: *mut c_void,
    pub diagnostics: *mut c_void,
}

/// Status of a versioned parse result.
#[allow(non_camel_case_types)]
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum reml_parse_status_t {
    Ok = 0,
    ParseError = 1,
    InvalidParser = 2,
    InvalidInput = 3,
    CapabilityUnavailable = 4,
}

/// Parse result envelope that preserves its status and diagnostic count.
#[repr(C)]
pub struct reml_parse_result_v2_t {
    pub abi_version: u32,
    pub status: reml_parse_status_t,
    pub value: *mut c_void,
    pub diagnostics: *mut c_void,
    pub diagnostic_count: usize,
}

#[allow(non_camel_case_types)]
#[repr(C)]
/// Array representation used by the FFI.
pub struct reml_array_t {
    pub len: i64,
    pub items: *mut *mut c_void,
}

#[allow(non_camel_case_types)]
#[repr(C)]
/// Singly linked list node used by the FFI.
pub struct reml_list_node_t {
    pub head: *mut c_void,
    pub tail: *mut reml_list_node_t,
}

#[allow(non_camel_case_types)]
#[repr(C)]
struct reml_record_t {
    field_count: i64,
    values: *mut *mut c_void,
}

#[allow(non_camel_case_types)]
#[repr(C)]
struct reml_adt_t {
    tag: i32,
    payload: *mut c_void,
}

extern "C" {
    fn mem_alloc(size: usize) -> *mut c_void;
    // Use the target's c_char type to match native const char* and the other registry declarations.
    fn reml_string_register_owned_data(data: *const c_char);
    fn reml_string_release_checked(value: reml_string_t) -> bool;
    fn reml_call(callee: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void;
    #[expect(
        dead_code,
        reason = "reserved parse array constructor for generated ABI adapters"
    )]
    fn reml_array_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn List_u002Eempty() -> *mut c_void;
    fn List_u002Epush_back(list_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_box_float(value: f64) -> *mut c_void;
    fn reml_box_bool(value: u8) -> *mut c_void;
    fn reml_box_char(value: u32) -> *mut c_void;
    fn reml_box_string(value: reml_string_t) -> *mut c_void;
    fn reml_unbox_i64(ptr: *mut c_void) -> i64;
    fn reml_unbox_float(ptr: *mut c_void) -> f64;
    fn reml_unbox_bool(ptr: *mut c_void) -> bool;
    fn reml_unbox_char(ptr: *mut c_void) -> u32;
    fn reml_unbox_string(ptr: *mut c_void) -> reml_string_t;
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    // Preserve the target C char signedness for the native const char* ABI.
    fn reml_field_access(target: *mut c_void, field: *const c_char) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_tuple_from(len: i64, items: *mut *mut c_void) -> *mut c_void;
    #[cfg(test)]
    fn reml_tuple_get(tuple: *mut c_void, index: i64) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_result_ok_payload(payload: *mut c_void) -> *mut c_void;
    fn reml_result_err_payload(payload: *mut c_void) -> *mut c_void;
    fn reml_source_metadata_adt(value: *mut c_void, name: *mut reml_string_t) -> bool;
    fn reml_source_metadata_record(value: *mut c_void, schema: *mut reml_string_t) -> bool;
    fn reml_source_metadata_register_record(
        value: *mut c_void,
        field_schema: *const u8,
        schema_length: i64,
    );
    fn reml_private_diagnostic_register(value: *mut c_void, json: *const u8, length: i64);
    fn inc_ref(ptr: *mut c_void);
    fn dec_ref(ptr: *mut c_void);
    fn reml_op_level_new(builder_ptr: *mut c_void) -> *mut c_void;
}

const REML_TAG_INT: u32 = 1;
const REML_TAG_FLOAT: u32 = 2;
const REML_TAG_BOOL: u32 = 3;
const REML_TAG_STRING: u32 = 4;
const REML_TAG_TUPLE: u32 = 5;
const REML_TAG_RECORD: u32 = 6;
const REML_TAG_CLOSURE: u32 = 7;
const REML_TAG_ADT: u32 = 8;
const REML_TAG_CHAR: u32 = 10;
const REML_TAG_ARRAY: u32 = 11;
const REML_TAG_LIST: u32 = 17;

static UNIT_VALUE: u8 = 0;
const OPTION_NONE_CHAR_SENTINEL: u32 = 0x10_FFFF;

#[derive(Clone, Copy)]
/// Wraps a value pointer exchanged through the FFI.
pub(crate) struct ParseValue(*mut c_void);

unsafe impl Send for ParseValue {}
unsafe impl Sync for ParseValue {}

impl ParseValue {
    /// Gets the raw pointer.
    fn ptr(self) -> *mut c_void {
        self.0
    }
}

impl Eq for ParseValue {}

pub(crate) fn parse_value_from_ptr(ptr: *mut c_void) -> ParseValue {
    ParseValue(ptr)
}

pub(crate) type FfiParser = Parser<ParseValue>;

/// Returns the shared pointer for the FFI unit value.
fn unit_value() -> ParseValue {
    ParseValue(&UNIT_VALUE as *const u8 as *mut c_void)
}

fn canonical_parse_value_ptr(value: ParseValue) -> *mut c_void {
    let ptr = value.ptr();
    if ptr == unit_value().ptr() {
        std::ptr::null_mut()
    } else {
        ptr
    }
}

/// Projects a value into the nullable carrier for `ParseResult.value`.
///
/// A regular Reml Unit is a null pointer, but null in `ParseResult<Unit>.value`
/// means None. A successful unit therefore needs a non-null owned marker.
/// The backend's ordinary retain and release operations expect an object header,
/// so keep the parser's static sentinel internal and create a zero-field record
/// as the uniquely owned marker.
fn materialize_parse_result_value(value: ParseValue) -> *mut c_void {
    if value.ptr() == unit_value().ptr() {
        unsafe { reml_record_from(0, std::ptr::null_mut()) }
    } else {
        value.ptr()
    }
}

/// Builds an owned List from borrowed inputs and releases the previous local list owner.
unsafe fn list_push_back_owned_local(list: *mut c_void, value: *mut c_void) -> *mut c_void {
    let next = unsafe { List_u002Epush_back(list, value) };
    unsafe { dec_ref(list) };
    next
}

#[cfg(test)]
#[path = "ffi/tests/typed_parse_config_contract_tests.rs"]
mod typed_parse_config_contract_tests;

#[cfg(test)]
#[path = "ffi/tests/p13_parse_second_owner_tests.rs"]
mod p13_parse_second_owner_tests;

#[cfg(test)]
#[path = "ffi/tests/precedence_builder_lifecycle_tests.rs"]
mod precedence_builder_lifecycle_tests;

#[cfg(test)]
#[path = "ffi/tests/p50_parse_portable_runner_tests.rs"]
mod p50_parse_portable_runner_tests;

#[cfg(test)]
#[path = "ffi/tests/p13_parse_third_provider_tests.rs"]
mod p13_parse_third_provider_tests;

#[cfg(test)]
#[path = "ffi/tests/abi_decoder_tests.rs"]
mod abi_decoder_tests;

#[cfg(test)]
#[path = "ffi/tests/canonical_execution_differential_tests.rs"]
mod canonical_execution_differential_tests;

#[cfg(test)]
#[path = "ffi/tests/declarative_lexer_abi_tests.rs"]
mod declarative_lexer_abi_tests;

#[cfg(test)]
#[path = "ffi/trim_token_tests.rs"]
mod trim_token_tests;

#[cfg(test)]
mod thin_carriers_tests;
