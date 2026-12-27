//! Core Reml runtime crate.
//!
//! Provides runtime utilities, the capability model, I/O, configuration, and
//! test support shared by the frontend and embedded execution.
//! See [`runtime`] for execution entry points, [`run_config`] for settings,
//! and [`prelude`] for shared types.
//!
//! Feature flags enable additional diagnostics, numeric, time, and prelude functionality.

#![expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "stable C ABI exports remain safe Rust functions for generated callers and validate handles at the boundary; unsafe-signature migration requires a versioned ABI wave"
)]
#![expect(
    clippy::result_large_err,
    reason = "runtime APIs preserve structured diagnostic payloads by value; boxing is a versioned public-contract change"
)]
#![expect(
    clippy::missing_safety_doc,
    reason = "generated C ABI entry points document ownership at their modules and keep their exported signatures stable"
)]

use net_http_abi::build_string_map_value;
mod buffer_abi;
mod contract_handle_abi;
mod launch_capability_abi;
mod native_io_effect;
mod native_test_io;
pub use contract_handle_abi::{
    reml_rt_test_requirement_set_sample_v1, reml_runtime_list_singleton,
};
#[cfg(all(test, not(feature = "metrics")))]
use contract_handle_abi::{ContractAbiListHandle, ContractAbiRequirementSetHandle};
pub use launch_capability_abi::with_native_launch_capabilities;
mod lowering_scalar_abi;
pub use lowering_scalar_abi::{
    runtime_int_add_checked, runtime_int_div_checked, runtime_int_mul_checked,
    runtime_int_rem_checked, runtime_int_sub_checked, runtime_str_concat_parts,
};
mod tools_cst_owner_abi;
pub use tools_cst_owner_abi::reml_parse_green_cst_release_v1;
pub(crate) use tools_cst_owner_abi::store_cst_node_handle;
mod async_error_abi;
use async_error_abi::p50_receive_error;
mod native_value_ownership;
use native_value_ownership::{runtime_owned_list, runtime_owned_record};
mod native_value_access;
pub(crate) use native_value_access::p50_record_replace_field;
use native_value_access::{
    config_bool_from_value, config_i64_from_value, config_string_array_from_value, net_box_i64,
    net_field_ptr, net_option_i64, p50_errors_record_fields, p50_record_field, RemlAdt, RemlRecord,
    RemlTuple,
};
mod native_value_codec;
use native_value_codec::{
    config_string_from_value, net_box_bytes, net_box_string, net_bytes_from_value,
    net_string_from_value, runtime_abi_string_from_abi, runtime_abi_string_from_abi_allow_empty,
    runtime_box_string, runtime_string_from_abi, RemlArray,
};
pub(crate) use native_value_codec::{runtime_release_string_abi, runtime_string_to_abi};
mod text_conversion_abi;
pub use text_conversion_abi::{
    reml_runtime_std_parse_parse_f64, reml_runtime_std_parse_parse_f64_canonical,
    reml_runtime_std_text_convert_format_bool_v1, reml_runtime_std_text_convert_format_float_v1,
    reml_runtime_std_text_convert_format_int_v1, reml_runtime_std_text_convert_parse_bool_v1,
    reml_runtime_std_text_convert_parse_finite_float_v1,
    reml_runtime_std_text_convert_parse_float_v1, reml_runtime_std_text_convert_parse_int_v1,
    reml_runtime_std_text_from_int_v1,
};
mod text_bytes_abi;
pub use text_bytes_abi::{
    reml_runtime_std_text_append_v1, reml_runtime_std_text_builder_finish_v1,
    reml_runtime_std_text_builder_new_v1, reml_runtime_std_text_builder_push_str_v1,
    reml_runtime_std_text_byte_len_v1, reml_runtime_std_text_bytes_from_list_v1,
    reml_runtime_std_text_utf8_decode_v1, reml_std_text_as_bytes_export,
    reml_std_text_bytes_decode_utf8_export,
};
mod text_unicode_abi;
pub use text_unicode_abi::{
    reml_runtime_std_text_display_width, reml_runtime_std_text_find_v1,
    reml_runtime_std_text_log_grapheme_stats_v1, reml_runtime_std_text_replace_v1,
    reml_runtime_std_text_unicode_eq_bytes_v1, reml_runtime_std_text_unicode_eq_codepoint_v1,
    reml_runtime_std_text_unicode_grapheme_display_width_v1,
    reml_runtime_std_text_unicode_grapheme_graphemes_v1,
    reml_runtime_std_text_unicode_normalize_v1,
    reml_runtime_std_text_unicode_prepare_identifier_v1,
    reml_runtime_std_text_unicode_to_casefold_v1, reml_std_text_unicode_normalize_export,
    reml_std_text_unicode_prepare_identifier_export, Unicode_u002Enormalize,
    Unicode_u002Eprepare_identifier,
};
mod text_iteration_abi;
pub use text_iteration_abi::{
    reml_runtime_std_text_join_v1, reml_runtime_std_text_lines_v1, reml_runtime_std_text_split,
    reml_runtime_std_text_split_once_v1, reml_runtime_std_text_split_v1,
    reml_runtime_std_text_split_whitespace, reml_runtime_std_text_split_whitespace_v1,
    reml_runtime_std_text_string_chars, reml_runtime_std_text_string_split,
    reml_runtime_std_text_trim, reml_runtime_std_text_trim_v1, reml_runtime_std_text_unicode_chars,
    reml_runtime_std_text_unicode_chars_v1, reml_runtime_std_text_unicode_graphemes_v1,
};
mod text_scalar_abi;
pub use text_scalar_abi::{
    reml_runtime_std_text_contains_v1, reml_runtime_std_text_empty_v1,
    reml_runtime_std_text_ends_with_v1, reml_runtime_std_text_is_empty,
    reml_runtime_std_text_is_empty_v1, reml_runtime_std_text_starts_with_v1,
};
mod text_position_abi;
pub use text_position_abi::{
    reml_std_text_slice_by_byte_checked_v2, reml_std_text_slice_from_byte_checked_v2,
};
mod text_unicode_error_abi;
#[cfg(test)]
use text_scalar_abi::runtime_text_char_from_value;
pub use text_scalar_abi::{
    reml_runtime_std_text_char_at_v1, reml_runtime_std_text_char_is_alphabetic_v1,
    reml_runtime_std_text_char_is_alphanumeric_v1, reml_runtime_std_text_char_is_digit_v1,
    reml_runtime_std_text_char_is_numeric_v1, reml_runtime_std_text_char_is_punctuation_v1,
    reml_runtime_std_text_char_is_symbol_v1, reml_runtime_std_text_char_is_whitespace_v1,
    reml_runtime_std_text_char_is_xid_continue_v1, reml_runtime_std_text_char_is_xid_start_v1,
    reml_runtime_std_text_char_utf8_len_v1, reml_runtime_std_text_from_char_v1,
    reml_runtime_std_text_len_v1, reml_runtime_std_text_string_all_v1,
    reml_runtime_std_text_string_char_at_v1, reml_runtime_std_text_string_char_len_v1,
    reml_runtime_std_text_string_repeat_v1, reml_runtime_std_text_string_slice_from_v1,
    reml_runtime_std_text_string_slice_v1, reml_runtime_std_text_string_to_lowercase,
    reml_runtime_std_text_string_to_lowercase_v1, reml_runtime_std_text_string_to_uppercase,
    reml_runtime_std_text_string_to_uppercase_v1,
};
mod text_extensions_abi;
pub use text_extensions_abi::{
    reml_runtime_std_text_regex_run_v1, reml_runtime_std_text_template_filter_registry_empty_v1,
    RegexOptions_u002Edefault, RegexRunMode_u002Edefault, Regex_u002Ecompile, Regex_u002Eis_match,
    Regex_u002Erun, Regex_u002Eto_diagnostic, TemplateFilterRegistry_u002Eempty,
    Template_u002Ecompile, Template_u002Erender_to_string, Template_u002Eto_diagnostic,
};
mod tools_doc_abi;
pub use tools_doc_abi::{
    reml_runtime_std_text_doc_extract_v1, reml_runtime_std_text_doc_render_html_v1,
    reml_runtime_std_text_doc_render_markdown_v1, reml_runtime_std_text_doc_run_doctest_v1,
    Doc_u002Eextract, Doc_u002Erender_html, Doc_u002Erender_markdown, Doc_u002Erun_doctest,
};
mod text_pretty_abi;
pub use text_pretty_abi::{
    reml_closure_pretty_concat, reml_closure_pretty_cst_doc, reml_closure_pretty_cst_printer,
    reml_closure_pretty_group, reml_closure_pretty_nest, reml_closure_pretty_render,
    reml_closure_pretty_softline, reml_closure_pretty_text, reml_runtime_std_text_pretty_concat_v1,
    reml_runtime_std_text_pretty_cst_doc_v1, reml_runtime_std_text_pretty_cst_printer_v1,
    reml_runtime_std_text_pretty_group_v1, reml_runtime_std_text_pretty_line_v1,
    reml_runtime_std_text_pretty_nest_v1, reml_runtime_std_text_pretty_render_v1,
    reml_runtime_std_text_pretty_softline_v1, reml_runtime_std_text_pretty_text_v1,
    Pretty_u002Econcat, Pretty_u002Ecst_doc, Pretty_u002Ecst_printer, Pretty_u002Egroup,
    Pretty_u002Enest, Pretty_u002Erender, Pretty_u002Esoftline, Pretty_u002Etext,
};
mod tools_lsp_syntax_abi;
pub use tools_lsp_syntax_abi::{
    std_tools_lsp_diagnostic, std_tools_lsp_diagnostic_related, std_tools_lsp_diagnostic_release,
    std_tools_lsp_diagnostic_retain, std_tools_lsp_encode_publish,
    std_tools_lsp_encode_publish_versioned, std_tools_lsp_position, std_tools_lsp_position_release,
    std_tools_lsp_position_retain, std_tools_lsp_range, std_tools_lsp_range_release,
    std_tools_lsp_range_retain, std_tools_lsp_server, std_tools_lsp_server_release,
    std_tools_lsp_server_retain, std_tools_lsp_severity_error, std_tools_lsp_severity_hint,
    std_tools_lsp_severity_information, std_tools_lsp_severity_release,
    std_tools_lsp_severity_retain, std_tools_lsp_severity_warning, std_tools_lsp_utf16_character,
    std_tools_syntax_apply_standard_capabilities, std_tools_syntax_collect,
    std_tools_syntax_collect_with_source, std_tools_syntax_derive_model_release,
    std_tools_syntax_derive_model_retain, std_tools_syntax_lsp_capabilities_release,
    std_tools_syntax_lsp_capabilities_retain, std_tools_syntax_standard_capabilities,
};
#[cfg(test)]
use tools_lsp_syntax_abi::{
    StdToolsLspPositionHandle, StdToolsLspSeverityHandle, StdToolsSyntaxCapabilitiesHandle,
    StdToolsSyntaxDeriveModelHandle, StdToolsSyntaxServerHandle,
};
mod text_carrier_abi;
#[cfg(test)]
use text_carrier_abi::runtime_doc_page_clone;
#[cfg(test)]
use text_carrier_abi::runtime_text_grapheme_seq_owner;
pub(crate) use text_carrier_abi::runtime_text_locale_owner;
#[cfg(test)]
use text_carrier_abi::{
    release_text_opaque_owner, runtime_text_grapheme_owner, runtime_text_owner_payload,
    RuntimeTextOpaqueOwner, TEXT_CST_PRINTER_OWNER_RELEASES, TEXT_DOC_OWNER_RELEASES,
    TEXT_GRAPHEME_OWNER_RELEASES, TEXT_GRAPHEME_SEQ_OWNER_RELEASES, TEXT_LOCALE_OWNER_RELEASES,
    TEXT_OWNER_TEST_LOCK, TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES,
};

