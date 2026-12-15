//! Converts source positions and ranges using only the source and spans.
//! Each entry point retains its own rules for out-of-range positions and column counting.
use crate::diagnostic::json as diag_json;
use crate::Span;
use serde_json::{json, Value};

pub(super) fn byte_offset_to_lsp_character(source: &str, line: u32, offset: usize) -> Option<u32> {
    let line_start = source
        .split_inclusive('\n')
        .take(line as usize)
        .map(str::len)
        .sum::<usize>();
    let slice = source.get(line_start..offset)?;
    u32::try_from(slice.encode_utf16().count()).ok()
}

/// Converts a source span to an LSP range.
pub(super) fn span_to_lsp_range(span: Span, source: &str) -> Value {
    let index = diag_json::LineIndex::new(source);
    let (start_line, start_col) = index.line_col(span.start as usize);
    let (end_line, end_col) = index.line_col(span.end as usize);
    json!({
        "start": {
            "line": start_line.saturating_sub(1),
            "character": start_col.saturating_sub(1)
        },
        "end": {
            "line": end_line.saturating_sub(1),
            "character": end_col.saturating_sub(1)
        }
    })
}

/// Converts an LSP position with a UTF-16 column to a UTF-8 byte offset.
pub(super) fn lsp_position_to_byte_offset(text: &str, line: u32, character: u32) -> Option<usize> {
    let line_start = line_start_offset(text, line)?;
    let line_end = text[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(text.len());
    let line_slice = &text[line_start..line_end];
    utf16_column_to_byte_offset(line_slice, character).map(|offset| line_start + offset)
}

/// Returns the byte offset of the requested line's start.
pub(super) fn line_start_offset(text: &str, line: u32) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    let mut current_line = 0_u32;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            current_line += 1;
            if current_line == line {
                return Some(idx + ch.len_utf8());
            }
        }
    }
    None
}

/// Converts a UTF-16 column to a UTF-8 byte offset within the line.
pub(super) fn utf16_column_to_byte_offset(line: &str, column: u32) -> Option<usize> {
    if column == 0 {
        return Some(0);
    }
    let mut units = 0_u32;
    for (byte_idx, ch) in line.char_indices() {
        if units == column {
            return Some(byte_idx);
        }
        units = units.checked_add(ch.len_utf16() as u32)?;
        if units > column {
            return None;
        }
    }
    if units == column {
        Some(line.len())
    } else {
        None
    }
}

pub(super) fn byte_offset_to_lsp_position(text: &str, offset: usize) -> Option<(u32, u32)> {
    if offset > text.len() || !text.is_char_boundary(offset) {
        return None;
    }
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = text[line_start..offset].encode_utf16().count() as u32;
    Some((line, character))
}
