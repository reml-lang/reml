//! 言語機能の型検査。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../typeck_array_literal.rs"]
mod typeck_array_literal;
#[path = "../typeck_authoring_parse_bindings.rs"]
mod typeck_authoring_parse_bindings;
#[path = "../typeck_block_stages.rs"]
mod typeck_block_stages;
#[path = "../typeck_c_struct.rs"]
mod typeck_c_struct;
#[path = "../typeck_call_stages.rs"]
mod typeck_call_stages;
#[path = "../typeck_capture_stages.rs"]
mod typeck_capture_stages;
#[path = "../typeck_concurrent_expressions.rs"]
mod typeck_concurrent_expressions;
#[path = "../typeck_effect_limit.rs"]
mod typeck_effect_limit;
#[path = "../typeck_error.rs"]
mod typeck_error;
#[path = "../typeck_exhaustiveness.rs"]
mod typeck_exhaustiveness;
#[path = "../typeck_expression_boundaries.rs"]
mod typeck_expression_boundaries;
#[path = "../typeck_expression_fallback.rs"]
mod typeck_expression_fallback;
#[path = "../typeck_future_effects.rs"]
mod typeck_future_effects;
#[path = "../typeck_hindley_milner.rs"]
mod typeck_hindley_milner;
#[path = "../typeck_inference_report.rs"]
mod typeck_inference_report;
#[path = "../typeck_legacy_api_negative.rs"]
mod typeck_legacy_api_negative;
#[path = "../typeck_let_else.rs"]
mod typeck_let_else;
#[path = "../typeck_parallel_callbacks.rs"]
mod typeck_parallel_callbacks;
#[path = "../typeck_prop.rs"]
mod typeck_prop;
#[path = "../typeck_source_linking.rs"]
mod typeck_source_linking;
#[path = "../typeck_trait_artifact.rs"]
mod typeck_trait_artifact;
#[path = "../typeck_trait_defaults.rs"]
mod typeck_trait_defaults;
#[path = "../typeck_trait_dispatch.rs"]
mod typeck_trait_dispatch;
#[path = "../typeck_unknown_member.rs"]
mod typeck_unknown_member;
#[path = "../typeck_unsafe.rs"]
mod typeck_unsafe;
#[path = "../typeck_witness_sealing.rs"]
mod typeck_witness_sealing;
