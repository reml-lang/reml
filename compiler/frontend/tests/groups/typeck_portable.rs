//! 移植可能な標準 API の型検査。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../typeck_p50_collections_function_gap_001.rs"]
mod typeck_p50_collections_function_gap_001;
#[path = "../typeck_p50_collections_function_gap_002.rs"]
mod typeck_p50_collections_function_gap_002;
#[path = "../typeck_p50_collections_function_gap_003.rs"]
mod typeck_p50_collections_function_gap_003;
#[path = "../typeck_p50_collections_test_only_001.rs"]
mod typeck_p50_collections_test_only_001;
#[path = "../typeck_p50_collections_test_only_002.rs"]
mod typeck_p50_collections_test_only_002;
#[path = "../typeck_p50_collections_test_only_003.rs"]
mod typeck_p50_collections_test_only_003;
#[path = "../typeck_p50_collections_test_only_004.rs"]
mod typeck_p50_collections_test_only_004;
#[path = "../typeck_p50_collections_test_only_005.rs"]
mod typeck_p50_collections_test_only_005;
#[path = "../typeck_p50_collections_test_only_006.rs"]
mod typeck_p50_collections_test_only_006;
#[path = "../typeck_p50_collections_test_only_007.rs"]
mod typeck_p50_collections_test_only_007;
#[path = "../typeck_p50_collections_test_only_008.rs"]
mod typeck_p50_collections_test_only_008;
#[path = "../typeck_p50_encoding_portable_boundaries.rs"]
mod typeck_p50_encoding_portable_boundaries;
#[path = "../typeck_p50_encoding_portable_second_boundaries.rs"]
mod typeck_p50_encoding_portable_second_boundaries;
#[path = "../typeck_p50_errors_first_boundaries.rs"]
mod typeck_p50_errors_first_boundaries;
#[path = "../typeck_p50_errors_second_boundaries.rs"]
mod typeck_p50_errors_second_boundaries;
#[path = "../typeck_p50_errors_test_only_second_boundaries.rs"]
mod typeck_p50_errors_test_only_second_boundaries;
#[path = "../typeck_p50_errors_third_boundaries.rs"]
mod typeck_p50_errors_third_boundaries;
#[path = "../typeck_p50_json_stream_boundaries.rs"]
mod typeck_p50_json_stream_boundaries;
#[path = "../typeck_p50_json_stringify_boundaries.rs"]
mod typeck_p50_json_stringify_boundaries;
#[path = "../typeck_p50_official_encoding_boundaries.rs"]
mod typeck_p50_official_encoding_boundaries;
#[path = "../typeck_p50_official_locale_boundaries.rs"]
mod typeck_p50_official_locale_boundaries;
#[path = "../typeck_p50_official_math_boundaries.rs"]
mod typeck_p50_official_math_boundaries;
#[path = "../typeck_p50_official_net_first_boundaries.rs"]
mod typeck_p50_official_net_first_boundaries;
#[path = "../typeck_p50_official_net_second_boundaries.rs"]
mod typeck_p50_official_net_second_boundaries;
#[path = "../typeck_p50_official_net_third_boundaries.rs"]
mod typeck_p50_official_net_third_boundaries;
#[path = "../typeck_p50_official_observe_boundaries.rs"]
mod typeck_p50_official_observe_boundaries;
#[path = "../typeck_p50_official_parse_boundaries.rs"]
mod typeck_p50_official_parse_boundaries;
#[path = "../typeck_p50_official_testing_boundaries.rs"]
mod typeck_p50_official_testing_boundaries;
#[path = "../typeck_p50_official_text_boundaries.rs"]
mod typeck_p50_official_text_boundaries;
#[path = "../typeck_p50_official_time_boundaries.rs"]
mod typeck_p50_official_time_boundaries;
#[path = "../typeck_p50_official_toml_boundaries.rs"]
mod typeck_p50_official_toml_boundaries;
#[path = "../typeck_p50_parse_portable_boundaries.rs"]
mod typeck_p50_parse_portable_boundaries;
#[path = "../typeck_p50_platform_portable_test_only_002.rs"]
mod typeck_p50_platform_portable_test_only_002;
#[path = "../typeck_p50_portable_math.rs"]
mod typeck_p50_portable_math;
#[path = "../typeck_p50_portable_net.rs"]
mod typeck_p50_portable_net;
#[path = "../typeck_p50_portable_net_second.rs"]
mod typeck_p50_portable_net_second;
#[path = "../typeck_p50_portable_net_url.rs"]
mod typeck_p50_portable_net_url;
#[path = "../typeck_p50_portable_observability.rs"]
mod typeck_p50_portable_observability;
#[path = "../typeck_p50_profile_gpu_gui_boundaries.rs"]
mod typeck_p50_profile_gpu_gui_boundaries;
#[path = "../typeck_p50_profile_host_boundaries.rs"]
mod typeck_p50_profile_host_boundaries;
#[path = "../typeck_p50_profile_net_boundaries.rs"]
mod typeck_p50_profile_net_boundaries;
#[path = "../typeck_p50_profile_package_boundaries.rs"]
mod typeck_p50_profile_package_boundaries;
#[path = "../typeck_p50_profile_platform_boundaries.rs"]
mod typeck_p50_profile_platform_boundaries;
#[path = "../typeck_p50_profile_service_boundaries.rs"]
mod typeck_p50_profile_service_boundaries;
#[path = "../typeck_p50_profile_system_signal_boundaries.rs"]
mod typeck_p50_profile_system_signal_boundaries;
#[path = "../typeck_p50_profile_web_boundaries.rs"]
mod typeck_p50_profile_web_boundaries;
#[path = "../typeck_p50_random_crypto_identity_first.rs"]
mod typeck_p50_random_crypto_identity_first;
#[path = "../typeck_p50_random_crypto_identity_second.rs"]
mod typeck_p50_random_crypto_identity_second;
#[path = "../typeck_p50_random_crypto_identity_third.rs"]
mod typeck_p50_random_crypto_identity_third;
#[path = "../typeck_p50_system_cli_first.rs"]
mod typeck_p50_system_cli_first;
#[path = "../typeck_p50_system_env_process_second.rs"]
mod typeck_p50_system_env_process_second;
#[path = "../typeck_p50_system_portable_test_only_001.rs"]
mod typeck_p50_system_portable_test_only_001;
#[path = "../typeck_p50_system_process_fourth.rs"]
mod typeck_p50_system_process_fourth;
#[path = "../typeck_p50_system_process_third.rs"]
mod typeck_p50_system_process_third;
#[path = "../typeck_p50_testing_portable_boundaries.rs"]
mod typeck_p50_testing_portable_boundaries;
#[path = "../typeck_p50_text_portable_boundaries.rs"]
mod typeck_p50_text_portable_boundaries;
#[path = "../typeck_p50_text_portable_second_boundaries.rs"]
mod typeck_p50_text_portable_second_boundaries;
#[path = "../typeck_p50_text_portable_test_only_eighth_boundaries.rs"]
mod typeck_p50_text_portable_test_only_eighth_boundaries;
#[path = "../typeck_p50_text_portable_test_only_fifth_boundaries.rs"]
mod typeck_p50_text_portable_test_only_fifth_boundaries;
#[path = "../typeck_p50_text_portable_test_only_first_boundaries.rs"]
mod typeck_p50_text_portable_test_only_first_boundaries;
#[path = "../typeck_p50_text_portable_test_only_fourth_boundaries.rs"]
mod typeck_p50_text_portable_test_only_fourth_boundaries;
#[path = "../typeck_p50_text_portable_test_only_second_boundaries.rs"]
mod typeck_p50_text_portable_test_only_second_boundaries;
#[path = "../typeck_p50_text_portable_test_only_seventh_boundaries.rs"]
mod typeck_p50_text_portable_test_only_seventh_boundaries;
#[path = "../typeck_p50_text_portable_test_only_sixth_boundaries.rs"]
mod typeck_p50_text_portable_test_only_sixth_boundaries;
#[path = "../typeck_p50_text_portable_test_only_third_boundaries.rs"]
mod typeck_p50_text_portable_test_only_third_boundaries;
#[path = "../typeck_p50_text_portable_third_boundaries.rs"]
mod typeck_p50_text_portable_third_boundaries;