#[cfg(test)]
use text_carrier_abi::{runtime_pretty_cst_printer_owner, runtime_pretty_doc_owner};

mod text_format_abi;
pub use text_format_abi::reml_runtime_std_text_format;
mod bytes_array_abi;
mod text_utf8_decoder_abi;
pub use text_utf8_decoder_abi::{
    reml_runtime_std_text_utf8_decode_lossy_v1, reml_runtime_std_text_utf8_decoder_v1,
    reml_runtime_std_text_utf8_encode_v1, reml_runtime_std_text_utf8_feed_v1,
    reml_runtime_std_text_utf8_finish_v1,
};
mod tools_test_execution_abi;
pub use tools_test_execution_abi::{
    std_tools_test_assert_eq, std_tools_test_assert_eq_case, std_tools_test_assert_round_trip_case,
    std_tools_test_assert_snapshot, std_tools_test_at_offset, std_tools_test_case,
    std_tools_test_check, std_tools_test_error_expectation, std_tools_test_expectation_ast,
    std_tools_test_expectation_ast_rest, std_tools_test_expectation_ast_span,
    std_tools_test_expectation_error, std_tools_test_expectation_golden,
    std_tools_test_expectation_metrics, std_tools_test_expectation_recovered, std_tools_test_fail,
    std_tools_test_fuzz_bytes, std_tools_test_golden_case, std_tools_test_matcher_any,
    std_tools_test_matcher_exact, std_tools_test_matcher_list, std_tools_test_matcher_pattern,
    std_tools_test_matcher_record, std_tools_test_table_test,
};
mod tools_test_dsl_abi;
mod tools_test_error_abi;
pub use tools_test_dsl_abi::std_tools_test_test_parser;
#[path = "diagnostics/availability.rs"]
mod availability;
mod capability_abi_decode;
mod system_capability_abi;
pub use runtime_bridge_abi::reml_rt_test_register_bridge_sample_v1;
use std::ffi::{c_char, c_void};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(test)]
use std::sync::Arc;
pub use system_capability_abi::{
    reml_runtime_capability_name, reml_runtime_has_capability, reml_runtime_has_target_capability,
    reml_runtime_platform_capabilities, reml_runtime_platform_features,
    reml_runtime_platform_variant, reml_runtime_runtime_capabilities,
    reml_runtime_target_capabilities,
};

mod inspect_abi;
#[cfg(not(feature = "metrics"))]
pub(crate) use inspect_abi::record_observed_diagnostic;
pub use inspect_abi::reml_rt_test_audit_metadata_v1;
#[cfg(all(test, not(feature = "metrics")))]
use inspect_abi::GATE14_DIAGNOSTIC_EMITS;
#[cfg(not(feature = "metrics"))]
pub use inspect_abi::{
    reml_rt_test_build_inspect_diagnostic_v1, reml_rt_test_emit_inspect_audit_v1,
    reml_rt_test_emit_inspect_diagnostic_v1, reml_runtime_inspect_build_payload_diagnostic,
    reml_runtime_inspect_emit_payload_audit, reml_runtime_inspect_emitted_audit_event,
    reml_runtime_inspect_emitted_diagnostic_code, reml_runtime_inspect_emitted_guard_delta,
    reml_runtime_inspect_last_audit_event, reml_runtime_inspect_last_diagnostic_code,
    reml_runtime_inspect_last_guard_delta, reml_runtime_inspect_observed_audit_event,
    reml_runtime_inspect_observed_diagnostic_code, reml_runtime_inspect_observed_guard_delta,
};

pub use inspect_abi::{
    reml_rt_test_inspect_audit_event_v1, reml_rt_test_inspect_limits_hint_v1,
    reml_rt_test_inspect_registry_code_v1, reml_rt_test_inspect_scope_sample_v1,
    reml_rt_test_public_inspect_scope_sample_v1, reml_runtime_inspect_audit_event,
    reml_runtime_inspect_bridge_descriptor, reml_runtime_inspect_bridge_id,
    reml_runtime_inspect_capability_id, reml_runtime_inspect_contract_seed,
    reml_runtime_inspect_limits_hint, reml_runtime_inspect_payload_audit_event,
    reml_runtime_inspect_payload_code, reml_runtime_inspect_payload_hint,
    reml_runtime_inspect_registry_code, reml_runtime_inspect_requirement_set,
    reml_runtime_inspect_stage_requirement,
};

