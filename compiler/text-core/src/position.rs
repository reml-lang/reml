//! 元の文字列を基準にした位置・範囲の変換。

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16Range {
    pub start_utf16: u64,
    pub end_utf16: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf8ByteRange {
    pub start_byte: u64,
    pub end_byte: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphemeRange {
    pub start_grapheme: u64,
    pub end_grapheme: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextPositionError {
    Reversed(u64),
    OutOfBounds(u64),
    InsideScalar(u64),
    InsideGrapheme(u64),
}

impl TextPositionError {
    /// 公開エラーのコンストラクタ名、ABIタグ、入力位置を返す。
    pub const fn parts(self) -> (&'static str, i32, u64) {
        match self {
            Self::Reversed(offset) => ("Reversed", 0, offset),
            Self::OutOfBounds(offset) => ("OutOfBounds", 1, offset),
            Self::InsideScalar(offset) => ("InsideScalar", 2, offset),
            Self::InsideGrapheme(offset) => ("InsideGrapheme", 3, offset),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayColumnBias {
    Before,
    After,
}

/// 両端がスカラ値境界にある UTF-8 バイト範囲を借用する。
pub fn slice_by_utf8_bytes(text: &str, range: Utf8ByteRange) -> Result<&str, TextPositionError> {
    let (start, end) = check_utf8_range(text, range)?;
    Ok(&text[start..end])
}

/// UTF-8 のスカラ値境界から末尾までを借用する。
pub fn slice_from_utf8_byte(text: &str, start: u64) -> Result<&str, TextPositionError> {
    let start = check_byte_boundary(text, start)?;
    Ok(&text[start..])
}

pub fn utf16_range_to_utf8_bytes(
    text: &str,
    range: Utf16Range,
) -> Result<Utf8ByteRange, TextPositionError> {
    check_order(range.start_utf16, range.end_utf16)?;
    Ok(Utf8ByteRange {
        start_byte: utf16_offset_to_byte(text, range.start_utf16)?,
        end_byte: utf16_offset_to_byte(text, range.end_utf16)?,
    })
}

pub fn utf8_bytes_to_utf16_range(
    text: &str,
    range: Utf8ByteRange,
) -> Result<Utf16Range, TextPositionError> {
    let (start, end) = check_utf8_range(text, range)?;
    let start_utf16 = text[..start].encode_utf16().count() as u64;
    let end_utf16 = start_utf16 + text[start..end].encode_utf16().count() as u64;
    Ok(Utf16Range {
        start_utf16,
        end_utf16,
    })
}

pub fn utf8_bytes_to_grapheme_range(
    text: &str,
    range: Utf8ByteRange,
) -> Result<GraphemeRange, TextPositionError> {
    check_order(range.start_byte, range.end_byte)?;
    Ok(GraphemeRange {
        start_grapheme: grapheme_index_at_byte(text, check_byte_boundary(text, range.start_byte)?)?,
        end_grapheme: grapheme_index_at_byte(text, check_byte_boundary(text, range.end_byte)?)?,
    })
}

pub fn grapheme_range_to_utf8_bytes(
    text: &str,
    range: GraphemeRange,
) -> Result<Utf8ByteRange, TextPositionError> {
    check_order(range.start_grapheme, range.end_grapheme)?;
    Ok(Utf8ByteRange {
        start_byte: grapheme_index_to_byte(text, range.start_grapheme)?,
        end_byte: grapheme_index_to_byte(text, range.end_grapheme)?,
    })
}

pub fn expand_utf8_byte_range_to_grapheme_boundaries(
    text: &str,
    range: Utf8ByteRange,
) -> Result<Utf8ByteRange, TextPositionError> {
    let (start, end) = check_utf8_range(text, range)?;
    Ok(Utf8ByteRange {
        start_byte: surrounding_grapheme_boundaries(text, start).1 as u64,
        end_byte: surrounding_grapheme_boundaries(text, end).2 as u64,
    })
}

/// 一つの表示行を先頭から走査し、書記素境界の元バイト位置へ変換する。
pub fn display_column_to_utf8_byte(
    text: &str,
    column: u64,
    bias: DisplayColumnBias,
) -> Result<u64, TextPositionError> {
    let mut display_column = 0;
    let mut first_at_column = 0;
    for (start, grapheme) in text.grapheme_indices(true) {
        let width = grapheme.width() as u64;
        let end = start + grapheme.len();
        let next_column = display_column + width;
        if column < next_column {
            let byte = match (column == display_column, bias) {
                (true, DisplayColumnBias::Before) => first_at_column,
                (true, DisplayColumnBias::After) | (false, DisplayColumnBias::Before) => start,
                (false, DisplayColumnBias::After) => end,
            };
            return Ok(byte as u64);
        }
        if width != 0 {
            first_at_column = end;
        }
        display_column = next_column;
    }
    if column != display_column {
        return Err(TextPositionError::OutOfBounds(column));
    }
    Ok(match bias {
        DisplayColumnBias::Before => first_at_column,
        DisplayColumnBias::After => text.len(),
    } as u64)
}

fn check_order(start: u64, end: u64) -> Result<(), TextPositionError> {
    if start > end {
        return Err(TextPositionError::Reversed(start));
    }
    Ok(())
}

fn check_utf8_range(text: &str, range: Utf8ByteRange) -> Result<(usize, usize), TextPositionError> {
    check_order(range.start_byte, range.end_byte)?;
    Ok((
        check_byte_boundary(text, range.start_byte)?,
        check_byte_boundary(text, range.end_byte)?,
    ))
}

fn check_byte_boundary(text: &str, offset: u64) -> Result<usize, TextPositionError> {
    if offset > text.len() as u64 {
        return Err(TextPositionError::OutOfBounds(offset));
    }
    if !text.is_char_boundary(offset as usize) {
        return Err(TextPositionError::InsideScalar(offset));
    }
    Ok(offset as usize)
}

fn utf16_offset_to_byte(text: &str, offset: u64) -> Result<u64, TextPositionError> {
    let mut utf16 = 0;
    for (byte, scalar) in text.char_indices() {
        if utf16 == offset {
            return Ok(byte as u64);
        }
        utf16 += scalar.len_utf16() as u64;
        if utf16 > offset {
            return Err(TextPositionError::InsideScalar(offset));
        }
    }
    if utf16 == offset {
        return Ok(text.len() as u64);
    }
    Err(TextPositionError::OutOfBounds(offset))
}

fn grapheme_index_to_byte(text: &str, index: u64) -> Result<u64, TextPositionError> {
    let position = usize::try_from(index).ok().and_then(|index| {
        text.grapheme_indices(true)
            .map(|(start, _)| start)
            .chain(std::iter::once(text.len()))
            .nth(index)
    });
    position
        .map(|byte| byte as u64)
        .ok_or(TextPositionError::OutOfBounds(index))
}

fn grapheme_index_at_byte(text: &str, offset: usize) -> Result<u64, TextPositionError> {
    let (index, start, end) = surrounding_grapheme_boundaries(text, offset);
    if start != end {
        return Err(TextPositionError::InsideGrapheme(offset as u64));
    }
    Ok(index)
}

/// 検査済みのバイト位置を挟む境界を返す。境界上では両端が一致する。
fn surrounding_grapheme_boundaries(text: &str, offset: usize) -> (u64, usize, usize) {
    let mut index = 0;
    for (start, grapheme) in text.grapheme_indices(true) {
        let end = start + grapheme.len();
        if offset == start {
            return (index, start, start);
        }
        if offset < end {
            return (index, start, end);
        }
        index += 1;
    }
    (index, text.len(), text.len())
}

#[cfg(test)]
mod tests;
