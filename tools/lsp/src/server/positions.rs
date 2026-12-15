//! Converts source positions and ranges using only the source and spans.
//! Each entry point retains its own rules for out-of-range positions and column counting.
use crate::diagnostic::json as diag_json;
use crate::Span;
use serde_json::{json, Value};

pub(super) struct CallPrefix<'a> {
    pub(super) callee: &'a str,
    pub(super) callee_end: usize,
    pub(super) arguments: &'a str,
}

pub(super) fn call_prefix_at_position(
    text: &str,
    line: u32,
    character: u32,
) -> Option<CallPrefix<'_>> {
    let offset = lsp_position_to_byte_offset(text, line, character)?;
    let before_cursor = text.get(..offset)?;
    let mut parens = Vec::new();
    for (index, ch) in before_cursor.char_indices() {
        match ch {
            '(' => parens.push(index),
            ')' => {
                parens.pop();
            }
            _ => {}
        }
    }
    let open = *parens.last()?;
    let prefix = before_cursor.get(..open)?.trim_end();
    let callee_start = prefix
        .char_indices()
        .rev()
        .find(|(_, ch)| *ch != '_' && !unicode_ident::is_xid_continue(*ch))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let callee = prefix.get(callee_start..)?;
    if callee.is_empty() {
        return None;
    }
    Some(CallPrefix {
        callee,
        callee_end: prefix.len(),
        arguments: before_cursor.get(open + 1..)?,
    })
}

pub(super) fn byte_offset_to_lsp_character(source: &str, line: u32, offset: usize) -> Option<u32> {
    let line_start = line_start_offset(source, line)?;
    let slice = source.get(line_start..offset)?;
    u32::try_from(slice.encode_utf16().count()).ok()
}

/// Converts a source span to an LSP range with UTF-16 columns.
pub(super) fn span_to_lsp_range(span: Span, source: &str) -> Value {
    let index = diag_json::LineIndex::new(source);
    let position = |offset: u32| {
        let end = (offset as usize).min(source.len());
        let (line, column) = index.line_col(end);
        let column = column.saturating_sub(1);
        let character = source
            .get(end - column as usize..end)
            .map_or(column, |prefix| prefix.encode_utf16().count() as u32);
        (line.saturating_sub(1), character)
    };
    let (start_line, start_character) = position(span.start);
    let (end_line, end_character) = position(span.end);
    json!({
        "start": {"line": start_line, "character": start_character},
        "end": {"line": end_line, "character": end_character},
    })
}

/// Converts an LSP position with a UTF-16 column to a UTF-8 byte offset.
pub(super) fn lsp_position_to_byte_offset(text: &str, line: u32, character: u32) -> Option<usize> {
    let line_start = line_start_offset(text, line)?;
    let line_end = text[line_start..]
        .find(['\n', '\r'])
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
    reml_text_core::line_breaks(text)
        .nth(line as usize - 1)
        .map(|newline| newline.end)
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
    let mut line = 0;
    let mut line_start = 0;
    for newline in reml_text_core::line_breaks(text) {
        if offset <= newline.start {
            break;
        }
        // CRLFの途中には対応するLSP位置がない。
        if offset < newline.end {
            return None;
        }
        line += 1;
        line_start = newline.end;
    }
    let character = text[line_start..offset].encode_utf16().count() as u32;
    Some((line, character))
}

pub(super) fn byte_span_to_lsp_range(source: &str, span: Span) -> Option<Value> {
    let (start_line, start_character) = byte_offset_to_lsp_position(source, span.start as usize)?;
    let (end_line, end_character) = byte_offset_to_lsp_position(source, span.end as usize)?;
    Some(json!({
        "start": {"line": start_line, "character": start_character},
        "end": {"line": end_line, "character": end_character},
    }))
}