pub use inspect_abi::{
    reml_runtime_execution_metrics_registry, reml_runtime_execution_metrics_resolved_limits,
    reml_runtime_execution_metrics_sub_scope, reml_runtime_execution_scope,
    reml_runtime_inspect_scope_from_execution_scope, reml_runtime_metrics_registry_release,
    reml_runtime_metrics_registry_retain,
};

pub use inspect_abi::{
    reml_runtime_platform_info, reml_runtime_platform_info_release,
    reml_runtime_platform_info_retain,
};
#[cfg(all(test, not(feature = "metrics")))]
use inspect_abi::{
    InspectAbiExecutionMetricsScopeHandle, InspectAbiMetricsRegistryHandle,
    InspectAbiPlatformInfoHandle, InspectAbiResolvedLimitsHandle,
};

mod config_witness_abi;
#[cfg(test)]
use config_witness_abi::RuntimeConfigRecord;

mod schema_abi;
#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::migration_schema_from_value;
#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::runtime_schema_arc_clone;
pub use schema_abi::{
    reml_runtime_column_stats_release, reml_runtime_column_stats_retain,
    reml_runtime_compatibility_result_release, reml_runtime_compatibility_result_retain,
    reml_runtime_data_patch_release, reml_runtime_data_patch_retain,
    reml_runtime_data_schema_release, reml_runtime_data_schema_retain,
    reml_runtime_schema_version_release, reml_runtime_schema_version_retain,
};
#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::{
    runtime_registered_arc_clone, runtime_registered_arc_into_ptr, runtime_registered_arc_release,
    RuntimeColumnStatsResultOwner, RuntimeCompatibilityResultHandle, RuntimeSchemaVersionHandle,
    RUNTIME_COLUMN_STATS_HANDLES, RUNTIME_COLUMN_STATS_RESULT_OWNER_MAGIC,
    RUNTIME_COMPATIBILITY_RESULT_HANDLES, RUNTIME_SCHEMA_HANDLES, RUNTIME_SCHEMA_PATCH_HANDLES,
    RUNTIME_SCHEMA_VERSION_HANDLES,
};
#[cfg(test)]
use schema_abi::{runtime_schema_into_ptr, RuntimeSchemaHandle};

#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::RuntimeColumnStatsHandle;

mod schema_mapping_abi;
mod schema_patch_abi;
#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::{
    runtime_schema_patch_from_value, runtime_schema_patch_into_ptr, RuntimeSchemaPatchHandle,
    RuntimeSchemaPatchOperation,
};
pub use schema_mapping_abi::{apply_mapping_v1, prepare_mapping_v1};
#[cfg(test)]
use schema_patch_abi::runtime_schema_from_descriptor;
pub use schema_patch_abi::{
    reml_runtime_data_apply_patch, reml_runtime_data_combine_patches,
    reml_runtime_data_identity_patch, reml_runtime_data_replace_field_type_patch,
    reml_runtime_data_schema, reml_runtime_data_set_description_patch,
    reml_runtime_data_set_required_patch, reml_std_encode_schema_apply_patch_v1,
    reml_std_encode_schema_combine_patches_v1, reml_std_encode_schema_identity_patch_v1,
    reml_std_encode_schema_merge_patches_v1, reml_std_encode_schema_replace_field_type_v1,
    reml_std_encode_schema_set_description_v1, reml_std_encode_schema_set_required_v1,
};

mod schema_payload_abi;
#[cfg(all(test, not(feature = "metrics")))]
use schema_payload_abi::{
    runtime_box_schema_data_type, runtime_decode_schema_data_type_payload,
    runtime_decode_schema_diff_payload, runtime_field_attribute_from_descriptor,
    RUNTIME_TYPE_REF_SCHEMA_VERSION,
};

mod schema_composition_abi;
#[cfg(all(test, not(feature = "metrics")))]
use schema_abi::runtime_schema_version_into_ptr;
pub use schema_composition_abi::{
    reml_runtime_data_diff, reml_runtime_data_plan, reml_std_encode_schema_auto_version_schema_v1,
    reml_std_encode_schema_auto_version_schema_v2, reml_std_encode_schema_check_compatibility_v1,
    reml_std_encode_schema_check_compatibility_v2, reml_std_encode_schema_diff_v1,
    reml_std_encode_schema_intersect_schemas_v1, reml_std_encode_schema_plan_v1,
    reml_std_encode_schema_project_schema_v1, reml_std_encode_schema_schema_v1,
    reml_std_encode_schema_transform_data_v1, reml_std_encode_schema_transform_data_v2,
    reml_std_encode_schema_union_schemas_v1,
};

mod schema_quality_abi;
pub use schema_quality_abi::{
    reml_std_encode_schema_auto_fix_quality_issues_v1,
    reml_std_encode_schema_validate_data_quality_v1,
};

mod schema_inference_abi;
pub use schema_inference_abi::{
    reml_std_encode_schema_infer_schema_v1, reml_std_encode_schema_map_schema_v1,
    reml_std_encode_schema_merge_stats_v1, reml_std_encode_schema_update_stats_v1,
};

mod schema_metric_abi;
pub use schema_metric_abi::reml_std_encode_schema_as_metric_v1;

mod migration_abi;
#[cfg(all(test, not(feature = "metrics")))]
use migration_abi::RuntimeMigrationErrorHandle;
pub use migration_abi::{
    reml_runtime_migration_backup_before_migration, reml_runtime_migration_diff_to_table,
    reml_runtime_migration_estimate_migration_cost, reml_runtime_migration_render_summary,
    reml_runtime_migration_rollback_migration, reml_runtime_migration_validate_migration,
    reml_runtime_migration_verify_migration,
};
#[cfg(all(test, not(feature = "metrics"), feature = "experimental_migration"))]
use migration_abi::{
    RuntimeBackupHandle, RuntimeMigrationCostHandle, RuntimeMigrationPlanHandle,
    MIGRATION_BACKUP_RELEASES, MIGRATION_COST_RELEASES, MIGRATION_ERROR_RELEASES,
    MIGRATION_PLAN_RELEASES,
};

mod data_value_abi;
#[cfg(all(test, not(feature = "metrics")))]
use data_value_abi::RuntimeDataErrorValue;
use data_value_abi::{runtime_json_from_value, runtime_json_value, runtime_timestamp_value};
#[cfg(all(test, not(feature = "metrics")))]
use data_value_abi::{runtime_manifest_from_value, runtime_typed_manifest_from_value};

mod manifest_abi;
#[cfg(all(test, not(feature = "metrics")))]
use manifest_abi::runtime_decode_dsl_export_signature;
pub use manifest_abi::{
    reml_runtime_manifest_declared_effects, reml_runtime_manifest_iter_dsl,
    reml_runtime_manifest_load_manifest, reml_runtime_manifest_update_dsl_signature,
    reml_runtime_manifest_validate_manifest, reml_std_encode_manifest_as_manifest_v1,
    reml_std_encode_manifest_declared_effects_v1, reml_std_encode_manifest_iter_dsl_v1,
    reml_std_encode_manifest_load_manifest_v1, reml_std_encode_manifest_prepare_manifest_v1,
    reml_std_encode_manifest_update_dsl_signature_v1,
    reml_std_encode_manifest_validate_manifest_v1,
};

mod json_abi;
pub use json_abi::{
    reml_std_encode_json_array_v1, reml_std_encode_json_bool_v1, reml_std_encode_json_null_v1,
    reml_std_encode_json_number_v1, reml_std_encode_json_object_v1, reml_std_encode_json_string_v1,
};

