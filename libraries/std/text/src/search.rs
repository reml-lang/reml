//! Search operations for the `std.text` facade.
//!
//! - Step A: Search and replace using `Literal` patterns.
//! - Step B: Search and replace using `GraphemeSeq` patterns.

use super::{
    segment_graphemes, GraphemeSeq, Str, String as TextString, UnicodeError, UnicodeErrorKind,
    UnicodeResult,
};

/// Byte index type.
pub type ByteIndex = usize;
/// Grapheme index type.
pub type GraphemeIndex = usize;

/// Text search pattern.
#[derive(Clone, Debug)]
pub enum TextPattern {
    /// Matches a literal string.
    Literal(TextString),
    /// Matches an ordered sequence of graphemes.
    GraphemeSeq(GraphemeSeq),
}

/// Returns the byte offset of the first match.
pub fn find(str_ref: &Str<'_>, pattern: &TextPattern) -> Option<ByteIndex> {
    match pattern {
        TextPattern::Literal(lit) => {
            if lit.as_str().is_empty() {
                return Some(0);
            }
            str_ref.as_str().find(lit.as_str())
        }
        TextPattern::GraphemeSeq(seq) => {
            find_grapheme_sequence_start(str_ref, seq).and_then(|index| {
                segment_graphemes(str_ref)
                    .ok()
                    .and_then(|graphemes| graphemes.byte_offset_at(index))
            })
        }
    }
}

/// Returns the grapheme offset of the first match.
pub fn find_grapheme(str_ref: &Str<'_>, pattern: &TextPattern) -> Option<GraphemeIndex> {
    match pattern {
        TextPattern::Literal(_) => {
            let byte_index = find(str_ref, pattern)?;
            let graphemes = segment_graphemes(str_ref).ok()?;
            graphemes.grapheme_index_for_byte(byte_index)
        }
        TextPattern::GraphemeSeq(seq) => find_grapheme_sequence_start(str_ref, seq),
    }
}

/// Replaces every match with `replacement` and returns the result.
pub fn replace(
    str_ref: &Str<'_>,
    pattern: &TextPattern,
    replacement: &Str<'_>,
) -> UnicodeResult<TextString> {
    match pattern {
        TextPattern::Literal(lit) => {
            if lit.as_str().is_empty() {
                return Err(UnicodeError::new(
                    UnicodeErrorKind::InvalidRange,
                    "empty pattern is not allowed",
                )
                .with_phase("text.replace.literal"));
            }
            Ok(TextString::from_std(
                str_ref.as_str().replace(lit.as_str(), replacement.as_str()),
            ))
        }
        TextPattern::GraphemeSeq(seq) => replace_grapheme_sequence(str_ref, seq, replacement),
    }
}

fn find_grapheme_sequence_start(str_ref: &Str<'_>, pattern: &GraphemeSeq) -> Option<GraphemeIndex> {
    let graphemes = segment_graphemes(str_ref).ok()?;
    if pattern.is_empty() {
        return Some(0);
    }

    let clusters = graphemes.clusters();
    let expected_clusters = pattern.clusters();
    if expected_clusters.len() > clusters.len() {
        return None;
    }

    for start in 0..=(clusters.len() - expected_clusters.len()) {
        let mut matched = true;
        for (offset, expected) in expected_clusters.iter().enumerate() {
            if clusters[start + offset].as_str() != expected.as_str() {
                matched = false;
                break;
            }
        }
        if matched {
            return Some(start);
        }
    }
    None
}

fn replace_grapheme_sequence(
    str_ref: &Str<'_>,
    pattern: &GraphemeSeq,
    replacement: &Str<'_>,
) -> UnicodeResult<TextString> {
    if pattern.is_empty() {
        return Err(UnicodeError::new(
            UnicodeErrorKind::InvalidRange,
            "empty pattern is not allowed",
        )
        .with_phase("text.replace.grapheme"));
    }

    let graphemes = segment_graphemes(str_ref)?;
    let clusters = graphemes.clusters();
    let expected_clusters = pattern.clusters();
    if expected_clusters.len() > clusters.len() {
        return Ok(TextString::from_std(str_ref.as_str().to_string()));
    }

    let mut index = 0usize;
    let mut output = std::string::String::new();
    while index < clusters.len() {
        let mut matched = false;
        if index + expected_clusters.len() <= clusters.len() {
            matched = true;
            for (offset, expected) in expected_clusters.iter().enumerate() {
                if clusters[index + offset].as_str() != expected.as_str() {
                    matched = false;
                    break;
                }
            }
        }

        if matched {
            output.push_str(replacement.as_str());
            index += expected_clusters.len();
        } else {
            output.push_str(clusters[index].as_str());
            index += 1;
        }
    }

    Ok(TextString::from_std(output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_literal_returns_byte_index() {
        let input = Str::from("hello reml");
        let pattern = TextPattern::Literal(TextString::from_slice("reml"));
        assert_eq!(find(&input, &pattern), Some(6));
    }

    #[test]
    fn find_grapheme_sequence_returns_grapheme_index() {
        let input = Str::from("a🙂b🙂");
        let pattern =
            TextPattern::GraphemeSeq(segment_graphemes(&Str::from("🙂b")).expect("owned pattern"));
        assert_eq!(find_grapheme(&input, &pattern), Some(1));
    }

    #[test]
    fn replace_grapheme_sequence_replaces_all_matches() {
        let input = Str::from("a🙂b🙂");
        let pattern =
            TextPattern::GraphemeSeq(segment_graphemes(&Str::from("🙂")).expect("owned pattern"));
        let replaced = replace(&input, &pattern, &Str::from("*")).expect("replace");
        assert_eq!(replaced.as_str(), "a*b*");
    }

    #[test]
    fn replace_rejects_empty_patterns_with_invalid_range() {
        for pattern in [
            TextPattern::Literal(TextString::from_slice("")),
            TextPattern::GraphemeSeq(
                segment_graphemes(&Str::from("")).expect("empty owned pattern"),
            ),
        ] {
            let error = replace(&Str::from("x"), &pattern, &Str::from("y")).unwrap_err();
            assert_eq!(error.kind(), UnicodeErrorKind::InvalidRange);
        }
    }

    #[test]
    fn replace_grapheme_sequence_does_not_match_inside_cluster() {
        let input = Str::from("a\u{301}");
        let pattern = TextPattern::GraphemeSeq(
            segment_graphemes(&Str::from("\u{301}")).expect("owned pattern"),
        );
        let replaced = replace(&input, &pattern, &Str::from("x")).expect("replace");
        assert_eq!(replaced.as_str(), "a\u{301}");
    }

    #[test]
    fn text_pattern_owns_literal_and_grapheme_sequence_after_inputs_drop() {
        let literal = {
            let source = TextString::from_slice("reml");
            TextPattern::Literal(source.clone())
        };
        let grapheme = {
            let source = Str::from("🙂b");
            TextPattern::GraphemeSeq(segment_graphemes(&source).expect("owned pattern"))
        };
        assert_eq!(find(&Str::from("hello reml"), &literal), Some(6));
        assert_eq!(find_grapheme(&Str::from("a🙂b"), &grapheme), Some(1));
    }
}
