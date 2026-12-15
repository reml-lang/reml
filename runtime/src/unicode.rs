//! Public Unicode compatibility and low-level APIs.
//!
//! The `text` module implements these operations. This module exposes low-level
//! APIs under `reml_runtime::unicode`, including compatibility for the
//! historical `std.text.unicode` path.

pub use crate::text::{
    eq_bytes, eq_canonical, eq_codepoint, find, find_grapheme, grapheme_stats,
    grapheme_stats_metadata, insert_grapheme_stats_metadata, insert_utf8_range_metadata,
    is_normalized, log_grapheme_stats, normalize, prepare_identifier,
    prepare_identifier_with_locale, replace, segment_graphemes, segment_sentences, segment_words,
    to_casefold, to_lower, to_upper, unicode_error_to_diagnostic, unicode_error_to_parse_error,
    unicode_result_to_diagnostic, width_map, width_map_with_stats, ByteIndex, DirectionStats,
    Grapheme, GraphemeIndex, GraphemeIter, GraphemeSeq, GraphemeStats, GraphemeStatsRecord,
    LocaleId, NormalizationForm, Scalar, ScriptCategory, ScriptStats, Str, String, TextDirection,
    TextPattern, UnicodeError, UnicodeErrorKind, UnicodeResult, WidthMapStats, WidthMode,
};
