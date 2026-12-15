use std::io::Cursor;

#[cfg(feature = "metrics")]
use reml_runtime::diagnostics::DiagnosticDomain;
use reml_runtime::io::{buffered, read_line};
use reml_runtime::parse::combinator::{InputPosition, Span};
use reml_runtime::text::{decode_stream, unicode_result_to_diagnostic, TextDecodeOptions};
use serde::Deserialize;

const CONTEXT_SNAPSHOT_JSON: &str =
    include_str!("data/std_io/buffered_reader/context_snapshot.json");

#[derive(Debug, Deserialize)]
struct ContextSnapshot {
    expected: ExpectedSnapshot,
}

#[derive(Debug, Deserialize)]
struct ExpectedSnapshot {
    operation: String,
    capability: String,
    buffer: BufferSnapshot,
}

#[derive(Debug, Deserialize)]
struct BufferSnapshot {
    capacity: u32,
}

#[test]
fn buffered_reader_context_snapshot_matches_expected_golden() {
    let cursor = Cursor::new(b"line one\n".to_vec());
    let reader = buffered(cursor, 1024).expect("buffered reader should succeed");
    let context = reader.context();
    let snapshot: ContextSnapshot =
        serde_json::from_str(CONTEXT_SNAPSHOT_JSON).expect("snapshot json should parse");
    assert_eq!(context.operation(), snapshot.expected.operation);
    assert_eq!(
        context.capability().expect("capability should be set"),
        snapshot.expected.capability
    );
    let buffer_stats = context
        .buffer()
        .expect("buffer stats should be recorded for buffered reader");
    assert_eq!(buffer_stats.capacity(), snapshot.expected.buffer.capacity);
}

#[test]
fn buffered_reader_updates_fill_stats_after_read_line() {
    let cursor = Cursor::new(b"first\nsecond".to_vec());
    let mut reader = buffered(cursor, 4096).expect("buffered reader should succeed");
    let first = read_line(&mut reader)
        .expect("read_line should succeed")
        .expect("line value expected");
    assert_eq!(first.as_str(), "first");
    let stats = reader
        .context()
        .buffer()
        .expect("buffer stats should exist after read_line");
    assert!(stats.fill() <= stats.capacity());
}

#[test]
fn buffered_reader_in_memory_path_does_not_synthesize_io_effects() {
    let cursor = Cursor::new(b"config: value\n".to_vec());
    let mut reader = buffered(cursor, 4096).expect("buffered reader should succeed");
    let _ = read_line(&mut reader)
        .expect("read_line should succeed")
        .expect("line value expected");

    let context = reader.context();
    assert_eq!(context.operation(), "buffered_reader");
    assert_eq!(context.capability(), Some("memory.buffered_io"));
    let effects = context.effects();
    assert!(
        !effects.io,
        "in-memory buffered reader should not synthesize io labels"
    );
    assert!(
        !effects.io_blocking,
        "in-memory buffered reader should not synthesize blocking io labels"
    );
    assert_eq!(effects.io_blocking_calls, 0);
}

#[test]
fn buffered_reader_supports_config_load_gate_capacity_and_context_contract() {
    let cursor = Cursor::new(b"service:\n  port: 8080\n".to_vec());
    let reader = buffered(cursor, 64 * 1024).expect("config load buffered reader should succeed");

    assert_eq!(reader.capacity(), 64 * 1024);

    let context = reader.context();
    assert_eq!(context.operation(), "buffered_reader");
    assert_eq!(context.capability(), Some("memory.buffered_io"));

    let buffer = context
        .buffer()
        .expect("buffer stats should exist for config load representative");
    assert_eq!(buffer.capacity(), 64 * 1024);
    assert_eq!(buffer.fill(), 0);

    let effects = context.effects();
    assert!(
        !effects.io,
        "config load representative should not synthesize io labels for in-memory buffered reader"
    );
    assert!(
        !effects.io_blocking,
        "config load representative should not synthesize blocking io labels for in-memory buffered reader"
    );
}

fn invalid_utf8_fixture() -> Vec<u8> {
    let mut bytes = b"hello buffered text\n__INVALID_UTF8__\n".to_vec();
    let marker = b"__INVALID_UTF8__";
    let position = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .expect("invalid buffered text decode fixture should contain sentinel marker");
    bytes.splice(position..position + marker.len(), [0xff]);
    bytes
}

#[test]
fn buffered_text_decode_gate_preserves_preview_and_decode_contracts() {
    let valid_bytes = b"hello buffered text\nsecond line\n".to_vec();

    let mut preview_reader =
        buffered(Cursor::new(valid_bytes.clone()), 4096).expect("buffered preview should succeed");
    let preview = read_line(&mut preview_reader)
        .expect("read_line should succeed for valid fixture")
        .expect("valid fixture should expose a first line");
    assert_eq!(preview.as_str(), "hello buffered text");

    let context = preview_reader.context();
    assert_eq!(context.operation(), "buffered_reader");
    assert_eq!(context.capability(), Some("memory.buffered_io"));
    let buffer = context
        .buffer()
        .expect("buffer stats should exist for buffered text decode representative");
    assert_eq!(buffer.capacity(), 4096);
    assert!(buffer.fill() <= buffer.capacity());

    let decoded = decode_stream(&mut Cursor::new(valid_bytes), TextDecodeOptions::default())
        .expect("valid fixture should decode");
    assert_eq!(decoded.as_str(), "hello buffered text\nsecond line\n");

    let invalid_bytes = invalid_utf8_fixture();

    let mut invalid_preview_reader = buffered(Cursor::new(invalid_bytes.clone()), 4096)
        .expect("buffered preview should still succeed for invalid fixture");
    let invalid_preview = read_line(&mut invalid_preview_reader)
        .expect("read_line should succeed before invalid utf-8 boundary")
        .expect("invalid fixture should still expose a first line");
    assert_eq!(invalid_preview.as_str(), "hello buffered text");

    let span = Span::new(
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    );
    let diagnostic = unicode_result_to_diagnostic(
        decode_stream(
            &mut Cursor::new(invalid_bytes),
            TextDecodeOptions::default(),
        )
        .map(|_| ()),
        span,
        "io",
    )
    .expect_err("invalid fixture should become Diagnostic through decode_stream facade");
    #[cfg(feature = "metrics")]
    assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Text));
    #[cfg(not(feature = "metrics"))]
    assert_eq!(diagnostic.domain, "text");
}
