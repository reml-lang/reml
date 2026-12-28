//! Reads the references, labels, and lines of an `asm` template.

use super::scalar_literals::{parse_string_literal_value, string_value_offsets};
use std::ops::Range;

/// A `$` in an `asm` template and what follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsmTemplatePart<'a> {
    /// Text without references.
    Text(&'a str),
    /// `$$`, a literal dollar sign.
    Dollar,
    /// `$name` or `${name:modifier}`.
    Reference {
        /// The operand name.
        name: &'a str,
        /// The register form, if one is given.
        modifier: Option<&'a str>,
    },
    /// A `$` that is followed by neither a name nor `$`. Holds the text to report.
    Invalid(&'a str),
}

/// Splits an `asm` template into text and references, each with its place in the template.
pub fn asm_template_parts(template: &str) -> Vec<(Range<usize>, AsmTemplatePart<'_>)> {
    let mut parts = Vec::new();
    let mut at = 0;
    while let Some(length) = template[at..].find('$') {
        let start = at + length;
        if length > 0 {
            parts.push((at..start, AsmTemplatePart::Text(&template[at..start])));
        }
        let (part, length) = reference(&template[start..]);
        at = start + length;
        parts.push((start..at, part));
    }
    if at < template.len() {
        parts.push((at..template.len(), AsmTemplatePart::Text(&template[at..])));
    }
    parts
}

/// Finds the labels with a name in an `asm` template.
///
/// `;` separates instructions on most targets. On Apple targets it starts a comment, and `%%`
/// separates instructions.
pub fn asm_named_labels(template: &str, apple: bool) -> Vec<Range<usize>> {
    let mut labels = Vec::new();
    let mut at = 0;
    while at < template.len() {
        at = instruction_start(template, at);
        while let Some((label, end)) = label(template, at) {
            if !template[label.clone()].bytes().all(|b| b.is_ascii_digit()) {
                labels.push(label);
            }
            at = instruction_start(template, end);
        }
        at = next_instruction(template, at, apple);
    }
    labels
}

/// Skips the blanks and comments in front of an instruction.
fn instruction_start(template: &str, mut at: usize) -> usize {
    loop {
        let rest = template[at..].trim_start();
        at = template.len() - rest.len();
        match rest.strip_prefix("/*") {
            Some(comment) => {
                at += comment.find("*/").map_or(rest.len(), |end| end + 4);
            }
            None => return at,
        }
    }
}

/// Reads `name:` and returns the place of the name and the offset after the colon.
fn label(template: &str, at: usize) -> Option<(Range<usize>, usize)> {
    let rest = &template[at..];
    let length = match rest.strip_prefix('"') {
        Some(quoted) => {
            quoted
                .find(['"', '\n'])
                .filter(|end| quoted[*end..].starts_with('"'))?
                + 2
        }
        None => rest
            .find(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '.' | '$')))
            .unwrap_or(rest.len()),
    };
    let gap = rest[length..].len() - rest[length..].trim_start_matches([' ', '\t']).len();
    let colon = length + gap;
    // `$name:` is an operand, so the assembler never sees a label with that name.
    let label = length > 0 && !rest.starts_with('$') && rest[colon..].starts_with(':');
    label.then(|| (at..at + length, at + colon + 1))
}

/// Finds the end of the instruction, past its separator.
fn next_instruction(template: &str, mut at: usize, apple: bool) -> usize {
    let mut quoted = false;
    while let Some(ch) = template[at..].chars().next() {
        let rest = &template[at..];
        let line_end = || at + rest.find('\n').map_or(rest.len(), |end| end + 1);
        match ch {
            '\n' => return at + 1,
            '\\' if quoted => at += 1,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '/' if rest.starts_with("//") => return line_end(),
            '/' if rest.starts_with("/*") => {
                at = instruction_start(template, at);
                continue;
            }
            ';' if apple => return line_end(),
            ';' => return at + 1,
            '%' if apple && rest.starts_with("%%") => return at + 2,
            _ => {}
        }
        at += template[at..].chars().next().map_or(0, char::len_utf8);
    }
    template.len()
}

/// Finds where the instruction on each line of a template starts, as offsets in its string
/// literal. Returns nothing if the source is not a string literal.
pub fn asm_literal_lines(literal: &str) -> Vec<usize> {
    if !literal
        .trim_start_matches(['r', '#', '\\'])
        .starts_with('"')
    {
        return Vec::new();
    }
    let text = parse_string_literal_value(literal, 0..literal.len());
    let offsets = string_value_offsets(literal);
    let mut at = 0;
    text.split('\n')
        .map(|line| {
            let start = at + line.len() - line.trim_start().len();
            at += line.len() + 1;
            offsets.offset(start)
        })
        .collect()
}

