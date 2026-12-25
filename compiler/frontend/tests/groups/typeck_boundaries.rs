//! 標準 API の境界の型検査。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../typeck_p13_collections_types.rs"]
mod typeck_p13_collections_types;
#[path = "../typeck_p13_concurrency_plan_resource_types.rs"]
mod typeck_p13_concurrency_plan_resource_types;
#[path = "../typeck_p13_concurrency_task_scope_types.rs"]
mod typeck_p13_concurrency_task_scope_types;
#[path = "../typeck_p13_concurrency_types.rs"]
mod typeck_p13_concurrency_types;
#[path = "../typeck_p13_db_types.rs"]
mod typeck_p13_db_types;
#[path = "../typeck_p13_encode_first_types.rs"]
mod typeck_p13_encode_first_types;
#[path = "../typeck_p13_encode_second_types.rs"]
mod typeck_p13_encode_second_types;
#[path = "../typeck_p13_encode_third_types.rs"]
mod typeck_p13_encode_third_types;
#[path = "../typeck_p13_errors_types.rs"]
mod typeck_p13_errors_types;
#[path = "../typeck_p13_interop_first_types.rs"]
mod typeck_p13_interop_first_types;
#[path = "../typeck_p13_interop_ptr_type.rs"]
mod typeck_p13_interop_ptr_type;
#[path = "../typeck_p13_interop_second_types.rs"]
mod typeck_p13_interop_second_types;
#[path = "../typeck_p13_io_types.rs"]
mod typeck_p13_io_types;
#[path = "../typeck_p13_net_types.rs"]
mod typeck_p13_net_types;
#[path = "../typeck_p13_parse_first_types.rs"]
mod typeck_p13_parse_first_types;
#[path = "../typeck_p13_parse_fourth_types.rs"]
mod typeck_p13_parse_fourth_types;
#[path = "../typeck_p13_parse_second_types.rs"]
mod typeck_p13_parse_second_types;
#[path = "../typeck_p13_parse_third_types.rs"]
mod typeck_p13_parse_third_types;
#[path = "../typeck_p13_path_types.rs"]
mod typeck_p13_path_types;
#[path = "../typeck_p13_platform_signal_types.rs"]
mod typeck_p13_platform_signal_types;
#[path = "../typeck_p13_prelude_types.rs"]
mod typeck_p13_prelude_types;
#[path = "../typeck_p13_system_fifth_types.rs"]
mod typeck_p13_system_fifth_types;
#[path = "../typeck_p13_system_first_types.rs"]
mod typeck_p13_system_first_types;
#[path = "../typeck_p13_system_fourth_types.rs"]
mod typeck_p13_system_fourth_types;
#[path = "../typeck_p13_system_second_types.rs"]
mod typeck_p13_system_second_types;
#[path = "../typeck_p13_system_sixth_types.rs"]
mod typeck_p13_system_sixth_types;
#[path = "../typeck_p13_system_third_types.rs"]
mod typeck_p13_system_third_types;
#[path = "../typeck_p13_tools_types.rs"]
mod typeck_p13_tools_types;
#[path = "../typeck_p30_advanced_collections_boundaries.rs"]
mod typeck_p30_advanced_collections_boundaries;
#[path = "../typeck_p30_advanced_concurrency_boundaries.rs"]
mod typeck_p30_advanced_concurrency_boundaries;
#[path = "../typeck_p30_advanced_errors_boundaries.rs"]
mod typeck_p30_advanced_errors_boundaries;
#[path = "../typeck_p30_advanced_system_boundaries.rs"]
mod typeck_p30_advanced_system_boundaries;
#[path = "../typeck_p30_advanced_text_boundaries.rs"]
mod typeck_p30_advanced_text_boundaries;
#[path = "../typeck_p30_advanced_tools_boundaries.rs"]
mod typeck_p30_advanced_tools_boundaries;
#[path = "../typeck_p30_internal_system_boundaries.rs"]
mod typeck_p30_internal_system_boundaries;
#[path = "../typeck_p30_official_db_boundaries.rs"]
mod typeck_p30_official_db_boundaries;
#[path = "../typeck_p30_official_math_boundaries.rs"]
mod typeck_p30_official_math_boundaries;
#[path = "../typeck_p30_official_net_boundaries.rs"]
mod typeck_p30_official_net_boundaries;
#[path = "../typeck_p30_official_text_boundaries.rs"]
mod typeck_p30_official_text_boundaries;
#[path = "../typeck_p30_official_tools_boundaries.rs"]
mod typeck_p30_official_tools_boundaries;
#[path = "../typeck_p30_ordinary_collections_empty_forwarders.rs"]
mod typeck_p30_ordinary_collections_empty_forwarders;
#[path = "../typeck_p30_ordinary_collections_forwarders.rs"]
mod typeck_p30_ordinary_collections_forwarders;
#[path = "../typeck_p30_ordinary_concurrency_canonical_names.rs"]
mod typeck_p30_ordinary_concurrency_canonical_names;
#[path = "../typeck_p30_ordinary_encode_json_string.rs"]
mod typeck_p30_ordinary_encode_json_string;
#[path = "../typeck_p30_ordinary_errors_from_error.rs"]
mod typeck_p30_ordinary_errors_from_error;
#[path = "../typeck_p30_ordinary_io_forwarders.rs"]
mod typeck_p30_ordinary_io_forwarders;
#[path = "../typeck_p30_ordinary_path_forwarders.rs"]
mod typeck_p30_ordinary_path_forwarders;
#[path = "../typeck_p30_ordinary_system_forwarders.rs"]
mod typeck_p30_ordinary_system_forwarders;
#[path = "../typeck_p30_ordinary_text_boundaries.rs"]
mod typeck_p30_ordinary_text_boundaries;
#[path = "../typeck_p30_ordinary_time_boundary.rs"]
mod typeck_p30_ordinary_time_boundary;
#[path = "../typeck_p30_ordinary_tools_assert_eq.rs"]
mod typeck_p30_ordinary_tools_assert_eq;
#[path = "../typeck_p30_profile_net_tcp_boundaries.rs"]
mod typeck_p30_profile_net_tcp_boundaries;
#[path = "../typeck_p30_profile_net_udp_boundaries.rs"]
mod typeck_p30_profile_net_udp_boundaries;
#[path = "../typeck_p30_profile_platform_boundaries.rs"]
mod typeck_p30_profile_platform_boundaries;
#[path = "../typeck_p31_raw_guards.rs"]
mod typeck_p31_raw_guards;
#[path = "../typeck_p31_raw_memory.rs"]
mod typeck_p31_raw_memory;
#[path = "../typeck_p31_safe_core.rs"]
mod typeck_p31_safe_core;
#[path = "../typeck_p31_safe_dsl.rs"]
mod typeck_p31_safe_dsl;
