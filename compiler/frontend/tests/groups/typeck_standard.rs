//! 標準ライブラリの束縛の型検査。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../typeck_std_api_id.rs"]
mod typeck_std_api_id;
#[path = "../typeck_std_audit_bindings.rs"]
mod typeck_std_audit_bindings;
#[path = "../typeck_std_collections_bindings.rs"]
mod typeck_std_collections_bindings;
#[path = "../typeck_std_concurrency_actor_bindings.rs"]
mod typeck_std_concurrency_actor_bindings;
#[path = "../typeck_std_concurrency_p50_actor_resource.rs"]
mod typeck_std_concurrency_p50_actor_resource;
#[path = "../typeck_std_concurrency_p50_actor_signatures.rs"]
mod typeck_std_concurrency_p50_actor_signatures;
#[path = "../typeck_std_concurrency_p50_atomic_channel.rs"]
mod typeck_std_concurrency_p50_atomic_channel;
#[path = "../typeck_std_concurrency_p50_resource_stream.rs"]
mod typeck_std_concurrency_p50_resource_stream;
#[path = "../typeck_std_concurrency_p50_stream_sync.rs"]
mod typeck_std_concurrency_p50_stream_sync;
#[path = "../typeck_std_concurrency_p50_stream_task.rs"]
mod typeck_std_concurrency_p50_stream_task;
#[path = "../typeck_std_concurrency_p50_sync_task.rs"]
mod typeck_std_concurrency_p50_sync_task;
#[path = "../typeck_std_concurrency_p50_task_lifecycle.rs"]
mod typeck_std_concurrency_p50_task_lifecycle;
#[path = "../typeck_std_concurrency_p50_try_stream.rs"]
mod typeck_std_concurrency_p50_try_stream;
#[path = "../typeck_std_concurrency_p50_yield.rs"]
mod typeck_std_concurrency_p50_yield;
#[path = "../typeck_std_concurrency_stream_bindings.rs"]
mod typeck_std_concurrency_stream_bindings;
#[path = "../typeck_std_concurrency_task_bindings.rs"]
mod typeck_std_concurrency_task_bindings;
#[path = "../typeck_std_db_migration_bindings.rs"]
mod typeck_std_db_migration_bindings;
#[path = "../typeck_std_db_migration_samples.rs"]
mod typeck_std_db_migration_samples;
#[path = "../typeck_std_diagnostics_bindings.rs"]
mod typeck_std_diagnostics_bindings;
#[path = "../typeck_std_encode_bindings.rs"]
mod typeck_std_encode_bindings;
#[path = "../typeck_std_inspect_bindings.rs"]
mod typeck_std_inspect_bindings;
#[path = "../typeck_std_io_error_records.rs"]
mod typeck_std_io_error_records;
#[path = "../typeck_std_io_file_records.rs"]
mod typeck_std_io_file_records;
#[path = "../typeck_std_io_file_type.rs"]
mod typeck_std_io_file_type;
#[path = "../typeck_std_iter_bindings.rs"]
mod typeck_std_iter_bindings;
#[path = "../typeck_std_math_bindings.rs"]
mod typeck_std_math_bindings;
#[path = "../typeck_std_parse_bindings.rs"]
mod typeck_std_parse_bindings;
#[path = "../typeck_std_parse_streaming_bindings.rs"]
mod typeck_std_parse_streaming_bindings;
#[path = "../typeck_std_path_security_records.rs"]
mod typeck_std_path_security_records;
#[path = "../typeck_std_platform_daemon_env_types.rs"]
mod typeck_std_platform_daemon_env_types;
#[path = "../typeck_std_platform_os_direct_bindings.rs"]
mod typeck_std_platform_os_direct_bindings;
#[path = "../typeck_std_platform_process_types.rs"]
mod typeck_std_platform_process_types;
#[path = "../typeck_std_runtime_bindings.rs"]
mod typeck_std_runtime_bindings;
#[path = "../typeck_std_system_config_bindings.rs"]
mod typeck_std_system_config_bindings;
#[path = "../typeck_std_system_flags_bindings.rs"]
mod typeck_std_system_flags_bindings;
#[path = "../typeck_std_text_bindings.rs"]
mod typeck_std_text_bindings;
#[path = "../typeck_std_time_bindings.rs"]
mod typeck_std_time_bindings;
#[path = "../typeck_std_tools_lsp_bindings.rs"]
mod typeck_std_tools_lsp_bindings;
#[path = "../typeck_std_tools_syntax_bindings.rs"]
mod typeck_std_tools_syntax_bindings;
#[path = "../typeck_std_tools_test_bindings.rs"]
mod typeck_std_tools_test_bindings;
