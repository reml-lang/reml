//! Re-exports the diagnostic bridge for the `std.text` facade.
//!
//! The internal diagnostics module implements the helpers.
//! This module supplies the public facade's import path.

pub use super::diagnostics::{
    grapheme_stats_metadata, insert_grapheme_stats_metadata, insert_utf8_range_metadata,
    unicode_error_to_diagnostic, unicode_error_to_parse_error, unicode_result_to_diagnostic,
};
