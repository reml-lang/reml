//! 構文、意味解析、診断。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../asm_parser.rs"]
mod asm_parser;
#[path = "../asm_typeck.rs"]
mod asm_typeck;
#[path = "../attribute_registry.rs"]
mod attribute_registry;
#[path = "../canonical_call_identity.rs"]
mod canonical_call_identity;
#[path = "../canonical_compatibility_syntax.rs"]
mod canonical_compatibility_syntax;
#[path = "../canonical_effect_identity.rs"]
mod canonical_effect_identity;
#[path = "../canonical_module_resolver.rs"]
mod canonical_module_resolver;
#[path = "../canonical_numeric_identity.rs"]
mod canonical_numeric_identity;
#[path = "../canonical_path_syntax.rs"]
mod canonical_path_syntax;
#[path = "../canonical_semantic_identity.rs"]
mod canonical_semantic_identity;
#[path = "../capability_attribute_contract.rs"]
mod capability_attribute_contract;
#[path = "../cfg_pruning.rs"]
mod cfg_pruning;
#[path = "../comptime.rs"]
mod comptime;
#[path = "../constraint_solver.rs"]
mod constraint_solver;
#[path = "../diagnostic_builder.rs"]
mod diagnostic_builder;
#[path = "../diagnostic_filtering.rs"]
mod diagnostic_filtering;
#[path = "../effects_capability_model.rs"]
mod effects_capability_model;
#[path = "../embedded_dsl_practical_samples.rs"]
mod embedded_dsl_practical_samples;
#[path = "../ffi_attribute_metadata.rs"]
mod ffi_attribute_metadata;
#[path = "../first_class_test_syntax.rs"]
mod first_class_test_syntax;
#[path = "../interpolation_in_literals.rs"]
mod interpolation_in_literals;
#[path = "../intrinsic_attr.rs"]
mod intrinsic_attr;
#[path = "../json_roundtrip.rs"]
mod json_roundtrip;
#[path = "../lexer_identifier.rs"]
mod lexer_identifier;
#[path = "../lexer_token_coverage.rs"]
mod lexer_token_coverage;
#[path = "../lexer_unicode_identifier.rs"]
mod lexer_unicode_identifier;
#[path = "../list_items.rs"]
mod list_items;
#[path = "../manifest_dump.rs"]
mod manifest_dump;
#[path = "../manifest_integration.rs"]
mod manifest_integration;
#[path = "../native_embedding_mir.rs"]
mod native_embedding_mir;
#[path = "../nominal_declaration_metadata.rs"]
mod nominal_declaration_metadata;
#[path = "../output_catalog_model.rs"]
mod output_catalog_model;
#[path = "../panic_forbidden.rs"]
mod panic_forbidden;
#[path = "../parser.rs"]
mod parser;
#[path = "../path_member_ergonomics.rs"]
mod path_member_ergonomics;
#[path = "../pipeline_audit.rs"]
mod pipeline_audit;
#[path = "../prelude_option_result.rs"]
mod prelude_option_result;
#[path = "../propagation_scope.rs"]
mod propagation_scope;
#[path = "../publish_gate.rs"]
mod publish_gate;
#[path = "../semantic_attributes.rs"]
mod semantic_attributes;
#[path = "../spec_core_attr.rs"]
mod spec_core_attr;
#[path = "../streaming_metrics.rs"]
mod streaming_metrics;
#[path = "../streaming_runner.rs"]
mod streaming_runner;
#[path = "../test_groups.rs"]
mod test_groups;
#[path = "../type_declaration_metadata.rs"]
mod type_declaration_metadata;
#[path = "../value_declaration_metadata.rs"]
mod value_declaration_metadata;
