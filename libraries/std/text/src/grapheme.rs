//! Unicode grapheme cluster segmentation and statistics.
//!
//! Uses `unicode-segmentation` and `unicode-width` to segment a [`Str`](crate::text::Str)
//! into clusters and return a [`GraphemeSeq`](crate::text::GraphemeSeq).
//! Also computes display width, emoji ratio, and script composition.
//!
//! Caches byte offsets for repeated input strings to avoid
//! segmenting the same text again.
//!
//! See also: [`segment_graphemes`], [`GraphemeSeq`], [`GraphemeStats`].

use crate::prelude::iter::Iter;
use unicode_segmentation::UnicodeSegmentation;
pub use reml_text_core::grapheme::*;
use super::{effects, Str, UnicodeResult};

/// Uses `unicode-segmentation` and `unicode-width`.
///
/// Segments a `Str` into Unicode grapheme clusters and records width and classification.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{segment_graphemes, Str};
///
/// let input = Str::from("A🙂");
/// let seq = segment_graphemes(&input).unwrap();
/// assert_eq!(seq.len(), 2);
/// ```
///
/// # Errors
///
/// The current implementation always succeeds. Future input validation may return errors.
///
/// # Notes
///
/// - The caller owns the returned [`GraphemeSeq`].
/// - The input is borrowed only for the duration of the call.
/// - Repeated inputs reuse cached byte offsets.
pub fn segment_graphemes(str_ref: &Str<'_>) -> UnicodeResult<GraphemeSeq> {
    Ok(clusters_for(str_ref.as_str()))
}

/// Splits the string at Unicode word boundaries.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{segment_words, Str};
///
/// let input = Str::from("hello world");
/// let words = segment_words(&input).collect_vec().unwrap();
/// assert_eq!(words.value().len(), 2);
/// ```
pub fn segment_words<'a>(str_ref: &'a Str<'a>) -> Iter<Str<'a>> {
    str_ref
        .as_str()
        .unicode_words()
        .map(Str::from)
        .collect::<Iter<Str<'a>>>()
}

/// Splits the string at Unicode sentence boundaries.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{segment_sentences, Str};
///
/// let input = Str::from("A. B.");
/// let sentences = segment_sentences(&input).collect_vec().unwrap();
/// assert_eq!(sentences.value().len(), 2);
/// ```
pub fn segment_sentences<'a>(str_ref: &'a Str<'a>) -> Iter<Str<'a>> {
    str_ref
        .as_str()
        .unicode_sentences()
        .map(Str::from)
        .collect::<Iter<Str<'a>>>()
}

/// Builds a `GraphemeSeq` from a `Str` and computes its statistics.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{grapheme_stats, Str};
///
/// let stats = grapheme_stats(&Str::from("A🙂")).unwrap();
/// assert_eq!(stats.grapheme_count, 2);
/// ```
///
/// # Errors
///
/// The current implementation always succeeds. Future input validation may return errors.
///
/// # Notes
///
/// - The caller owns the returned [`GraphemeStats`].
pub fn grapheme_stats(str_ref: &Str<'_>) -> UnicodeResult<GraphemeStats> {
    segment_graphemes(str_ref).map(|seq| seq.stats())
}

