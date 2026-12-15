//! Checks shared input boundaries and advances the parser source position.
use super::{Arc, Input};
use reml_parse_plan::lexer::SourcePosition;

#[inline(always)]
pub(super) fn advance(input: &Input, bytes: usize) -> Input {
    let available = input.source.len().saturating_sub(input.byte_offset);
    let step = bytes.min(available);
    let start = input.byte_offset;
    let end = input.byte_offset + step;
    let slice = validated_slice(&input.source, start, end, bytes);
    let position = SourcePosition {
        byte: start,
        line: input.line,
        column: input.column,
    }
    .advance(
        slice,
        start > 0 && input.source.as_bytes()[start - 1] == b'\r',
    );
    Input {
        source: Arc::clone(&input.source),
        byte_offset: position.byte,
        line: position.line,
        column: position.column,
    }
}

#[inline(always)]
fn validated_slice(source: &str, start: usize, end: usize, bytes: usize) -> &str {
    debug_assert!(
        source.is_char_boundary(start),
        "Input.byte_offset が UTF-8 境界ではありません: {start}"
    );
    debug_assert!(
        source.is_char_boundary(end),
        "Input.advance(bytes={bytes}) により UTF-8 境界でない位置へ進もうとしました: {end}"
    );
    source
        .get(start..end)
        .expect("Input.advance の範囲が UTF-8 境界ではありません（advance(bytes) の誤用の可能性）")
}

#[cfg(test)]
mod tests;
