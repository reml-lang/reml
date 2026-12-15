//! Line highlighting for CLI and LSP output.
//!
//! Converts a byte range to line text and columns and builds a
//! visual indicator using `~`.

use unicode_segmentation::UnicodeSegmentation;

/// Highlight information for presenting a `Span` in CLI and LSP output.
///
/// Each field contributes to displaying one line.
///
/// # Examples
///
/// ```
/// # use reml_text_core::span_highlight::span_highlight;
/// let source = "let x = 1;\n";
/// let start = source.find('x').unwrap();
/// let end = start + "x".len();
/// let highlight = span_highlight(source, start, end).expect("highlight");
/// assert_eq!(highlight.line, 1);
/// assert_eq!(highlight.column_start, 5);
/// assert_eq!(highlight.highlight_text, "x");
/// ```
///
/// # Notes
///
/// - Columns are one-based and counted in graphemes.
/// - The indicator uses spaces aligned to `column_start` followed by `~`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanHighlight {
    /// One-based line number.
    pub line: u32,
    /// One-based start column in graphemes.
    pub column_start: u32,
    /// One-based exclusive end column in graphemes.
    pub column_end: u32,
    /// Full text of the selected line.
    pub line_text: std::string::String,
    /// Substring to highlight.
    pub highlight_text: std::string::String,
    /// Visual indicator made of spaces and `~`.
    pub indicator: std::string::String,
}

/// Builds highlight information for one line from the input and byte offsets.
///
/// Interprets `start` and `end` as UTF-8 byte offsets.
/// Clamps the range to one line and returns columns and an indicator.
///
/// # Examples
///
/// ```
/// # use reml_text_core::span_highlight::span_highlight;
/// let source = "let \u{540d} = \"\u{1f468}\u{200d}\u{1f4bb}\";\n";
/// let start = source.find("\u{540d}").unwrap();
/// let end = start + "\u{540d}".len();
/// let highlight = span_highlight(source, start, end).expect("highlight");
/// assert_eq!(highlight.line, 1);
/// assert_eq!(highlight.column_start, 5);
/// assert_eq!(highlight.column_end, 6);
/// ```
///
/// # Notes
///
/// - Clamps `start` and `end` to `source.len()`.
/// - Counts columns in graphemes, with a one-based `column_start`.
pub fn span_highlight(source: &str, start: usize, end: usize) -> Option<SpanHighlight> {
    if source.is_empty() {
        return None;
    }
    let len = source.len();
    let start = start.min(len);
    let end = end.min(len);
    let (line_start, line_end, line_number) = line_at(source, start);
    let highlight_start = start.min(line_end);
    let highlight_end = end.max(highlight_start).min(line_end);
    let line_slice = source.get(line_start..line_end)?;
    let prefix_slice = source.get(line_start..highlight_start)?;
    let highlight_slice = source.get(highlight_start..highlight_end)?;
    let prefix_graphemes = if prefix_slice.is_ascii() {
        prefix_slice.len() as u32
    } else {
        prefix_slice.graphemes(true).count() as u32
    };
    let highlight_graphemes = if highlight_slice.is_ascii() {
        highlight_slice.len() as u32
    } else {
        highlight_slice.graphemes(true).count() as u32
    };
    let column_start = prefix_graphemes + 1;
    let column_end = column_start + highlight_graphemes;
    let marker_len = if highlight_graphemes == 0 {
        1
    } else {
        highlight_graphemes as usize
    };
    let mut indicator = String::new();
    indicator.extend(std::iter::repeat_n(
        ' ',
        column_start.saturating_sub(1) as usize,
    ));
    indicator.extend(std::iter::repeat_n('~', marker_len));

    Some(SpanHighlight {
        line: line_number,
        column_start,
        column_end,
        line_text: line_slice.to_string(),
        highlight_text: highlight_slice.to_string(),
        indicator,
    })
}

fn line_at(source: &str, offset: usize) -> (usize, usize, u32) {
    let mut line_start = 0usize;
    let mut line_number = 1u32;
    for newline in crate::line_breaks(source) {
        if offset < newline.end {
            return (line_start, newline.start, line_number);
        }
        line_start = newline.end;
        line_number += 1;
    }
    (line_start, source.len(), line_number)
}

#[cfg(test)]
mod tests {
    use super::span_highlight;

    #[test]
    fn expect_span_highlight() {
        let source = "let 名 = \"👨‍💻\";\n";
        let start = source.find("名").unwrap();
        let end = start + "名".len();
        let highlight = span_highlight(source, start, end).expect("highlight");
        assert_eq!(highlight.line, 1);
        assert_eq!(highlight.column_start, 5);
        assert_eq!(highlight.column_end, 6);
        assert_eq!(highlight.highlight_text, "名");
        assert!(highlight.indicator.ends_with("~"));
    }

    #[test]
    fn span_highlight_handles_grapheme_clusters() {
        let source = "prefix 👩‍💻 suffix\n";
        let start = source.find("👩").unwrap();
        // The emoji is a single grapheme made of multiple code points.
        let end = start + "👩‍💻".len();
        let highlight = span_highlight(source, start, end).expect("highlight");
        assert_eq!(highlight.column_start, 8);
        assert_eq!(highlight.column_end, 9);
        assert_eq!(highlight.highlight_text, "👩‍💻");
        assert_eq!(highlight.indicator.trim(), "~");
    }
}
