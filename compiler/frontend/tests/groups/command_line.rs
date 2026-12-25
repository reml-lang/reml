//! コマンドラインと公開される出力。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../attribute_registry_cli.rs"]
mod attribute_registry_cli;
#[path = "../formatter_cli_contract.rs"]
mod formatter_cli_contract;
#[path = "../frontend_artifact_output_cli.rs"]
mod frontend_artifact_output_cli;
#[path = "../frontend_cli_bootstrap_cli.rs"]
mod frontend_cli_bootstrap_cli;
#[path = "../frontend_diagnostic_pipeline_cli.rs"]
mod frontend_diagnostic_pipeline_cli;
#[path = "../frontend_entry_parser_cli.rs"]
mod frontend_entry_parser_cli;
#[path = "../frontend_manifest_exports_cli.rs"]
mod frontend_manifest_exports_cli;
#[path = "../frontend_mir_metadata_cli.rs"]
mod frontend_mir_metadata_cli;
#[path = "../frontend_package_inference_cli.rs"]
mod frontend_package_inference_cli;
#[path = "../frontend_parse_driver_arguments.rs"]
mod frontend_parse_driver_arguments;
#[path = "../frontend_parse_driver_mode_cli.rs"]
mod frontend_parse_driver_mode_cli;
#[path = "../frontend_parser_output_cli.rs"]
mod frontend_parser_output_cli;
#[path = "../frontend_semantic_query_arguments.rs"]
mod frontend_semantic_query_arguments;
#[path = "../frontend_source_modules_cli.rs"]
mod frontend_source_modules_cli;
#[path = "../frontend_telemetry_output_cli.rs"]
mod frontend_telemetry_output_cli;
#[path = "../frontend_test_harness_cli.rs"]
mod frontend_test_harness_cli;
#[path = "../frontend_trait_linking_cli.rs"]
mod frontend_trait_linking_cli;
#[path = "../frontend_trait_publication_cli.rs"]
mod frontend_trait_publication_cli;
#[path = "../frontend_typeck_observation_cli.rs"]
mod frontend_typeck_observation_cli;
#[path = "../plugin_cli_contract.rs"]
mod plugin_cli_contract;
#[path = "../semantic_query_cli.rs"]
mod semantic_query_cli;
