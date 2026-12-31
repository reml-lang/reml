use super::{compile, is_match, ErrorKind, Unit};

fn text(pattern: &str, input: &str) -> bool {
    let table = compile(pattern, Unit::Scalar).unwrap_or_else(|error| panic!("{pattern}: {error}"));
    is_match(&table, input.as_bytes())
}

fn bytes(pattern: &str, input: &[u8]) -> bool {
    is_match(&compile(pattern, Unit::Byte).expect(pattern), input)
}

fn error(pattern: &str) -> ErrorKind {
    compile(pattern, Unit::Scalar).expect_err(pattern).kind
}

#[test]
fn a_pattern_matches_the_whole_input() {
    assert!(text("a|ab", "ab"));
    assert!(text("^a|b$", "b"));
    assert!(!text("abc", "xabc"));
    assert!(!text("abc", "abcx"));
    assert!(!text("abc$", "abc\n"));
    assert!(text("", ""));
    assert!(!text("", "a"));
    assert!(text("a\0b", "a\0b"));
    assert!(text("(?m)^a$\n^b$", "a\nb"));
    assert!(!text("[a&&b]", "a"));
}

#[test]
fn a_string_pattern_consumes_unicode_scalars() {
    assert!(text(".", "か"));
    assert!(!text("...", "か"));
    assert!(text("か+", "かか"));
    assert!(text("[か-な]", "が"));
    assert!(text("[^a]", "か"));
    assert!(text(r"\p{Hiragana}+", "かな"));
    assert!(text("(?i)É", "é"));
    assert!(text(r"\u{304b}", "か"));
}

#[test]
fn shorthands_are_ascii_only() {
    assert!(text(r"\d+\s\w+", "12 ab_3"));
    assert!(!text(r"\d", "１"));
    assert!(!text(r"\w", "か"));
    assert!(text(r"\W", "か"));
    assert!(text(r"[\W&&[^ ]]", "か"));
    assert!(!text(r"[\s\d]", "\u{3000}"));
    assert!(text(r"\bab\b", "ab"));
    assert!(text(r"か\bab\bな", "かabな"));
    assert!(!text(r"\bか\b", "か"));
    assert!(text(r"か\Bな", "かな"));
    assert!(text(r"\b{start}ab\b{end}", "ab"));
}

#[test]
fn a_bytes_pattern_consumes_single_bytes() {
    assert!(bytes(".", b"\xff"));
    assert!(!bytes(".", "か".as_bytes()));
    assert!(bytes("か+", "かか".as_bytes()));
    assert!(bytes(r"(?s-u:\x89PNG.*)", b"\x89PNG\n\0"));
}

#[test]
fn nested_repetition_does_not_backtrack() {
    assert!(text("(a+)+b|a+", &"a".repeat(10_000)));
    assert!(!text("(a|aa)+b", &"a".repeat(10_000)));
}

#[test]
fn errors_distinguish_invalid_unsupported_and_large_patterns() {
    for pattern in [
        "(",
        "[",
        "*",
        "a{3,2}",
        r"\Qa\E",
        r"\h",
        r"\p{Nope}",
        "(?>a)",
    ] {
        assert_eq!(error(pattern), ErrorKind::Syntax, "{pattern}");
    }
    for pattern in [r"(a)\1", "(?=a)a", "(?!a)b", "a(?<=a)b"] {
        assert_eq!(error(pattern), ErrorKind::Unsupported, "{pattern}");
    }
    for pattern in [r"\p{L}{1,64}", "(.*a.{12})", "((a{1,200}){1,200}){1,200}"] {
        assert_eq!(error(pattern), ErrorKind::TooLarge, "{pattern}");
    }
    let error = compile("ab(", Unit::Scalar).unwrap_err();
    assert_eq!(error.range, Some((2, 3)));
}

#[test]
fn common_patterns_stay_small() {
    for (pattern, limit) in [
        (r"\d+", 300),
        ("[0-9]{4}-[0-9]{2}-[0-9]{2}", 400),
        (r"\w{1,64}", 600),
        (r"[\w.%+-]+@[\w.-]+\.[a-zA-Z]{2,}", 400),
        ("[ぁ-んァ-ヶ一-龠]+", 1_000),
        (".{1,64}", 20_000),
        (r"\p{L}+", 80_000),
    ] {
        let size = compile(pattern, Unit::Scalar).expect(pattern).len();
        assert!(size <= limit, "{pattern}: {size}");
    }
}
