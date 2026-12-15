//! Reml's `std.text` facade.
//!
//! Provides the implementation behind `std.text` and `std.text.unicode`, including
//! [`String`](crate::text::String), [`Str`](crate::text::Str), normalization, grapheme segmentation,
//! width calculation, and identifier formatting. The [`crate::doc`] module
//! provides the separate `std.tools.doc` API.

mod base_lane;
mod builder;
mod bytes;
mod case;
mod compare;
mod diagnostics;
mod diagnostics_lane;
mod effects;
mod effects_lane;
mod error;
mod extension_lane;
mod grapheme;
mod grapheme_lane;
mod identifier;
mod locale;
mod normalize;
mod pretty;
mod regex;
mod scalar;
mod search;
mod span_highlight;
mod str_ref;
mod template;
mod text_string;
mod unicode_bridge_lane;
mod width;

pub use base_lane::{
    builder, decode_stream, encode_stream, eq_bytes, eq_canonical, eq_codepoint, find,
    find_grapheme, is_normalized, normalize, prepare_identifier, prepare_identifier_with_locale,
    replace, to_casefold, to_lower, to_upper, width_map, width_map_with_stats, BomHandling,
    ByteIndex, Bytes, GraphemeIndex, InvalidSequenceStrategy, LocaleId, LocaleSupportStatus,
    NormalizationForm, Scalar, Str, String, TextBuilder, TextDecodeOptions, TextEncodeOptions,
    TextPattern, Utf8ValidationMode, WidthMapStats, WidthMode,
};
pub use diagnostics_lane::{
    grapheme_stats_metadata, insert_grapheme_stats_metadata, insert_utf8_range_metadata,
    unicode_error_to_diagnostic, unicode_error_to_parse_error, unicode_result_to_diagnostic,
};
pub use effects_lane::{
    collect_text_audit_metadata_for_tests, take_text_audit_metadata_for_tests,
    take_text_effects_snapshot,
};
pub use extension_lane::{
    compile, concat, cst_doc, cst_printer, group, is_match, line, nest, render, run, softline,
    template_compile, template_render_to_string, template_to_diagnostic, text, to_diagnostic,
    CstPrinter, Doc, RegexError, RegexErrorKind, RegexHandle, RegexMatch, RegexOptions,
    RegexRunMode, SpanBytes, TemplateError, TemplateFilterRegistry, TemplateProgram,
};
pub use grapheme_lane::{
    clear_grapheme_cache_for_tests, grapheme_stats, log_grapheme_stats, segment_graphemes,
    segment_sentences, segment_words, DirectionStats, Grapheme, GraphemeIter, GraphemeSeq,
    GraphemeStats, GraphemeStatsRecord, ScriptCategory, ScriptStats, TextDirection,
};
pub use span_highlight::{span_highlight, SpanHighlight};
pub use unicode_bridge_lane::{
    UnicodeEffectInfo, UnicodeError, UnicodeErrorKind, UnicodeErrorRecord, UnicodeResult,
};

/// Records a memory copy effect.
pub(crate) fn record_text_mem_copy(bytes: usize) {
    effects_lane::record_text_mem_copy(bytes);
}

/// Records a Unicode conversion effect.
pub(crate) fn record_text_unicode_event(bytes: usize) {
    effects_lane::record_text_unicode_event(bytes);
}

/// Merges externally collected effects into the recorded set.
pub(crate) fn merge_text_effects(effects: crate::prelude::iter::EffectSet) {
    effects_lane::merge_text_effects(effects);
}