mod abi_error_payload;
mod concurrency_duration_abi;
mod system_plugin_abi;
mod system_realtime_abi;
mod system_scheduler_abi;
pub use system_plugin_abi::{reml_runtime_bootstrap_plugin, reml_runtime_plugin_invoke};
mod net_audit_abi;
pub use net_audit_abi::{
    reml_runtime_net_http_request_audit, reml_runtime_net_http_response_audit,
    reml_runtime_net_tcp_connect_audit, reml_runtime_net_tcp_listen_audit,
    reml_runtime_net_udp_receive_audit, reml_runtime_net_udp_send_audit,
};
mod net_address_abi;
mod net_resolver;
mod owned_string_abi;
pub use net_address_abi::{
    reml_std_net_addr_format_socket_v1, reml_std_net_addr_parse_ip_v1,
    reml_std_net_addr_parse_socket_v1, reml_std_net_naming_error_kind_v1,
    reml_std_net_naming_resolve_async_v1, reml_std_net_naming_resolve_v1,
    reml_std_net_naming_reverse_v1,
};
mod net_error_abi;
#[cfg(all(test, not(feature = "metrics")))]
use net_error_abi::NetErrorKindTag;
mod net_http_abi;
mod net_http_audit;
mod net_http_stream;
pub use net_http_abi::{
    reml_std_net_http_client_drop, reml_std_net_http_client_release, Http_u002Eclient,
    Http_u002Erequest,
};
mod net_socket_abi;
mod net_socket_state;
pub use net_socket_abi::{
    TcpListener_u002Eclose, Tcp_u002Eaccept, Tcp_u002Eclose, Tcp_u002Econnect, Tcp_u002Elisten,
    Tcp_u002Eread, Tcp_u002Eshutdown, Tcp_u002Ewrite, Udp_u002Ebind, Udp_u002Eclose,
    Udp_u002Erecv_from, Udp_u002Esend_to,
};
mod net_url_abi;
pub use net_url_abi::{
    reml_std_net_url_field_v1, reml_std_net_url_resolve_v1, reml_std_net_url_string_field_v1,
    Url_u002Ebuild, Url_u002Eparse, Url_u002Eto_text,
};
mod system_signal_abi;
pub use system_signal_abi::{
    reml_platform_system_signal_from_runtime_info_v1, reml_platform_system_signal_raise_v1,
    reml_platform_system_signal_send_v1, reml_platform_system_signal_wait_v1,
};
mod system_daemon_abi;
pub use system_daemon_abi::{
    reml_platform_daemon_write_pid_file_v2, reml_runtime_daemon_daemonize,
    reml_runtime_daemon_write_pid_file, reml_source_daemon_daemonize,
};
#[cfg(any(unix, windows))]
mod platform_memory_abi;
mod platform_process_abi;
pub use platform_process_abi::{
    reml_platform_posix_process_kill_v2, reml_platform_posix_process_spawn_handle_v2,
    reml_platform_system_process_kill_v1, reml_std_platform_process_handle_drop,
    reml_std_platform_process_handle_release, std_u002Eplatform_u002Eposix_u002Eprocess_u002Ekill,
    std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn,
    std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle,
    std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait,
};
#[cfg(not(target_family = "wasm"))]
pub use platform_process_abi::{
    reml_platform_system_process_kill_v2, reml_platform_system_process_spawn_v1,
    reml_platform_system_process_wait_v1,
};
mod system_env_abi;
pub use system_env_abi::{
    reml_platform_system_env_has_capability, reml_platform_system_env_remove_env,
    reml_platform_system_env_set_env_v1,
};
#[cfg(not(target_family = "wasm"))]
pub use system_env_abi::{
    reml_runtime_system_env_cache_dir, reml_runtime_system_env_config_dir,
    reml_runtime_system_env_current_dir, reml_runtime_system_env_current_exe,
    reml_runtime_system_env_get, reml_runtime_system_env_home_dir,
    reml_runtime_system_env_temp_dir,
};
mod system_terminal_abi;
#[cfg(not(target_family = "wasm"))]
pub use system_terminal_abi::{
    reml_runtime_system_terminal_is_terminal, reml_runtime_system_terminal_read_secret,
    reml_runtime_system_terminal_size,
};
mod system_process_abi;
mod system_process_error_abi;
pub use system_process_abi::reml_runtime_system_process_child_release;
#[cfg(not(target_family = "wasm"))]
pub use system_process_abi::{
    reml_runtime_system_process_arg, reml_runtime_system_process_args,
    reml_runtime_system_process_command, reml_runtime_system_process_cwd,
    reml_runtime_system_process_env, reml_runtime_system_process_output,
    reml_runtime_system_process_spawn, reml_runtime_system_process_stdio,
    reml_runtime_system_process_terminate, reml_runtime_system_process_try_wait,
    reml_runtime_system_process_wait,
};
mod system_cli_abi;
pub use system_cli_abi::{
    reml_runtime_cli_builder_arg, reml_runtime_cli_builder_build, reml_runtime_cli_builder_command,
    reml_runtime_cli_builder_flag, reml_runtime_cli_builder_release,
    reml_runtime_cli_builder_retain, reml_runtime_cli_spec_release, reml_runtime_cli_spec_retain,
    reml_runtime_flags_builder, reml_runtime_flags_get_arg, reml_runtime_flags_get_flag,
    reml_runtime_flags_parse, reml_runtime_system_argv,
    reml_runtime_system_cli_arg_decoder_release, reml_runtime_system_cli_arg_decoder_retain,
    reml_runtime_system_cli_command, reml_runtime_system_cli_command_release,
    reml_runtime_system_cli_command_retain, reml_runtime_system_cli_dispatch,
    reml_runtime_system_cli_flag, reml_runtime_system_cli_option, reml_runtime_system_cli_parse,
    reml_runtime_system_cli_positional, reml_runtime_system_cli_render_help,
    reml_runtime_system_cli_subcommand,
};
mod actor_system_abi;
pub use actor_system_abi::{
    reml_runtime_actor_ask, reml_runtime_actor_in_memory_system, reml_runtime_actor_spawn_actor,
    reml_std_concurrency_actor_ask, reml_std_concurrency_actor_ask_with,
    reml_std_concurrency_actor_in_memory_system, reml_std_concurrency_actor_reply,
    reml_std_concurrency_actor_spawn_actor, reml_std_concurrency_actor_stop,
    reml_std_concurrency_actor_system_drop, reml_std_concurrency_actor_system_release,
    reml_std_concurrency_actor_tell,
};
mod actor_channel_abi;
pub use actor_channel_abi::{
    reml_runtime_actor_channel_metrics, reml_runtime_actor_close_channel,
    reml_runtime_actor_create_channel, reml_runtime_actor_receive, reml_runtime_actor_send,
    reml_runtime_actor_snapshot_channel_metrics, reml_std_concurrency_actor_channel_metrics,
    reml_std_concurrency_actor_receive, reml_std_concurrency_actor_snapshot_channel_metrics,
    reml_std_concurrency_channel_drop, reml_std_concurrency_channel_metrics_drop,
    reml_std_concurrency_channel_metrics_release, reml_std_concurrency_channel_release,
};
mod concurrency_resource_abi;
pub use concurrency_resource_abi::{
    reml_runtime_resource_cpu_quota_cores, reml_runtime_resource_limit_set_new,
    reml_runtime_resource_memory_limit_mebibytes, reml_std_concurrency_resource_cpu_quota_cores,
    reml_std_concurrency_resource_cpu_quota_fraction,
    reml_std_concurrency_resource_cpu_quota_milli_cores,
    reml_std_concurrency_resource_cpu_quota_normalize,
    reml_std_concurrency_resource_memory_limit_hard,
    reml_std_concurrency_resource_memory_limit_mebibytes,
    reml_std_concurrency_resource_memory_limit_relative,
    reml_std_concurrency_resource_memory_limit_relative_effective,
    reml_std_concurrency_resource_memory_limit_resolve,
    reml_std_concurrency_resource_memory_limit_resolve_with_environment,
    reml_std_concurrency_resource_resource_limit_set_new,
};
mod concurrency_sync_abi;
#[cfg(all(test, not(feature = "metrics")))]
use concurrency_sync_abi::{p50_rw_lock_owner, p50_semaphore_owner};
pub use concurrency_sync_abi::{
    reml_std_concurrency_sync_acquire, reml_std_concurrency_sync_barrier,
    reml_std_concurrency_sync_lock, reml_std_concurrency_sync_mutex,
    reml_std_concurrency_sync_once, reml_std_concurrency_sync_read,
    reml_std_concurrency_sync_rw_lock, reml_std_concurrency_sync_semaphore,
    reml_std_concurrency_sync_try_acquire, reml_std_concurrency_sync_try_lock,
    reml_std_concurrency_sync_try_read, reml_std_concurrency_sync_try_write,
    reml_std_concurrency_sync_wait, reml_std_concurrency_sync_with_lock,
    reml_std_concurrency_sync_with_permit, reml_std_concurrency_sync_write,
};
mod concurrency_task_abi;
#[cfg(all(test, not(feature = "metrics")))]
use concurrency_task_abi::{
    p50_future_ready_owner, p50_future_take_ready, p50_task_owner, p50_task_scope_owner,
};
pub use concurrency_task_abi::{
    reml_runtime_duration_from_millis, reml_runtime_task_future_map, reml_runtime_task_sleep_async,
};
pub use concurrency_task_abi::{
    reml_std_concurrency_task_cancel, reml_std_concurrency_task_cancellation,
    reml_std_concurrency_task_first_success, reml_std_concurrency_task_future_map,
    reml_std_concurrency_task_join_task, reml_std_concurrency_task_race,
    reml_std_concurrency_task_race_cancel_remaining,
    reml_std_concurrency_task_restart_strategy_permanent,
    reml_std_concurrency_task_scope_finish_registered, reml_std_concurrency_task_select,
    reml_std_concurrency_task_select_cancel_remaining, reml_std_concurrency_task_sleep_async,
    reml_std_concurrency_task_spawn, reml_std_concurrency_task_spawn_supervised,
    reml_std_concurrency_task_task_scope_cancel_all, reml_std_concurrency_task_task_scope_join_all,
    reml_std_concurrency_task_task_scope_spawn, reml_std_concurrency_task_timeout,
    reml_std_concurrency_task_try_race, reml_std_concurrency_task_with_deadline,
    reml_std_concurrency_task_yield_now,
};
mod concurrency_control_abi;
use concurrency_control_abi::{
    p50_cancellation_from_value, p50_cancellation_owner, p50_cancellation_requested,
    p50_deadline_from_value, p50_sync_deadline_error,
};
pub(crate) use concurrency_control_abi::{
    p50_deadline_gate, p50_deadline_owner, p50_monotonic_deadline_instant,
    p50_monotonic_deadline_owner, P50DeadlineGate,
};
mod concurrency_channel_abi;
pub use concurrency_channel_abi::{
    reml_std_concurrency_actor_close_channel, reml_std_concurrency_actor_create_channel,
    reml_std_concurrency_actor_send, reml_std_concurrency_channel_bounded,
    reml_std_concurrency_channel_capacity, reml_std_concurrency_channel_close,
    reml_std_concurrency_channel_is_closed, reml_std_concurrency_channel_receive,
    reml_std_concurrency_channel_send, reml_std_concurrency_channel_try_receive,
    reml_std_concurrency_channel_try_send,
};
mod concurrency_stream_abi;
pub use concurrency_stream_abi::{
    reml_runtime_std_concurrency_stream_from_iter, reml_runtime_std_concurrency_stream_with_plan,
    reml_runtime_std_concurrency_stream_with_resource_limits, reml_std_concurrency_stream_buffer,
    reml_std_concurrency_stream_cancel, reml_std_concurrency_stream_close,
    reml_std_concurrency_stream_collect, reml_std_concurrency_stream_filter,
    reml_std_concurrency_stream_from_iter, reml_std_concurrency_stream_from_receiver,
    reml_std_concurrency_stream_map, reml_std_concurrency_stream_next,
    reml_std_concurrency_stream_pipe, reml_std_concurrency_stream_prefetch,
    reml_std_concurrency_stream_request, reml_std_concurrency_stream_stream_batch_completed,
    reml_std_concurrency_stream_stream_batch_dropped,
    reml_std_concurrency_stream_stream_batch_items,
    reml_std_concurrency_stream_stream_batch_max_buffered,
    reml_std_concurrency_stream_stream_batch_pending, reml_std_concurrency_stream_with_plan,
    reml_std_concurrency_stream_with_resource_limits,
};
mod concurrency_atomic_abi;
pub use concurrency_atomic_abi::{
    reml_std_concurrency_atomic_compare_exchange, reml_std_concurrency_atomic_load,
    reml_std_concurrency_atomic_new,
};
mod numeric_checked_abi;
pub use numeric_checked_abi::{
    reml_runtime_std_math_clamp_checked_v1, reml_runtime_std_math_correlation_checked_v1,
    reml_runtime_std_math_histogram_checked_v1, reml_runtime_std_math_linear_regression_checked_v1,
    reml_runtime_std_math_mean_checked_v1, reml_runtime_std_math_percentile_checked_v1,
    reml_runtime_std_math_quantiles_checked_v1, reml_runtime_std_math_rolling_average_checked_v1,
    reml_runtime_std_math_round_to_checked_v1, reml_runtime_std_math_truncate_to_checked_v1,
    reml_runtime_std_math_variance_checked_v1, reml_runtime_std_math_z_score_checked_v1,
};
mod numeric_legacy_abi;
pub use numeric_legacy_abi::{
    std_u002Emath_u002Eclamp, std_u002Emath_u002Ecorrelation, std_u002Emath_u002Ehistogram,
    std_u002Emath_u002Elinear_regression, std_u002Emath_u002Emean, std_u002Emath_u002Epercentile,
    std_u002Emath_u002Equantiles, std_u002Emath_u002Erolling_average, std_u002Emath_u002Eround_to,
    std_u002Emath_u002Etruncate_to, std_u002Emath_u002Evariance, std_u002Emath_u002Ez_score,
};
#[cfg(test)]
mod test_threads;
mod collections_iter_owner;
mod numeric_iter_abi;
mod numeric_payload_abi;
use collections_iter_owner::runtime_box_iter_values;
#[cfg(test)]
use collections_iter_owner::runtime_box_iter_values_owned;
pub(crate) use collections_iter_owner::runtime_iter_values_from_input;
#[cfg(test)]
use collections_iter_owner::with_checked_iter_values;
#[cfg(test)]
use collections_iter_owner::RUNTIME_ITER_VALUE_RELEASES;
pub use collections_iter_owner::{
    reml_runtime_collections_iter_checked_from_v1,
    reml_runtime_collections_iter_collect_checked_v1, reml_runtime_collections_iter_release_v1,
};
mod collections_error_abi;
#[cfg(test)]
use collections_error_abi::runtime_collect_error;
#[cfg(test)]
use collections_error_abi::runtime_empty_audit_envelope_record;
mod collections_callback_abi;
pub use collections_callback_abi::{
    reml_std_collections_iter_collect_callbacks_export,
    reml_std_collections_iter_try_collect_callbacks_export,
};
mod collections_table_abi;
pub use collections_table_abi::{
    reml_std_collections_table_load_csv_export,
    reml_std_collections_table_load_csv_with_header_export,
};
mod collections_set_abi;
mod collections_value_abi;
use collections_set_abi::{collections_set_into_ptr, runtime_set_values};
pub use collections_set_abi::{
    reml_std_collections_set_contains_export, reml_std_collections_set_difference_export,
    reml_std_collections_set_empty_set_export, reml_std_collections_set_from_list_export,
    reml_std_collections_set_insert_export, reml_std_collections_set_intersection_export,
    reml_std_collections_set_is_empty_export, reml_std_collections_set_release,
    reml_std_collections_set_retain, reml_std_collections_set_to_list_export,
    reml_std_collections_set_union_export, Set_u002Econtains, Set_u002Edifference,
    Set_u002Eempty_set, Set_u002Efrom_list, Set_u002Einsert, Set_u002Eis_empty, Set_u002Eto_list,
};
mod collections_map_abi;
#[cfg(test)]
use collections_map_abi::runtime_map_insert_borrowed_values_owned_map;
pub use collections_map_abi::{
    reml_std_collections_map_contains_export, reml_std_collections_map_from_list_export,
    reml_std_collections_map_from_pairs_export, reml_std_collections_map_get_export,
    reml_std_collections_map_keys_export, reml_std_collections_map_merge_export,
    reml_std_collections_map_remove_export, reml_std_collections_map_to_list_export,
    reml_std_collections_map_values_export, Map_u002Econtains, Map_u002Efrom_list, Map_u002Eget,
    Map_u002Eto_list,
};
use collections_map_abi::{
    runtime_boxed_string_equals_abi, runtime_map_entries, runtime_map_insert_owned_local,
};
mod collections_iter_abi;
pub use collections_iter_abi::{
    reml_std_collections_iter_all_export, reml_std_collections_iter_any_export,
    reml_std_collections_iter_chunks_export, reml_std_collections_iter_drop_export,
    reml_std_collections_iter_filter_export, reml_std_collections_iter_find_export,
    reml_std_collections_iter_flat_map_export, reml_std_collections_iter_map_export,
    reml_std_collections_iter_take_export, reml_std_collections_iter_try_fold_export,
    reml_std_collections_iter_windows_export, reml_std_collections_iter_zip_export, Iter_u002Edrop,
    Iter_u002Efilter, Iter_u002Emap, Iter_u002Etake, Iter_u002Etry_fold, Iter_u002Ezip,
};
mod collections_container_abi;
mod collections_key_abi;
pub use collections_container_abi::{
    reml_std_collections_iter_collect_map_export, reml_std_collections_iter_collect_set_export,
    reml_std_collections_iter_collect_table_export, Iter_u002Ecollect_list,
};
mod collections_list_abi;
pub use collections_list_abi::{
    reml_runtime_list_filter, reml_runtime_list_head, reml_runtime_list_is_empty,
    reml_runtime_list_length, reml_runtime_list_pop_front, reml_runtime_list_range,
    reml_runtime_list_reverse, reml_runtime_list_zip, reml_runtime_std_collections_list_filter,
    reml_runtime_std_collections_list_is_empty, reml_runtime_std_collections_list_length,
    reml_runtime_std_collections_list_pop_front, reml_runtime_std_collections_list_reverse,
    reml_runtime_std_collections_list_zip, reml_std_collections_list_any_export,
    reml_std_collections_list_contains_export, reml_std_collections_list_find_index_export,
    reml_std_collections_list_fold_export, reml_std_collections_list_for_each_export,
    reml_std_collections_list_from_iter_export, reml_std_collections_list_get_export,
    reml_std_collections_list_insert_export, reml_std_collections_list_len_export,
    reml_std_collections_list_map_export, reml_std_collections_list_pop_back_export,
    reml_std_collections_list_remove_export, reml_std_collections_list_singleton_export,
    reml_std_collections_list_slice_export, reml_std_collections_list_sort_by_export,
    reml_std_collections_list_to_iter_export,
};
use collections_list_abi::{
    runtime_build_ptr_list_payload, runtime_collect_ptr_list, runtime_list_push_back_owned_local,
};
pub(crate) use collections_list_abi::{runtime_random_build_sample, runtime_random_list_len};
mod io_metadata_abi;
pub use io_metadata_abi::{
    reml_runtime_io_copy, reml_runtime_io_metadata, reml_runtime_io_metadata_permissions,
    reml_runtime_io_metadata_size, reml_runtime_io_permissions_unix_mode,
    reml_runtime_io_permissions_windows_attributes,
};
mod audit_context_abi;
mod audit_dispatch_abi;
pub use audit_context_abi::{
    reml_runtime_system_audit_apply_policy, reml_runtime_system_audit_with_context,
};
#[cfg(test)]
use audit_context_abi::{runtime_audit_context_sidecar, runtime_audit_event_label};
mod errors_adt_abi;
pub use errors_adt_abi::{
    reml_std_errors_ensure_not_null_v1, reml_std_errors_ensure_v1,
    reml_std_errors_option_and_then_v1, reml_std_errors_option_map_v1,
    reml_std_errors_option_none_v1, reml_std_errors_option_ok_or_v1,
    reml_std_errors_option_some_v1, reml_std_errors_result_and_then_v1,
    reml_std_errors_result_err_v1, reml_std_errors_result_is_err_v1,
    reml_std_errors_result_is_ok_v1, reml_std_errors_result_map_error_v1,
    reml_std_errors_result_map_v1, reml_std_errors_result_ok_v1,
    reml_std_errors_result_unwrap_or_v1,
};
mod errors_diagnostic_abi;
pub use errors_diagnostic_abi::{
    reml_std_errors_diagnostic_from_error_closure_v1, reml_std_errors_diagnostic_from_error_v1,
    reml_std_errors_diagnostic_redact_v1, reml_std_errors_diagnostic_render_v1,
    reml_std_errors_diagnostic_with_cause_v1, reml_std_errors_diagnostic_with_context_v1,
    reml_std_errors_diagnostic_with_source_v1,
};
mod availability_abi;
pub use availability_abi::{
    reml_std_errors_availability_denied_v1, reml_std_errors_availability_require_v1,
    reml_std_errors_availability_unavailable_v1, reml_std_errors_availability_unsupported_v1,
};
mod diagnostic_payload_abi;
pub(crate) use diagnostic_payload_abi::{
    runtime_build_guard_diagnostic_payload, runtime_guard_diagnostic_from_public,
};
mod change_set_abi;
mod json_payload_abi;
#[cfg(all(test, not(feature = "metrics")))]
use change_set_abi::runtime_decode_change_set_payload;
mod config_legacy_abi;
pub use config_legacy_abi::{
    reml_runtime_config_apply_diff_fixture, reml_runtime_config_apply_diff_legacy,
    reml_runtime_config_compare_fixture, reml_runtime_config_compare_legacy,
    reml_runtime_config_load_legacy, reml_runtime_config_parse_yaml_stream_legacy,
    reml_runtime_config_validate_legacy,
};
mod config_compat_abi;
mod config_diagnostic_abi;
mod config_fixture_abi;
mod config_payload_abi;
pub use config_compat_abi::{
    reml_runtime_config_compatibility_default, reml_runtime_config_compatibility_profile,
    reml_runtime_config_compatibility_profile_for_stage, reml_runtime_config_compatibility_stable,
    reml_runtime_config_resolve_compat, reml_runtime_config_with_compat,
};
mod config_generic_abi;
pub use config_generic_abi::{
    reml_runtime_config_load, reml_runtime_config_parse_yaml_stream, reml_runtime_config_validate,
};
mod config_patch_abi;
pub use config_patch_abi::{
    reml_runtime_config_apply_diff, reml_runtime_config_compare, reml_runtime_config_decode_patch,
    reml_runtime_config_encode_patch, reml_runtime_config_patch_changes,
};

