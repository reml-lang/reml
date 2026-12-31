//! Library operations that run Reml functions and leave their panics to the generated caller.
//! Waits that raise a cancellation of the running task are listed as well.
//!
//! The runtime returns an ignored value after such a panic, so every route that calls one of
//! these symbols checks for a panic once it has released its own temporaries. The runtime side
//! is `runtime/src/callback.rs` and `reml_call_checked_v1`.

use super::{builtin_api_routes, LlvmBuilder, LlvmInstr, MirExpr};
use reml_api_ids::StdApiId;

/// Sorted, so that a lookup can use binary search.
const LIBRARY_CALLBACKS: &[&str] = &[
    "Iter_u002Ezip",
    "List_u002Efilter",
    "Option_u002Emap",
    "Option_u002Eok_or",
    "Option_u002Etap_some",
    "Result_u002Eand_then",
    "Result_u002Emap",
    "Result_u002Etap_err",
    "Result_u002Etap_ok",
    "Test_u002Efuzz_bytes",
    "Test_u002Etable_test",
    "reml_official_math_map_v1",
    "reml_official_math_reduce_v1",
    "reml_official_observe_trace_in_span_v1",
    "reml_official_testing_benchmark_v1",
    "reml_official_testing_property_run_v1",
    "reml_private_parse_run_with_span_v1",
    "reml_std_collections_iter_all",
    "reml_std_collections_iter_any",
    "reml_std_collections_iter_chunks",
    "reml_std_collections_iter_collect_callbacks",
    "reml_std_collections_iter_find",
    "reml_std_collections_iter_windows",
    "reml_std_collections_iter_zip",
    "reml_std_collections_list_any",
    "reml_std_collections_list_filter",
    "reml_std_collections_list_find_index",
    "reml_std_collections_list_for_each",
    "reml_std_collections_list_map",
    "reml_std_collections_list_sort_by",
    "reml_std_collections_map_merge",
    "reml_std_concurrency_actor_spawn_actor",
    "reml_std_concurrency_stream_collect",
    "reml_std_concurrency_stream_next",
    "reml_std_concurrency_stream_pipe",
    "reml_std_concurrency_sync_once",
    "reml_std_concurrency_sync_with_lock",
    "reml_std_concurrency_sync_with_permit",
    "reml_std_concurrency_task_result_v1",
    "reml_std_concurrency_task_retry_v1",
    "reml_std_concurrency_task_task_scope_join_all",
    "reml_std_concurrency_task_with_deadline",
    "reml_std_encode_schema_apply_mapping_v1",
    "reml_std_encode_schema_auto_fix_quality_issues_v1",
    "reml_std_encode_schema_infer_schema_v1",
    "reml_std_encode_schema_schema_v1",
    "reml_std_encode_schema_update_stats_v1",
    "reml_std_encode_schema_validate_data_quality_v1",
    "reml_std_errors_ensure_not_null_v1",
    "reml_std_errors_ensure_v1",
    "reml_std_errors_option_and_then_v1",
    "reml_std_errors_option_map_v1",
    "reml_std_errors_option_ok_or_v1",
    "reml_std_errors_result_and_then_v1",
    "reml_std_errors_result_map_error_v1",
    "reml_std_errors_result_map_v1",
    "reml_std_io_log_io",
    "reml_std_io_stream_flush_v1",
    "reml_std_io_stream_read_exact_v1",
    "reml_std_io_stream_read_v1",
    "reml_std_io_stream_write_all_v1",
    "reml_std_io_stream_write_v1",
    "reml_std_parse_location_map",
    "reml_std_parse_parse_all_v1",
    "reml_std_parse_parse_prefix_v1",
    "reml_std_parse_precedence_level",
    "reml_std_parse_recursive",
    "reml_std_parse_run",
    "reml_std_parse_run_bytes",
    "reml_std_parse_run_partial",
    "reml_std_parse_run_tokens",
    "reml_std_parse_run_tokens_v1",
    "reml_std_parse_run_v2",
    "reml_std_parse_run_with_cst",
    "reml_std_parse_stream_finish",
    "reml_std_parse_stream_finish_owned_v3",
    "reml_std_parse_stream_finish_v2",
    "reml_std_parse_stream_finish_v2_owned_v3",
    "reml_std_parse_stream_resume_bytes_v2",
    "reml_std_parse_stream_resume_v2",
    "reml_std_parse_stream_run",
    "reml_std_parse_stream_run_v2_session",
    "reml_std_system_audit_audit_with_policy",
    "reml_std_system_audit_emit",
    "reml_std_system_cli_dispatch",
    "reml_std_system_cli_parse",
    "reml_std_system_config_decode_patch",
    "reml_std_system_config_encode_patch",
    "reml_std_system_config_patch_changes",
    "reml_std_system_process_args",
    "reml_std_text_join_v1",
    "reml_std_text_string_all_v1",
    "std_u002Emath_u002Ecorrelation",
    "std_u002Emath_u002Ehistogram",
    "std_u002Emath_u002Elinear_regression",
    "std_u002Emath_u002Emean",
    "std_u002Emath_u002Epercentile",
    "std_u002Emath_u002Equantiles",
    "std_u002Emath_u002Erolling_average",
    "std_u002Emath_u002Evariance",
];

pub(super) fn can_panic(symbol: &str) -> bool {
    LIBRARY_CALLBACKS.binary_search(&symbol).is_ok()
}

/// Functions whose lowering picks one of the symbols above without a direct route.
const LOWERED_CALLBACKS: &[&str] = &[
    "std.collections.iter.collect",
    "std.collections.list.filter",
    "std.errors.ensure",
    "std.errors.ensure_not_null",
    "std.errors.option.and_then",
    "std.errors.option.map",
    "std.errors.option.ok_or",
    "std.errors.result.and_then",
    "std.errors.result.map",
    "std.errors.result.map_error",
    "std.io.stream.flush",
    "std.io.stream.read_exact",
    "std.io.stream.write",
    "std.io.stream.write_all",
    "std.parse.cst.run_with_cst",
    "std.parse.cst.run_with_cst_shared",
    "std.parse.op.precedence",
    "std.parse.run",
    "std.parse.run_partial",
    "std.system.audit.emit",
    "std.system.config.decode_patch",
];

pub(super) fn reference_can_panic(expr: &MirExpr) -> bool {
    expr.std_api_id.is_some_and(|id| {
        builtin_api_routes::resolve_direct_symbol(id).is_some_and(can_panic)
            || LOWERED_CALLBACKS
                .iter()
                .any(|path| id == StdApiId::from_canonical_path(path))
    })
}

/// Checks for a panic after the instructions so far, which end with a call to `symbol` and the
/// release of its temporaries.
pub(super) fn checkpoint(symbol: &str, instrs: &[LlvmInstr], ssa: &mut LlvmBuilder) {
    if ssa.record_panic_checkpoint && can_panic(symbol.trim_start_matches('@')) {
        ssa.panic_checkpoint = Some(instrs.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_sorted_and_unique() {
        assert!(LIBRARY_CALLBACKS.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
