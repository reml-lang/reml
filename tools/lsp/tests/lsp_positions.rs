//! Compares position handling for UTF-8, UTF-16, newlines, out-of-bounds input, and allocation behavior.
use reml_syntax::Span;
mod diagnostic {
    pub use reml_syntax::diagnostic::json;
}
#[path = "../src/server/positions.rs"]
mod current;
#[path = "lsp_positions/original.rs"]
mod original;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
thread_local! { static ALLOCATIONS: Cell<Option<(usize, usize)>> = const { Cell::new(None) }; }
struct CountingAllocator;
fn count(size: usize) {
    let _ = ALLOCATIONS.try_with(|counts| {
        if let Some((calls, bytes)) = counts.get() {
            counts.set(Some((calls + 1, bytes + size)));
        }
    });
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc(layout);
        count(layout.size());
        result
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc_zeroed(layout);
        count(layout.size());
        result
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = System.realloc(ptr, layout, size);
        count(size);
        result
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn measured<T>(build: impl FnOnce() -> T) -> (T, (usize, usize)) {
    ALLOCATIONS.with(|counts| counts.set(Some((0, 0))));
    let value = build();
    let counts = ALLOCATIONS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

macro_rules! compare {
    ($name:ident($($arg:expr),*)) => {{
        let (before, before_alloc) = measured(|| original::$name($($arg),*));
        let (after, after_alloc) = measured(|| current::$name($($arg),*));
        assert_eq!(after, before, stringify!($name));
        assert_eq!(serde_json::to_vec(&after).unwrap(), serde_json::to_vec(&before).unwrap());
        assert_eq!(after_alloc, before_alloc, stringify!($name));
    }};
}
#[test]
fn lf_positions_match_original_for_existing_lines() {
    let mut cases = 0;
    for source in [
        "",
        "a",
        "abc",
        "日本",
        "😀",
        "a😀b",
        "e\u{301}",
        "\n",
        "a\n",
        "\n\n",
        "😀\n\n終",
    ] {
        let last_line = source.bytes().filter(|b| *b == b'\n').count() as u32;
        for offset in (0..=source.len() + 1).chain([usize::MAX]) {
            compare!(byte_offset_to_lsp_position(source, offset));
            cases += 1;
            if let Some((line, column)) = current::byte_offset_to_lsp_position(source, offset) {
                assert_eq!(
                    current::lsp_position_to_byte_offset(source, line, column),
                    Some(offset)
                );
            }
            for line in (0..=last_line + 2).chain([u32::MAX]) {
                if line <= last_line {
                    compare!(byte_offset_to_lsp_character(source, line, offset));
                } else {
                    assert_eq!(
                        current::byte_offset_to_lsp_character(source, line, offset),
                        None
                    );
                }
                cases += 1;
            }
        }
        for line in (0..=last_line + 2).chain([u32::MAX]) {
            compare!(line_start_offset(source, line));
            cases += 1;
            for column in (0..=source.encode_utf16().count() as u32 + 2).chain([u32::MAX]) {
                compare!(lsp_position_to_byte_offset(source, line, column));
                cases += 1;
            }
        }
        for column in (0..=source.encode_utf16().count() as u32 + 2).chain([u32::MAX]) {
            compare!(utf16_column_to_byte_offset(source, column));
            cases += 1;
        }
        for start in (0..=source.len() + 1).chain([u32::MAX as usize]) {
            for end in (0..=source.len() + 1).chain([u32::MAX as usize]) {
                let span = Span::new(start as u32, end as u32);
                if source.is_ascii() {
                    compare!(span_to_lsp_range(span, source));
                } else {
                    // 旧実装のバイト単位の桁は、サーバーが宣言するUTF-16に換算して比べる。
                    let mut expected = original::span_to_lsp_range(span, source);
                    for side in ["start", "end"] {
                        let line = expected[side]["line"].as_u64().unwrap() as u32;
                        let column = expected[side]["character"].as_u64().unwrap() as usize;
                        let line_start = current::line_start_offset(source, line).unwrap();
                        if let Some(prefix) = source.get(line_start..line_start + column) {
                            expected[side]["character"] = prefix.encode_utf16().count().into();
                        }
                    }
                    assert_eq!(current::span_to_lsp_range(span, source), expected);
                }
                cases += 1;
            }
        }
    }
    println!("全位置比較 {cases} 構成");
}

#[test]
fn mixed_newlines_round_trip_at_utf16_boundaries() {
    let source = "a\r\nb\rc\n😀";
    for (offset, line, column) in [
        (0, 0, 0),
        (1, 0, 1),
        (3, 1, 0),
        (4, 1, 1),
        (5, 2, 0),
        (6, 2, 1),
        (7, 3, 0),
        (11, 3, 2),
    ] {
        assert_eq!(
            current::byte_offset_to_lsp_position(source, offset),
            Some((line, column))
        );
        assert_eq!(
            current::lsp_position_to_byte_offset(source, line, column),
            Some(offset)
        );
        assert_eq!(
            current::byte_offset_to_lsp_character(source, line, offset),
            Some(column)
        );
    }
    for offset in [2, 8, 9, 10] {
        assert_eq!(current::byte_offset_to_lsp_position(source, offset), None);
    }
    assert_eq!(current::lsp_position_to_byte_offset(source, 0, 2), None);
    assert_eq!(current::lsp_position_to_byte_offset(source, 3, 1), None);
}