/// C ABI input decoders, checked envelopes, and panic sanitization.
pub mod abi;
/// Runtime audit logging and metadata.
pub mod audit;
/// Capability model and registry.
pub use reml_runtime_core::capability;
/// Runtime support for command-line interfaces.
pub mod cli;
/// Collection implementations.
pub use reml_runtime_core::collections;
/// Configuration and manifests.
pub use reml_runtime_core::config;
/// portable digest / UUID formatting provider.
mod crypto_digest;
/// Data schemas and changes, implemented by a shared native-independent provider.
pub mod data;
/// Diagnostic data structures and transport.
pub mod diagnostics;
/// Documentation and metadata.
pub mod doc;
/// DSL execution support.
pub mod dsl;
/// Embedding API for the C ABI.
pub mod embedding;
/// Portable `std.encode` codecs and stream adapters.
pub mod encode_codec;
/// Environment variable support.
/// FFI support.
pub mod ffi;
/// I/O runtime.
#[path = "../../libraries/std/io/src/mod.rs"]
pub mod io;
/// Language server support.
pub mod lsp;
/// Native intrinsics and audit integration.
pub mod native;
/// Numeric utilities for the standard library.
#[path = "../../libraries/std/numeric/src/mod.rs"]
pub mod numeric;
/// portable `std.math` checked arithmetic / conversion ABI.
#[path = "numeric/checked_convert.rs"]
mod numeric_checked_convert;
/// portable `std.observability.log` structured logging runtime.
pub mod observability;
/// Deterministic archive fixture provider for `reml-official-archive`.
pub mod official_archive;
/// Deterministic in-memory provider for `reml-official-db`.
pub mod official_db;
/// Deterministic MIME fixture provider for `reml-official-encode`.
pub mod official_encode;
/// Compiled ICU4X data provider for `reml-official-locale`.
pub mod official_locale;
/// Deterministic conformance provider for `reml-official-math`.
pub mod official_math;
pub mod official_net;
/// Bridge and metric conformance provider for `reml-official-observe`.
pub mod official_observe;
/// Immutable tooling snapshot provider for `reml-official-parse`.
pub mod official_parse;
/// Bounded deterministic conformance provider for `reml-official-testing`.
pub mod official_testing;
pub mod official_text;
pub mod official_time;
/// Parser runtime.
pub mod parse;
/// Paths and path security.
#[path = "../../libraries/std/path/src/mod.rs"]
pub mod path;
/// Direct access to platform operations.
pub mod platform;
/// Standard prelude.
pub mod prelude;
#[path = "../profiles/shared/src/mod.rs"]
mod profile_capability;
/// Deterministic conformance provider for `reml-profile-gpu`.
#[path = "../profiles/gpu/src/mod.rs"]
pub mod profile_gpu;
#[path = "../profiles/gpu-gui/src/mod.rs"]
mod profile_graphics;
/// Deterministic conformance provider for `reml-profile-gui`.
#[path = "../profiles/gui/src/mod.rs"]
pub mod profile_gui;
/// Deterministic runtime profile provider for `reml-profile-host`.
#[path = "../profiles/host/src/mod.rs"]
pub mod profile_host;
/// 機器に依存しない音声処理と出力セッション。
#[cfg(reml_audio)]
#[path = "../profiles/audio/src/mod.rs"]
pub mod profile_audio;
/// Deterministic conformance provider for `reml-profile-media`.
#[path = "../profiles/media/src/mod.rs"]
pub mod profile_media;
/// Native network provider for `reml-profile-net`.
#[path = "../profiles/net/src/mod.rs"]
pub mod profile_net;
/// Transactional package provider for `reml-profile-package`.
#[path = "../profiles/package/src/mod.rs"]
pub mod profile_package;
/// Generation-tracked runtime profile provider for `reml-profile-platform`.
#[path = "../profiles/platform/src/mod.rs"]
pub mod profile_platform;
/// Bounded HTTP service provider for `reml-profile-service`.
#[path = "../profiles/service/src/mod.rs"]
pub mod profile_service;
/// Signal subscription provider for `reml-profile-system`.
#[path = "../profiles/system/src/mod.rs"]
pub mod profile_system;
/// Deterministic runtime profile provider for `reml-profile-web`.
#[path = "../profiles/web/src/mod.rs"]
pub mod profile_web;
/// Runtime configuration.
pub mod run_config;
/// Core runtime execution.
pub mod runtime;
/// `std.system.runtime` bridge / capability C ABI owner.
mod runtime_bridge_abi;
/// Internal capabilities for platform calls.
pub(crate) mod runtime_capability;
/// Stage checks, implemented by a shared native-independent provider.
pub mod stage {
    pub use reml_runtime_core::stage::*;
}
/// Standard library ABI facade and generated contracts.
mod stdlib;
/// System operations.
pub mod system;
/// Test support.
pub mod test;
/// Test-only helpers.
pub mod test_support;
/// portable `std.testing` assertion / fixture provider.
pub mod testing;
/// Strings and text operations.
#[path = "../../libraries/std/text/src/mod.rs"]
pub mod text;
/// Time support, with feature flags for additional clock and metrics provider functionality.
#[path = "../../libraries/std/time/src/mod.rs"]
pub mod time;
/// Low-level Unicode APIs, including legacy `std.text.unicode` compatibility.
pub mod unicode;
/// Case-folding C ABI for Unicode compatibility and the native bridge.
mod unicode_casefold_ffi;

