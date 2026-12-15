//! Recognizes completed HTML markup before each interpolation in the v0.1 text context.

use once_cell::sync::Lazy;
use regex::Regex;

// Accept only whole markup tokens with unambiguous attribute boundaries.
static START_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r#"(?x)\A<([a-zA-Z][a-zA-Z0-9-]*)
            (?:[\x20\t\n\r\x0c]+[a-zA-Z_:][a-zA-Z0-9_.:-]*
                (?:[\x20\t\n\r\x0c]*=[\x20\t\n\r\x0c]*
                    (?:"[^"]*"|'[^']*'|[^\x20\t\n\r\x0c"'=`<>]+)
                )?
            )*[\x20\t\n\r\x0c]*/?>"#,
    )
    .expect("HTML start tag pattern")
});
static END_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\A</([a-zA-Z][a-zA-Z0-9-]*)[\x20\t\n\r\x0c]*>").expect("HTML end tag pattern")
});
static DOCTYPE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i-u)\A<!doctype[\x20\t\n\r\x0c]+html[\x20\t\n\r\x0c]*>")
        .expect("HTML doctype pattern")
});

const TEXT_ELEMENTS: &[&str] = &[
    "script", "style", "textarea", "title", "iframe", "xmp", "noembed", "noframes",
];
const AMBIGUOUS_ELEMENTS: &[&str] = &["noscript", "plaintext", "svg", "math", "template"];

pub(super) fn text_boundary(mut input: &str) -> Result<(), &'static str> {
    while let Some(open) = input.find('<') {
        input = &input[open..];
        if let Some(comment) = input.strip_prefix("<!--") {
            input = after_comment(comment).ok_or("コメント")?;
        } else if let Some(declaration) = DOCTYPE.find(input) {
            input = &input[declaration.end()..];
        } else if let Some(close) = END_TAG.find(input) {
            input = &input[close.end()..];
        } else if let Some(start) = START_TAG.captures(input) {
            let name = start.get(1).expect("HTML tag name").as_str();
            input = &input[start.get(0).expect("HTML start tag").end()..];
            if AMBIGUOUS_ELEMENTS
                .iter()
                .any(|tag| name.eq_ignore_ascii_case(tag))
            {
                return Err("文脈を確定できない要素の開始以降");
            }
            if let Some(raw) = TEXT_ELEMENTS
                .iter()
                .find(|tag| name.eq_ignore_ascii_case(tag))
            {
                input = after_text_element(input, raw).ok_or("本文と異なる規則をもつ要素の内部")?;
            }
        } else {
            match input.as_bytes().get(1) {
                None | Some(b'!' | b'/' | b'?') => return Err("タグや宣言の内部"),
                Some(byte) if byte.is_ascii_alphabetic() => return Err("タグや属性の内部"),
                Some(_) => input = &input[1..],
            }
        }
    }
    Ok(())
}

fn after_comment(comment: &str) -> Option<&str> {
    if comment.starts_with('>') || comment.starts_with("->") {
        return None;
    }
    comment[comment.find("--")?..].strip_prefix("-->")
}

fn after_text_element<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    for (offset, _) in input.match_indices('<') {
        let tail = &input[offset..];
        let next = *tail.as_bytes().get(1)?;
        if !next.is_ascii_alphabetic() && !matches!(next, b'!' | b'/' | b'?') {
            continue;
        }
        // Insertion modes can ignore a text element's opening tag. Only resume
        // interpolation if its literal content contained no other markup.
        let close = END_TAG.captures(tail)?;
        return close
            .get(1)?
            .as_str()
            .eq_ignore_ascii_case(name)
            .then(|| &tail[close.get(0).expect("HTML end tag").end()..]);
    }
    None
}
