//! Three reference formatting functions that use validated formatters. The internal cache type stays private.
use serde_json::{json, Value};

pub(super) fn format_document_text(text: &str) -> String {
    crate::source_format::format_document_text(text)
}

pub(super) fn full_document_range(text: &str) -> Value {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.split('\n').collect::<Vec<_>>();
    if lines.is_empty() {
        lines.push("");
    }
    normalized_document_range(&lines)
}

fn normalized_document_range(lines: &[&str]) -> Value {
    let end_line = lines.len().saturating_sub(1);
    let end_character = lines
        .last()
        .map(|line| line.chars().map(char::len_utf16).sum::<usize>())
        .unwrap_or(0);
    json!({
        "start": {
            "line": 0,
            "character": 0
        },
        "end": {
            "line": end_line,
            "character": end_character
        }
    })
}