/// Re-exports the public capability API.
pub use capability::{
    contract::{CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet},
    descriptor::{
        CapabilityDescriptor, CapabilityId, CapabilityIsolationLevel, CapabilityMetadata,
        CapabilityPermission, CapabilityProvider, CapabilitySandboxProfile,
        CapabilitySecurityMetadata, CapabilitySecuritySignature, CapabilityTimestamp, EffectTag,
    },
    registry::{CapabilityDescriptorList, CapabilityError, CapabilityRegistry},
};
#[cfg(test)]
pub(crate) use diagnostics::emit_guard_diagnostic;
pub use diagnostics::{
    emit_runtime_warning, reml_runtime_diag_add_hint, reml_runtime_diag_attach_audit,
    reml_runtime_diag_attach_audit_parts, reml_runtime_diag_builder, reml_runtime_diag_emit,
    reml_runtime_diag_finish, reml_runtime_diag_with_code,
    reml_runtime_diagnostics_builder_checked_v1, reml_runtime_diagnostics_builder_release_v1,
    reml_runtime_diagnostics_emit_checked_v1, reml_runtime_diagnostics_finish_checked_v1,
    reml_runtime_diagnostics_release_v1, reml_runtime_diagnostics_with_code_checked_v1,
    take_runtime_abi_diagnostics,
};
/// Re-exports parser FFI helper APIs.
pub use parse::ffi as parse_ffi;
pub use runtime_bridge_abi::{
    reml_runtime_acquire_bridge, reml_runtime_describe_bridge, reml_runtime_register_bridge,
    reml_runtime_verify_capability, reml_runtime_verify_capability_stage,
    reml_runtime_verify_requirement_set,
};
/// Re-exports the public stage check API.
pub use stage::{PublicStageConversionError, StageId, StageParseError, StageRequirement};