/// Computes grapheme statistics and records them as audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{log_grapheme_stats, Str};
///
/// let stats = log_grapheme_stats(&Str::from("Audit")).unwrap();
/// assert!(stats.grapheme_count > 0);
/// ```
///
/// # Errors
///
/// The current implementation always succeeds. Future input validation may return errors.
///
/// # Notes
///
/// - Recording audit metadata affects the current audit state.
pub fn log_grapheme_stats(str_ref: &Str<'_>) -> UnicodeResult<GraphemeStats> {
    let stats = grapheme_stats(str_ref)?;
    effects::record_audit_event_with_metadata(&stats);
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{effects, Str};
    use serde_json::json;

    #[test]
    fn reports_script_mix_and_direction() {
        clear_grapheme_cache_for_tests();
        let text = Str::from("かなA🙂ا");
        let seq = segment_graphemes(&text).expect("segment");
        let stats = seq.stats();
        // The input has five clusters: two hiragana characters, A, an emoji, and an Arabic letter.
        assert_eq!(stats.grapheme_count, 5);
        assert_eq!(stats.scripts.primary, ScriptCategory::Kana);
        assert!(stats.scripts.mix_ratio > 0.0);
        assert!(stats.direction.rtl_ratio > 0.0);
    }

    #[test]
    fn iterators_support_double_ended_iteration() {
        let text = Str::from("ab");
        let seq = segment_graphemes(&text).expect("segment");
        let mut iter = seq.iter();
        assert_eq!(iter.next().map(|g| g.as_str()), Some("a"));
        assert_eq!(iter.next_back().map(|g| g.as_str()), Some("b"));
    }

    #[test]
    fn log_grapheme_stats_marks_audit_effect() {
        effects::take_recorded_effects();
        let text = Str::from("Audit");
        let _ = log_grapheme_stats(&text).expect("stats ok");
        let labels = effects::take_recorded_effects();
        assert!(
            labels.contains_audit(),
            "log_grapheme_stats should mark audit effect"
        );
        let metadata = effects::take_audit_metadata_payload()
            .expect("metadata should exist after log_grapheme_stats");
        assert!(
            metadata.contains_key("text.grapheme_stats"),
            "metadata should contain text.grapheme_stats"
        );
        let range = metadata
            .get("text.utf8.range")
            .and_then(|value| value.as_object())
            .expect("text.utf8.range metadata should exist");
        assert_eq!(range.get("start"), Some(&json!(0)));
        assert_eq!(range.get("end"), Some(&json!(5)));
        assert_eq!(range.get("length"), Some(&json!(5)));
    }

    #[test]
    fn grapheme_stats_public_record_preserves_flattened_fields() {
        let text = Str::from("A🙂");
        let stats = grapheme_stats(&text).expect("stats");
        let record = stats.to_public_record();
        assert_eq!(record.grapheme_count, 2);
        assert_eq!(record.total_bytes, stats.total_bytes as u64);
        assert_eq!(record.total_display_width, stats.total_display_width as u64);
        assert_eq!(record.avg_width, stats.avg_width);
        assert_eq!(record.emoji_ratio, stats.emoji_ratio);
        assert_eq!(record.primary_script, stats.scripts.primary.label());
        assert_eq!(record.primary_ratio, stats.scripts.primary_ratio);
        assert_eq!(record.script_mix_ratio, stats.scripts.mix_ratio);
        assert_eq!(record.rtl_ratio, stats.direction.rtl_ratio);
        assert_eq!(record.cache_hits, stats.cache_hits as u64);
        assert_eq!(record.cache_miss, stats.cache_miss as u64);
        assert_eq!(record.cache_generation, u64::from(stats.cache_generation));
        assert_eq!(record.cache_version, u64::from(stats.cache_version));
        assert_eq!(record.unicode_version, stats.unicode_version);
        assert_eq!(
            record.version_mismatch_evictions,
            stats.version_mismatch_evictions as u64
        );
    }

    #[test]
    fn grapheme_sequence_owns_clusters_after_input_is_dropped() {
        let sequence = {
            let source = String::from("A🙂");
            let borrowed = Str::from(source.as_str());
            segment_graphemes(&borrowed).expect("owned sequence")
        };
        assert_eq!(sequence.len(), 2);
        assert_eq!(sequence.get(0).map(Grapheme::as_str), Some("A"));
        assert_eq!(sequence.get(1).map(Grapheme::as_str), Some("🙂"));
    }

    #[test]
    fn segment_words_returns_unicode_word_boundaries() {
        let input = Str::from("Rust と Reml");
        let (words, _) = segment_words(&input)
            .collect_vec()
            .expect("segment words")
            .into_parts();
        let labels: Vec<std::string::String> = words
            .into_inner()
            .into_iter()
            .map(|word| word.as_str().to_string())
            .collect();
        assert_eq!(labels, vec!["Rust", "と", "Reml"]);
    }

    #[test]
    fn segment_sentences_returns_sentence_boundaries() {
        let input = Str::from("A. B! C?");
        let (sentences, _) = segment_sentences(&input)
            .collect_vec()
            .expect("segment sentences")
            .into_parts();
        let labels: Vec<std::string::String> = sentences
            .into_inner()
            .into_iter()
            .map(|sentence| sentence.as_str().trim().to_string())
            .collect();
        assert_eq!(labels, vec!["A.", "B!", "C?"]);
    }
}
