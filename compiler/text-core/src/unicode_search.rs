use std::ops::Range;
use unicode_normalization::{char::canonical_combining_class, UnicodeNormalization};
use unicode_segmentation::UnicodeSegmentation;

/// 最初の正準等価な一致を、元の文字列の書記素境界による半開バイト範囲で返す。
pub fn find_canonical(text: &str, needle: &str) -> Option<Range<usize>> {
    if needle.is_empty() {
        return Some(0..0);
    }
    let needle: String = needle.nfd().collect();
    let mut normalized = String::with_capacity(text.len());
    let mut boundaries = Vec::new();
    let mut may_reorder_at_boundary = false;
    for (offset, cluster) in text.grapheme_indices(true) {
        boundaries.push((offset, normalized.len()));
        let mut decomposition = cluster.nfd();
        if let Some(first) = decomposition.next() {
            may_reorder_at_boundary |= offset != 0 && canonical_combining_class(first) != 0;
            normalized.push(first);
        }
        normalized.extend(decomposition);
    }
    boundaries.push((text.len(), normalized.len()));

    if may_reorder_at_boundary {
        // 版が異なる書記素データと正規化データでは、境界を越えて結合文字が並び替わりうる。
        // 分解後のバイト長は並び替えで変わらないため、その長さで照合する範囲を絞る。
        let mut end_index = 0;
        for &(start, normalized_start) in &boundaries {
            let expected_end = normalized_start.checked_add(needle.len())?;
            end_index += boundaries[end_index..].partition_point(|&(_, end)| end < expected_end);
            let &(end, normalized_end) = boundaries.get(end_index)?;
            if normalized_end == expected_end && text[start..end].nfd().eq(needle.chars()) {
                return Some(start..end);
            }
        }
        return None;
    }

    let mut offset = 0;
    while let Some(found) = normalized[offset..].find(&needle) {
        let start = offset + found;
        let end = start + needle.len();
        let start_index = boundaries.partition_point(|&(_, boundary)| boundary < start);
        if boundaries[start_index].1 == start {
            if let Ok(end_index) = boundaries.binary_search_by_key(&end, |&(_, boundary)| boundary)
            {
                return Some(boundaries[start_index].0..boundaries[end_index].0);
            }
        }
        // 次の書記素境界から調べ、直前の候補と重なる一致も拾う。
        let next_index = start_index + usize::from(boundaries[start_index].1 == start);
        offset = boundaries[next_index].1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_search_returns_original_byte_ranges() {
        assert_eq!(find_canonical("e\u{301}x", "é"), Some(0..3));
        assert_eq!(find_canonical("éx", "e\u{301}"), Some(0..2));
        assert_eq!(find_canonical("ééx", "éx"), Some(2..5));
        assert_eq!(find_canonical("aab\u{301}aaab", "aab"), Some(6..9));
        assert_eq!(find_canonical("éñ\u{301}z", "n\u{303}\u{301}z"), Some(2..7));
        assert_eq!(find_canonical("👩‍💻", "👩"), None);
        assert_eq!(find_canonical("e\u{301}", "e"), None);
        assert_eq!(find_canonical("ＡÉ", "A"), None);
        assert_eq!(find_canonical("É", "é"), None);
        assert_eq!(find_canonical("", "x"), None);
        assert_eq!(find_canonical("é", ""), Some(0..0));
        assert_eq!(find_canonical("", ""), Some(0..0));
    }

    #[test]
    fn canonical_search_handles_reordering_across_segmentation_boundaries() {
        // U+1ACF は Unicode 17.0 で追加された結合文字。16.0 の書記素データでは別クラスタ。
        let text = "a\u{1ACF}\u{323}";
        assert_eq!(text.graphemes(true).count(), 2);
        assert_eq!(
            find_canonical(text, "a\u{323}\u{1ACF}"),
            Some(0..text.len())
        );
        assert_eq!(find_canonical(text, "a"), Some(0..1));
        assert_eq!(find_canonical(text, "a\u{323}"), None);
    }
}