/// Minimal C ABI string for the Gate 5 canonical import smoke test.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RuntimeAbiString {
    pub data: *const i8,
    pub length: i64,
}

#[cfg(test)]
#[path = "runtime_tests/checked_scalar_runtime_tests.rs"]
mod checked_scalar_runtime_tests;

const REML_TAG_STRING: u32 = 4;
const REML_TAG_TUPLE: u32 = 5;
const REML_TAG_INT: u32 = 1;
const REML_TAG_FLOAT: u32 = 2;
const REML_TAG_BOOL: u32 = 3;
const REML_TAG_RECORD: u32 = 6;
const REML_TAG_CHAR: u32 = 10;
const REML_TAG_ARRAY: u32 = 11;
const REML_TAG_ADT: u32 = 8;
const REML_TAG_CLOSURE: u32 = 7;
const REML_TAG_FOREIGN_OWNER: u32 = 16;
const REML_TAG_LIST: u32 = 17;
const REML_TAG_MAP: u32 = 18;
const REML_TAG_SET: u32 = 9;
const REML_TAG_CELL: u32 = 19;
const REML_TAG_REF: u32 = 20;
const REML_TAG_TABLE: u32 = 21;
const REML_TAG_VEC: u32 = 22;

const RESULT_TAG_OK: i32 = 0;
const RESULT_TAG_ERR: i32 = 1;

#[repr(C)]
struct NativeEffectDefer {
    previous: *mut Self,
    action: unsafe extern "C" fn(*mut c_void),
    environment: *mut c_void,
}

