//! Implementation-independent contracts shared across the Reml compiler.
//!
//! Each contract version is maintained independently of the crate version.

pub mod build;
pub mod canonical_language_profile;
pub mod channel_metrics;
pub mod cli;
pub mod cli_decoder;
pub mod cli_surface;
pub mod concurrency_model;
pub mod concurrency_progress;
pub mod concurrency_trace;
pub mod dsl_export;
pub mod embedding_map;
pub mod execution;
pub mod execution_graph;
pub mod execution_graph_abi;
pub mod float_math;
pub mod measurement;
pub mod native_embedding;
pub mod native_plugin;
pub mod net_http_audit;
pub mod promotion;
pub mod realtime_plugin;
pub mod resource_cost;
pub mod resource_limits;
pub mod resource_plugin;
pub mod runtime_link_contract;
pub mod std_parse_availability;
pub mod std_parse_evidence;
pub mod stdlib;
pub mod stdlib_api;
pub mod stdlib_consolidation_control;
pub mod stdlib_implementation_inventory;
pub mod stdlib_route_coverage;
pub mod stdlib_symbol_inventory;
pub mod stdlib_typed_contract;
pub mod target_layout;
pub mod target_profile;
pub mod testing;
pub mod trait_environment;
pub mod value_reads;
pub mod wasi_async;
pub mod wasi_capability;
pub mod wasm_artifact;
pub mod wasm_component;
pub mod worker_stack;
