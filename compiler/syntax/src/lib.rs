//! Reml の構文解析、診断データと IDE 用索引。実行環境や言語サーバーに依存しない。

pub mod analysis;
pub mod architecture;
pub mod attribute_registry;
pub mod attribute_syntax;
pub mod canonical_profile;
pub mod cfg;
pub mod diagnostic;
pub mod error;
pub mod index;
pub mod lexer;
pub mod parser;
pub mod primitive_names;
pub mod private_fields;
pub mod span;
pub mod streaming;
pub mod token;
pub mod unicode;

/// Re-exports the shared frontend error type.
pub use error::{FrontendError, FrontendErrorKind, Recoverability};
/// Re-exports utilities for representing source positions.
pub use span::{Span, SpanTagged};
/// Re-exports token definitions and literal metadata.
pub use token::{IntBase, LiteralMetadata, StringKind, Token, TokenKind};

/// Source file identifier shared across the frontend.
///
/// # Examples
///
/// ```
/// use reml_syntax::SourceId;
///
/// let id: SourceId = 1;
/// assert_eq!(id, 1);
/// ```
pub type SourceId = u32;

/// Initialization options for the frontend.
///
/// This currently stores the minimal configuration and can grow as AST and IR support is ported.
///
/// # Examples
///
/// ```
/// use reml_syntax::{FrontendConfig, SourceId};
///
/// let config = FrontendConfig {
///     enable_streaming_metrics: true,
///     source_id: Some(1 as SourceId),
/// };
/// assert!(config.enable_streaming_metrics);
/// ```
///
/// # Notes
///
/// - The caller owns `FrontendConfig`.
/// - It holds no references, so `Clone` can duplicate it safely.
/// - All its fields are `Send` and `Sync`.
#[derive(Debug, Default, Clone)]
pub struct FrontendConfig {
    /// Controls whether packrat caching or span tracing is enabled.
    pub enable_streaming_metrics: bool,
    /// Identifier of the source file to analyze.
    pub source_id: Option<SourceId>,
}