unsafe extern "C" {
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    fn reml_path_has_native_style(value: *mut c_void) -> bool;
    fn reml_unbox_string(ptr: *mut c_void) -> crate::parse::ffi::reml_string_t;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_box_u64(value: u64) -> *mut c_void;
    fn reml_boxed_int_is_unsigned(ptr: *mut c_void) -> bool;
    fn reml_box_float(value: f64) -> *mut c_void;
    fn reml_box_bool(value: u8) -> *mut c_void;
    fn reml_unbox_bool(ptr: *mut c_void) -> bool;
    fn reml_unbox_i64(ptr: *mut c_void) -> i64;
    fn reml_unbox_float(ptr: *mut c_void) -> f64;
    fn reml_unbox_char(ptr: *mut c_void) -> u32;
    fn reml_box_char(value: u32) -> *mut c_void;
    fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    fn reml_string_release(value: crate::parse::ffi::reml_string_t);
    fn reml_string_register_owned_data(data: *const c_char);
    // Preserve the target C char signedness for the native const char* ABI.
    fn reml_field_access(target: *mut c_void, field: *const c_char) -> *mut c_void;
    fn reml_record_pattern_field(
        target: *mut c_void,
        field: *const c_char,
        legacy_index: *const c_char,
    ) -> *mut c_void;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_array_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_array_length(value: *mut c_void) -> i64;
    fn reml_tuple_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_tuple_get(tuple_ptr: *mut c_void, index: i64) -> *mut c_void;
    fn reml_call(callee: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void;
    fn reml_call_propagating(callee: *mut c_void, argc: i64, argv: *mut *mut c_void)
        -> *mut c_void;
    fn reml_call_with_owned_args_v1(
        callee: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
        layouts: *mut c_void,
        propagating: bool,
    ) -> *mut c_void;
    fn reml_effect_defer_push(
        entry: *mut NativeEffectDefer,
        action: unsafe extern "C" fn(*mut c_void),
        environment: *mut c_void,
    );
    fn reml_effect_defer_pop(entry: *mut NativeEffectDefer);
    fn reml_panic_generation() -> u64;
    fn reml_result_ok_payload(payload: *mut c_void) -> *mut c_void;
    fn reml_result_err_payload(payload: *mut c_void) -> *mut c_void;
    fn reml_is_ctor_tag(ptr: *mut c_void, tag: i32) -> bool;
    fn reml_adt_payload(ptr: *mut c_void) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_adt_nullary_shared(tag: i32) -> *mut c_void;
    fn reml_source_metadata_adt(
        value: *mut c_void,
        constructor_name: *mut crate::parse::ffi::reml_string_t,
    ) -> bool;
    fn reml_source_metadata_record(
        value: *mut c_void,
        field_schema: *mut crate::parse::ffi::reml_string_t,
    ) -> bool;
    fn reml_source_metadata_register_record(
        value: *mut c_void,
        field_schema: *const u8,
        schema_length: i64,
    );
    fn reml_private_audit_context_register(value: *mut c_void, json: *const c_char, length: i64);
    fn reml_private_audit_context_lookup(
        value: *mut c_void,
        json: *mut crate::parse::ffi::reml_string_t,
    ) -> bool;
    fn List_u002Eempty() -> *mut c_void;
    fn List_u002Epush_front(list_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn List_u002Epush_back(list_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn List_u002Eiter(list_ptr: *mut c_void) -> *mut c_void;
    fn Map_u002Eempty_map() -> *mut c_void;
    fn Map_u002Einsert(map_ptr: *mut c_void, key: usize, value: usize) -> *mut c_void;
    fn reml_map_remove(
        map_ptr: *mut c_void,
        key: usize,
        removed_out: *mut *mut c_void,
    ) -> *mut c_void;
    fn reml_collection_value_compare(lhs: usize, rhs: usize) -> i32;
    fn reml_collection_key_equals(lhs: usize, rhs: usize) -> bool;
    fn reml_collection_key_order(lhs: usize, rhs: usize) -> i32;
    fn reml_std_collections_map_contains_key(map_ptr: *mut c_void, key: *mut c_void) -> bool;
    fn reml_set_new() -> *mut c_void;
    fn reml_set_insert(set_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn reml_set_insert_collected(set_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn reml_set_contains(set_ptr: *mut c_void, value_ptr: *mut c_void) -> i32;
    fn reml_private_table_new() -> *mut c_void;
    fn reml_private_table_insert(
        table: *mut c_void,
        key: *mut c_void,
        value: *mut c_void,
        previous: *mut *mut c_void,
    ) -> bool;
    fn reml_private_table_find(table: *mut c_void, key: *mut c_void) -> *mut *mut c_void;
    fn reml_private_table_len(table: *mut c_void) -> i64;
    fn reml_private_table_remove(
        table: *mut c_void,
        key: *mut c_void,
        removed_key: *mut *mut c_void,
        removed_value: *mut *mut c_void,
    ) -> bool;
    fn mem_alloc(size: usize) -> *mut c_void;
    fn reml_box_i64_shared(value: i64) -> *mut c_void;
    fn inc_ref(ptr: *mut c_void);
    fn dec_ref(ptr: *mut c_void);
    fn reml_foreign_owner_new(payload: *mut c_void, release_fn: *mut c_void) -> *mut c_void;
    fn reml_foreign_owner_payload(owner: *mut c_void) -> *mut c_void;
    fn reml_foreign_owner_payload_for(owner: *mut c_void, release_fn: *mut c_void) -> *mut c_void;
    fn reml_object_register_finalizer(
        object: *mut c_void,
        context: *mut c_void,
        finalizer: extern "C" fn(*mut c_void) -> i32,
    ) -> bool;
    fn reml_std_concurrency_task_cancel_token_is_cancelled_handle(token_handle: *mut c_void)
        -> i32;

    fn reml_runtime_io_copy_resources(reader: *mut c_void, writer: *mut c_void) -> *mut c_void;
    fn reml_std_io_read_line_v2(buffered_reader: *mut c_void) -> *mut c_void;
}

#[cfg(test)]
#[path = "runtime_tests/p50_system_audit_abi_tests.rs"]
mod p50_system_audit_abi_tests;

#[cfg(test)]
#[path = "runtime_tests/p50_errors_abi_tests.rs"]
mod p50_errors_abi_tests;

fn runtime_box_option_string(value: Option<&str>) -> *mut c_void {
    value.map_or(std::ptr::null_mut(), |value| unsafe {
        runtime_box_string(value)
    })
}

unsafe fn runtime_config_unit_payload() -> *mut c_void {
    unsafe { runtime_box_string("") }
}

#[cfg(test)]
#[path = "runtime_tests/p50_text_portable_conversion_tests.rs"]
mod p50_text_portable_conversion_tests;

#[cfg(test)]
#[path = "runtime_tests/mini_lisp_facade_tests.rs"]
mod mini_lisp_facade_tests;

fn p50_foreign_payload(value: *mut c_void) -> Option<*mut c_void> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) };
    (!payload.is_null()).then_some(payload)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "runtime_tests/p50_system_env_process_second_runtime_tests.rs"]
mod p50_system_env_process_second_runtime_tests;

#[cfg(test)]
#[path = "runtime_tests/std_text_arc_lifecycle_tests.rs"]
mod std_text_arc_lifecycle_tests;

#[cfg(test)]
#[path = "runtime_tests/p50_system_config_compat_abi_tests.rs"]
mod p50_system_config_compat_abi_tests;

#[cfg(test)]
#[path = "runtime_tests/p50_system_config_generic_witness_tests.rs"]
mod p50_system_config_generic_witness_tests;

#[cfg(all(test, not(feature = "metrics")))]
#[path = "runtime_tests/p50_system_diagnostics_public_adapter_tests.rs"]
mod p50_system_diagnostics_public_adapter_tests;

fn ok_result(payload: *mut c_void) -> *mut c_void {
    unsafe { reml_result_ok_payload(payload) }
}

#[cfg(test)]
#[path = "runtime_tests/std_tools_arc_lifecycle_tests.rs"]
mod std_tools_arc_lifecycle_tests;

#[no_mangle]
pub extern "C" fn Option_u002Eis_some(value: *mut c_void) -> bool {
    !value.is_null()
}

#[cfg(test)]
#[path = "runtime_tests/checked_collections_iter_tests.rs"]
mod checked_collections_iter_tests;

#[no_mangle]
pub extern "C" fn std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len(
    value: crate::parse::ffi::reml_string_t,
) -> i64 {
    let text = unsafe { runtime_string_from_abi(value) };
    crate::platform::mac::cocoa::nsstring_utf16_len(&text)
        .map(|len| len as i64)
        .unwrap_or(-1)
}

#[cfg(all(test, not(feature = "metrics")))]
#[path = "runtime_tests/runtime_abi_tests.rs"]
mod runtime_abi_tests;

#[cfg(test)]
#[path = "runtime_tests/common_native_boundary_tests.rs"]
mod common_native_boundary_tests;

#[cfg(test)]
#[path = "native_children_lifecycle_tests.rs"]
mod native_children_lifecycle_tests;
