//! フロントエンドのパイプラインと表示、既存の呼び出し側への公開入口。
//! 構文と意味解析はそれぞれのクレートで実装する。

pub use reml_syntax::analysis;
pub mod diagnostic;
pub mod ffi_executor;
pub mod output;
pub mod pipeline;

pub use reml_syntax::{
    attribute_registry, attribute_syntax, canonical_profile, cfg, error, lexer, parser,
    primitive_names, span, streaming, token, unicode, FrontendConfig, FrontendError,
    FrontendErrorKind, IntBase, LiteralMetadata, Recoverability, SourceId, Span, SpanTagged,
    StringKind, Token, TokenKind,
};

pub use reml_analysis::{
    dsl_exports, effect_contract, effects, project_architecture, project_sources, resolver,
    semantic_query, semantics, testing, typeck,
};
