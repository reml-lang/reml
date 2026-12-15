use super::*;

fn bytes(start_byte: u64, end_byte: u64) -> Utf8ByteRange {
    Utf8ByteRange {
        start_byte,
        end_byte,
    }
}

fn utf16(start_utf16: u64, end_utf16: u64) -> Utf16Range {
    Utf16Range {
        start_utf16,
        end_utf16,
    }
}

fn graphemes(start_grapheme: u64, end_grapheme: u64) -> GraphemeRange {
    GraphemeRange {
        start_grapheme,
        end_grapheme,
    }
}

#[test]
fn utf8_slices_distinguish_empty_ranges_from_invalid_positions() {
    let text = "猫A";
    assert_eq!(slice_by_utf8_bytes(text, bytes(0, 3)), Ok("猫"));
    assert_eq!(slice_by_utf8_bytes(text, bytes(4, 4)), Ok(""));
    assert_eq!(slice_from_utf8_byte(text, 3), Ok("A"));
    assert_eq!(slice_from_utf8_byte(text, 4), Ok(""));
    assert_eq!(
        slice_by_utf8_bytes(text, bytes(0, 1)),
        Err(TextPositionError::InsideScalar(1))
    );
    assert_eq!(
        slice_by_utf8_bytes(text, bytes(3, 2)),
        Err(TextPositionError::Reversed(3))
    );
    assert_eq!(
        slice_by_utf8_bytes(text, bytes(4, 5)),
        Err(TextPositionError::OutOfBounds(5))
    );
    assert_eq!(
        slice_from_utf8_byte(text, 1),
        Err(TextPositionError::InsideScalar(1))
    );
    assert_eq!(
        slice_from_utf8_byte(text, 5),
        Err(TextPositionError::OutOfBounds(5))
    );
}

#[test]
fn utf8_and_utf16_round_trip_every_scalar_boundary() {
    for text in ["", "Ascii", "界e\u{0301}🙂", "👩‍💻\r\n\0", "🇯🇵"] {
        let positions = text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(text.len()))
            .map(|byte| (byte as u64, text[..byte].encode_utf16().count() as u64))
            .collect::<Vec<_>>();
        for (index, &(b_start, w_start)) in positions.iter().enumerate() {
            for &(b_end, w_end) in &positions[index..] {
                let utf8_range = bytes(b_start, b_end);
                let utf16_range = utf16(w_start, w_end);
                assert_eq!(utf8_bytes_to_utf16_range(text, utf8_range), Ok(utf16_range));
                assert_eq!(utf16_range_to_utf8_bytes(text, utf16_range), Ok(utf8_range));
            }
        }
    }
    let text = "界e\u{0301}🙂";
    assert_eq!(
        utf16_range_to_utf8_bytes(text, utf16(3, 5)),
        Ok(bytes(6, 10))
    );
    assert_eq!(
        utf8_bytes_to_utf16_range(text, bytes(4, 6)),
        Ok(utf16(2, 3))
    );
}

#[test]
fn reports_invalid_endpoints_with_the_source_unit() {
    use TextPositionError::*;
    let text = "界e\u{0301}🙂";
    assert_eq!(
        utf16_range_to_utf8_bytes(text, utf16(4, 5)),
        Err(InsideScalar(4))
    );
    assert_eq!(
        utf16_range_to_utf8_bytes(text, utf16(3, 4)),
        Err(InsideScalar(4))
    );
    assert_eq!(
        utf16_range_to_utf8_bytes(text, utf16(5, 6)),
        Err(OutOfBounds(6))
    );
    assert_eq!(
        utf16_range_to_utf8_bytes(text, utf16(5, 4)),
        Err(Reversed(5))
    );
    assert_eq!(
        utf8_bytes_to_utf16_range(text, bytes(5, 6)),
        Err(InsideScalar(5))
    );
    assert_eq!(
        utf8_bytes_to_utf16_range(text, bytes(6, 7)),
        Err(InsideScalar(7))
    );
    assert_eq!(
        utf8_bytes_to_utf16_range(text, bytes(0, u64::MAX)),
        Err(OutOfBounds(u64::MAX))
    );
    assert_eq!(
        utf8_bytes_to_utf16_range(text, bytes(6, 1)),
        Err(Reversed(6))
    );
    assert_eq!(
        utf8_bytes_to_grapheme_range(text, bytes(4, 6)),
        Err(InsideGrapheme(4))
    );
    assert_eq!(
        utf8_bytes_to_grapheme_range(text, bytes(3, 4)),
        Err(InsideGrapheme(4))
    );
    assert_eq!(
        grapheme_range_to_utf8_bytes(text, graphemes(0, 4)),
        Err(OutOfBounds(4))
    );
    assert_eq!(
        grapheme_range_to_utf8_bytes(text, graphemes(3, 2)),
        Err(Reversed(3))
    );
}

#[test]
fn grapheme_conversion_and_expansion_respect_extended_boundaries() {
    let text = "界e\u{0301}🙂\r\n👩‍💻";
    let boundaries = [0, 3, 6, 10, 12, 23];
    for (start, &start_byte) in boundaries.iter().enumerate() {
        for (end, &end_byte) in boundaries.iter().enumerate().skip(start) {
            let utf8_range = bytes(start_byte, end_byte);
            let grapheme_range = graphemes(start as u64, end as u64);
            assert_eq!(
                utf8_bytes_to_grapheme_range(text, utf8_range),
                Ok(grapheme_range)
            );
            assert_eq!(
                grapheme_range_to_utf8_bytes(text, grapheme_range),
                Ok(utf8_range)
            );
            assert_eq!(
                expand_utf8_byte_range_to_grapheme_boundaries(text, utf8_range),
                Ok(utf8_range)
            );
        }
    }
    for (input, expanded) in [
        (bytes(4, 6), bytes(3, 6)),
        (bytes(4, 4), bytes(3, 6)),
        (bytes(4, 11), bytes(3, 12)),
        (bytes(16, 19), bytes(12, 23)),
    ] {
        assert_eq!(
            expand_utf8_byte_range_to_grapheme_boundaries(text, input),
            Ok(expanded)
        );
    }
    assert_eq!(
        expand_utf8_byte_range_to_grapheme_boundaries(text, bytes(5, 6)),
        Err(TextPositionError::InsideScalar(5))
    );
    assert_eq!(
        grapheme_range_to_utf8_bytes("", graphemes(0, 0)),
        Ok(bytes(0, 0))
    );
}

#[test]
fn display_columns_use_bias_for_wide_and_zero_width_graphemes() {
    use DisplayColumnBias::*;
    let text = "\u{0301}界👩‍💻\u{200B}x\u{200B}";
    for (column, before, after) in [
        (0, 0, 2),
        (1, 2, 5),
        (2, 5, 5),
        (3, 5, 16),
        (4, 16, 19),
        (5, 20, 23),
    ] {
        assert_eq!(
            display_column_to_utf8_byte(text, column, Before),
            Ok(before)
        );
        assert_eq!(display_column_to_utf8_byte(text, column, After), Ok(after));
    }
    assert_eq!(
        display_column_to_utf8_byte(text, 6, Before),
        Err(TextPositionError::OutOfBounds(6))
    );
    assert_eq!(display_column_to_utf8_byte("", 0, Before), Ok(0));
    assert_eq!(display_column_to_utf8_byte("\u{0301}", 0, After), Ok(2));
}
