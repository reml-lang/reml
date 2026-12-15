//! 名前解決、型・効果・所有権の検査と、型付き構文木からの MIR 構築。
pub use reml_syntax;
use reml_syntax::*;

pub mod dsl_exports;
pub mod effect_contract;
pub mod effects;
pub mod project_architecture;
pub mod project_sources;
pub mod resolver;
pub mod semantic_query;
pub mod semantics;
pub mod testing;
pub mod typeck;
