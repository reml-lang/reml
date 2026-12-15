//! Support modules for the frontend language server.
//!
//! Provides the framing, protocol, and session support for the standard I/O JSON-RPC loop.

pub mod frame;
pub(crate) mod incremental_probe;
pub mod protocol;
pub mod server;
pub mod session;

use crate::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};

/// The versioned canonical profile used by LSP completion, hover, and code actions.
pub fn canonical_profile() -> CanonicalProfileAdapter {
    CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Lsp)
}

use crate as lsp;
use reml_analysis::{
    dsl_exports, project_architecture, project_sources, semantics, testing, typeck,
};
use reml_fmt as source_format;
use reml_syntax::{
    analysis, attribute_registry, attribute_syntax, canonical_profile, diagnostic, error, lexer,
    parser, span::Span, token,
};

mod localization;
pub use localization::LocalizationKey;
#[cfg(test)]
mod input_tests;
pub mod publish;
#[cfg(test)]
extern crate self as reml_lsp;
#[cfg(test)]
#[path = "../tests/lsp_hover/suite.rs"]
mod lsp_regression_tests;
