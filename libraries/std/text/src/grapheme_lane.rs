//! Re-exports grapheme segmentation for the `std.text` facade.
//!
//! The internal grapheme module implements segmentation.
//! This module supplies the import path for the APIs and statistics types.

pub use super::grapheme::{
    clear_grapheme_cache_for_tests, grapheme_stats, log_grapheme_stats, segment_graphemes,
    segment_sentences, segment_words, DirectionStats, Grapheme, GraphemeIter, GraphemeSeq,
    GraphemeStats, GraphemeStatsRecord, ScriptCategory, ScriptStats, TextDirection,
};
