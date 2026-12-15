//! Reference codec for the incremental store, using production public DTO types.
use reml_lsp::session::{Position, Range};

pub(crate) fn lsp_range_to_byte_range(text: &str, range: Range) -> Option<(usize, usize)> {
    let start = lsp_position_to_byte_offset(text, range.start)?;
    let end = lsp_position_to_byte_offset(text, range.end)?;
    if start > end {
        return None;
    }
    Some((start, end))
}

fn lsp_position_to_byte_offset(text: &str, position: Position) -> Option<usize> {
    let line_start = line_start_offset(text, position.line)?;
    let line_end = text[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(text.len());
    let line_slice = &text[line_start..line_end];
    utf16_column_to_byte_offset(line_slice, position.character).map(|offset| line_start + offset)
}

fn line_start_offset(text: &str, line: u32) -> Option<usize> {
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

fn utf16_column_to_byte_offset(line: &str, column: u32) -> Option<usize> {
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
