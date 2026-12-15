//! Checks the UTF-16, newline, and span boundaries used by multiple display tests.
use super::{positions, Span};
#[test]
fn shared_position_boundaries_preserve_current_contract() {
    let source = "日本😀\r\n終\n";
    let offset = "日本😀".len();
    assert_eq!(
        positions::byte_offset_to_lsp_position(source, offset),
        Some((0, 4))
    );
    assert_eq!(
        positions::lsp_position_to_byte_offset(source, 0, 4),
        Some(offset)
    );
    assert_eq!(
        positions::byte_offset_to_lsp_character(source, 0, offset),
        Some(4)
    );
    assert_eq!(positions::line_start_offset(source, 1), Some(offset + 2));
    assert_eq!(positions::utf16_column_to_byte_offset("😀", 1), None);
    assert_eq!(
        positions::span_to_lsp_range(Span::new(0, 0), source),
        serde_json::json!({"start":{"line":0,"character":0},"end":{"line":0,"character":0}})
    );
}
