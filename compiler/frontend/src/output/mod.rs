//! CLI and LSP output utilities and localization metadata.
//!
//! Use [`cli`] to build run envelopes and convert them to JSON or LSP output.
//! Use [`LocalizationKey`] to extract and format localization metadata.

/// Formats CLI and LSP output and builds envelopes.
pub mod cli;

pub use reml_lsp::LocalizationKey;
