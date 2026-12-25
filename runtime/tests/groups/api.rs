//! ランタイムの公開 API。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../abi_symbol_contract.rs"]
mod abi_symbol_contract;
#[path = "../async_runtime.rs"]
mod async_runtime;
#[path = "../async_timeout.rs"]
mod async_timeout;
#[path = "../audit_capability.rs"]
mod audit_capability;
#[path = "../audit_snapshot.rs"]
mod audit_snapshot;
#[path = "../audit_validation.rs"]
mod audit_validation;
#[path = "../authoring_test_contract.rs"]
mod authoring_test_contract;
#[path = "../bridge_stage_records.rs"]
mod bridge_stage_records;
#[path = "../buffered_reader.rs"]
mod buffered_reader;
#[path = "../capability_handle_metadata.rs"]
mod capability_handle_metadata;
#[path = "../capability_registry.rs"]
mod capability_registry;
#[path = "../capability_text_audit.rs"]
mod capability_text_audit;
#[path = "../data_quality_stats_phase_a.rs"]
mod data_quality_stats_phase_a;
#[path = "../diagnostics_audit_integration.rs"]
mod diagnostics_audit_integration;
#[path = "../fiber_audit.rs"]
mod fiber_audit;
#[path = "../file_ops.rs"]
mod file_ops;
#[path = "../foreign_owner.rs"]
mod foreign_owner;
#[path = "../grapheme_conformance.rs"]
mod grapheme_conformance;
#[path = "../gri2_cell_sync_repro.rs"]
mod gri2_cell_sync_repro;
#[path = "../gri5_p0_runtime_regressions.rs"]
mod gri5_p0_runtime_regressions;
#[path = "../iter_numeric_props.rs"]
mod iter_numeric_props;
#[path = "../leak_detection.rs"]
mod leak_detection;
#[path = "../lsp_versioned_publish.rs"]
mod lsp_versioned_publish;
#[path = "../manifest.rs"]
mod manifest;
#[path = "../metrics_capability.rs"]
mod metrics_capability;
#[path = "../normalization_conformance.rs"]
mod normalization_conformance;
#[path = "../p13_system_fifth.rs"]
mod p13_system_fifth;
#[path = "../p13_system_fourth.rs"]
mod p13_system_fourth;
#[path = "../p13_system_second.rs"]
mod p13_system_second;
#[path = "../p13_system_sixth.rs"]
mod p13_system_sixth;
#[path = "../p13_system_third.rs"]
mod p13_system_third;
#[path = "../p50_math_test_second.rs"]
mod p50_math_test_second;
#[path = "../parse_combinator.rs"]
mod parse_combinator;
#[path = "../parse_embedded.rs"]
mod parse_embedded;
#[path = "../parse_plugin_runtime.rs"]
mod parse_plugin_runtime;
#[path = "../path_glob.rs"]
mod path_glob;
#[path = "../path_normalize.rs"]
mod path_normalize;
#[path = "../path_security.rs"]
mod path_security;
#[path = "../path_string_utils.rs"]
mod path_string_utils;
#[path = "../phase5_performance_contract.rs"]
mod phase5_performance_contract;
#[path = "../platform_layering_phase_e.rs"]
mod platform_layering_phase_e;
#[path = "../plugin_action_contract.rs"]
mod plugin_action_contract;
#[path = "../plugin_loader.rs"]
mod plugin_loader;
#[path = "../plugin_manager.rs"]
mod plugin_manager;
#[path = "../plugin_registry.rs"]
mod plugin_registry;
#[path = "../profile_net_recheck.rs"]
mod profile_net_recheck;
#[path = "../requirement_set.rs"]
mod requirement_set;
#[path = "../run_config_integration.rs"]
mod run_config_integration;
#[path = "../runtime_capability_api.rs"]
mod runtime_capability_api;
#[path = "../runtime_capability_guard.rs"]
mod runtime_capability_guard;
#[path = "../stage_order.rs"]
mod stage_order;
#[path = "../std_io_capabilities.rs"]
mod std_io_capabilities;
#[path = "../std_math_exports.rs"]
mod std_math_exports;
#[path = "../std_parse_run_with_cst_abi_repro.rs"]
mod std_parse_run_with_cst_abi_repro;
#[path = "../std_time_capability.rs"]
mod std_time_capability;
#[path = "../task_scope_bridge.rs"]
mod task_scope_bridge;
#[path = "../../src/test_threads.rs"]
mod test_threads;
#[path = "../text_stream.rs"]
mod text_stream;
#[path = "../time_diagnostics.rs"]
mod time_diagnostics;
#[path = "../time_props.rs"]
mod time_props;
#[path = "../time_run_config_precedence.rs"]
mod time_run_config_precedence;
#[path = "../unicode_case_width.rs"]
mod unicode_case_width;
#[path = "../unicode_exports.rs"]
mod unicode_exports;
#[path = "../unicode_width_mapping.rs"]
mod unicode_width_mapping;
#[path = "../verify_capability.rs"]
mod verify_capability;
#[path = "../watcher.rs"]
mod watcher;
