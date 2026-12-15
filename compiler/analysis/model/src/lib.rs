//! MIR と意味解析が共有する型・効果・問い合わせのデータと検証。
//! 実行制御や字句解析を必要としない。

pub mod canonical_json;
pub mod effect_contract;
pub mod effect_outcome;
pub mod effect_row;
pub mod fixed_integer_semantics;
pub mod handler_completeness;
pub mod handler_residual;
pub mod semantic_query;

pub const TRAIT_WITNESS_SCHEMA: &str = "reml.trait-witness/1";