fn reference(text: &str) -> (AsmTemplatePart<'_>, usize) {
    let body = &text[1..];
    if body.starts_with('$') {
        return (AsmTemplatePart::Dollar, 2);
    }
    if let Some(inner) = body.strip_prefix('{') {
        let line = inner.split('\n').next().unwrap_or_default();
        let Some(end) = line.find('}') else {
            return (AsmTemplatePart::Invalid(&text[..2]), 2);
        };
        let length = end + 3;
        let (name, modifier) = match inner[..end].split_once(':') {
            Some((name, modifier)) => (name, Some(modifier)),
            None => (&inner[..end], None),
        };
        let valid = !name.is_empty()
            && name_length(name) == name.len()
            && modifier.is_none_or(|modifier| !modifier.is_empty());
        return if valid {
            (AsmTemplatePart::Reference { name, modifier }, length)
        } else {
            (AsmTemplatePart::Invalid(&text[..length]), length)
        };
    }
    match name_length(body) {
        0 => {
            let length = 1 + body
                .chars()
                .take_while(|ch| ch.is_alphanumeric())
                .map(char::len_utf8)
                .sum::<usize>();
            (AsmTemplatePart::Invalid(&text[..length]), length)
        }
        length => (
            AsmTemplatePart::Reference {
                name: &body[..length],
                modifier: None,
            },
            length + 1,
        ),
    }
}

/// Byte length of the lowercase identifier at the start of the text.
fn name_length(text: &str) -> usize {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first == '_' || (first.is_alphabetic() && !first.is_uppercase()) => {
            first.len_utf8()
                + chars
                    .take_while(|ch| *ch == '_' || ch.is_alphanumeric())
                    .map(char::len_utf8)
                    .sum::<usize>()
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{asm_literal_lines, asm_named_labels, asm_template_parts, AsmTemplatePart as Part};

    fn parts(template: &str) -> Vec<Part<'_>> {
        let parts = asm_template_parts(template);
        let mut at = 0;
        for (range, _) in &parts {
            assert_eq!(range.start, at, "{template}");
            at = range.end;
        }
        assert_eq!(at, template.len(), "{template}");
        parts.into_iter().map(|(_, part)| part).collect()
    }

    fn named<'a>(name: &'a str, modifier: Option<&'a str>) -> Part<'a> {
        Part::Reference { name, modifier }
    }

    #[test]
    fn splits_references_from_text() {
        assert_eq!(
            parts("add {$v.16b}, ${sum:x}1, $$5 $れむる"),
            [
                Part::Text("add {"),
                named("v", None),
                Part::Text(".16b}, "),
                named("sum", Some("x")),
                Part::Text("1, "),
                Part::Dollar,
                Part::Text("5 "),
                named("れむる", None),
            ]
        );
    }

    #[test]
    fn keeps_malformed_references() {
        for (template, text) in [
            ("$0", "$0"),
            ("$Name, x", "$Name"),
            ("$ x", "$"),
            ("${0:w}", "${0:w}"),
            ("${}", "${}"),
            ("${x:}", "${x:}"),
            ("${x\n}", "${"),
        ] {
            assert_eq!(parts(template)[0], Part::Invalid(text), "{template}");
        }
    }

    #[test]
    fn finds_named_labels_at_the_start_of_instructions() {
        let names = |template: &str, apple| -> Vec<String> {
            asm_named_labels(template, apple)
                .into_iter()
                .map(|range| template[range].to_string())
                .collect()
        };
        for (template, labels) in [
            ("1: nop\nb 1b", &[][..]),
            ("loop:\n b loop", &["loop"]),
            ("  .Lx$$1 : nop", &[".Lx$$1"]),
            ("1: 2: end: nop", &["end"]),
            ("\"a b\": nop", &["\"a b\""]),
            ("/* a: */ b: nop", &["b"]),
            ("nop // a:\nnop /* \n c: */\nadd x0, x0, :lo12:d", &[]),
            (".ascii \"\\\"; e:\"", &[]),
            ("$x: nop", &[]),
            ("ループ: nop", &["ループ"]),
            ("nop /*", &[]),
        ] {
            assert_eq!(names(template, false), labels, "{template}");
            assert_eq!(names(template, true), labels, "{template}");
        }
        let separated = "nop; a: nop %% b: nop";
        assert_eq!(names(separated, false), ["a"]);
        assert_eq!(names(separated, true), [""; 0]);
        assert_eq!(names("nop %% b: nop ; a:", true), ["b"]);
    }

    #[test]
    fn finds_the_source_of_each_line() {
        let starts = |literal: &str| -> Vec<String> {
            asm_literal_lines(literal)
                .into_iter()
                .map(|at| literal[at..].chars().take(2).collect())
                .collect()
        };
        assert_eq!(starts(r#""aa\n\tbb\u{41}\ncc""#), ["aa", "bb", "cc"]);
        assert_eq!(
            starts("\"\"\"\n  aa\n\n  bb\n\"\"\""),
            ["\n ", "aa", "\n ", "bb", "\"\""]
        );
        assert_eq!(starts("r##\"aa\\n\n bb\"##"), ["aa", "bb"]);
        assert_eq!(starts("asm(\"nop\")"), [""; 0]);
    }
}
