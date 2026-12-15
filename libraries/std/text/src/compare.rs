//! Comparison operations for the Unicode facade.
//!
//! UTF-8、スカラ値、NFCでの正準等価性を比較する。

use super::Str;
use unicode_normalization::UnicodeNormalization;

/// Compares the UTF-8 bytes.
pub fn eq_bytes(left: &Str<'_>, right: &Str<'_>) -> bool {
    left.as_str().as_bytes() == right.as_str().as_bytes()
}

/// Compares the Unicode code points.
pub fn eq_codepoint(left: &Str<'_>, right: &Str<'_>) -> bool {
    left.as_str().chars().eq(right.as_str().chars())
}

/// Unicodeで正準等価な文字列を同じ値として照合する。
pub fn eq_canonical(left: &Str<'_>, right: &Str<'_>) -> bool {
    let (left, right) = (left.as_str(), right.as_str());
    left == right || (!(left.is_ascii() && right.is_ascii()) && left.nfc().eq(right.nfc()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_bytes_matches_utf8_bytes() {
        let left = Str::from("Cafe\u{301}");
        let right = Str::from("Café");
        assert!(!eq_bytes(&left, &right));
    }

    #[test]
    fn eq_codepoint_matches_unicode_scalars() {
        let left = Str::from("Cafe\u{301}");
        let right = Str::from("Café");
        assert!(!eq_codepoint(&left, &right));
    }

    #[test]
    fn eq_canonical_keeps_case_and_compatibility_distinctions() {
        assert!(eq_canonical(&Str::from("Café"), &Str::from("Cafe\u{301}")));
        assert!(!eq_canonical(&Str::from("Café"), &Str::from("café")));
        assert!(!eq_canonical(&Str::from("Ａ"), &Str::from("A")));
    }
}
