use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;

#[cfg(feature = "metrics")]
use reml_runtime::diagnostics::DiagnosticDomain;
use reml_runtime::parse::combinator::{InputPosition, Span};
use reml_runtime::text::{
    decode_stream, encode_stream, take_text_effects_snapshot, unicode_result_to_diagnostic,
    BomHandling, InvalidSequenceStrategy, Str, TextDecodeOptions, TextEncodeOptions,
    UnicodeErrorKind,
};

#[test]
fn decode_stream_strips_bom_by_default() {
    let data = b"\xEF\xBB\xBFHello Reml!".to_vec();
    let mut reader = Cursor::new(data);
    let text = decode_stream(&mut reader, TextDecodeOptions::default()).expect("decode");
    assert_eq!(text.as_str(), "Hello Reml!");
}

#[test]
fn decode_stream_requires_bom_when_requested() {
    let mut reader = Cursor::new(b"abc".to_vec());
    let err = decode_stream(
        &mut reader,
        TextDecodeOptions::default().with_bom_handling(BomHandling::Require),
    )
    .expect_err("missing BOM should fail");
    assert_eq!(err.kind(), UnicodeErrorKind::DecodeFailure);
}

#[test]
fn decode_stream_allows_replacement_strategy() {
    let bytes = vec![0x66, 0x6f, 0xff, 0x6f];
    let mut reader = Cursor::new(bytes);
    let options = TextDecodeOptions::default()
        .with_invalid_sequence(InvalidSequenceStrategy::Replace)
        .with_bom_handling(BomHandling::Ignore);
    let text = decode_stream(&mut reader, options).expect("decode with replacement");
    assert_eq!(text.as_str(), "fo\u{fffd}o");
}

#[test]
fn decode_stream_counts_split_bom_bytes_in_error_offset() {
    struct ShortReader<'a>(&'a [u8]);
    impl Read for ShortReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let length = buf.len().min(1);
            self.0.read(&mut buf[..length])
        }
    }

    for bytes in [
        b"\xef\xbb\xbfA\xe3\x81".as_slice(),
        b"\xef\xbb\xbfA\xe3\x81B",
    ] {
        let error = decode_stream(&mut ShortReader(bytes), TextDecodeOptions::default())
            .expect_err("invalid UTF-8");
        assert_eq!(error.kind(), UnicodeErrorKind::InvalidUtf8);
        assert_eq!(error.offset(), Some(4));

        let options =
            TextDecodeOptions::default().with_invalid_sequence(InvalidSequenceStrategy::Replace);
        let text = decode_stream(&mut ShortReader(bytes), options).expect("replacement");
        assert_eq!(text.as_str(), String::from_utf8_lossy(&bytes[3..]));
    }
}

#[test]
fn decode_stream_output_budget_counts_replacements_and_excludes_removed_bom() {
    let bytes = b"\xef\xbb\xbfA\xe3\x81";
    let replace = TextDecodeOptions::default()
        .with_invalid_sequence(InvalidSequenceStrategy::Replace)
        .with_max_output_bytes(4);
    let text =
        decode_stream(&mut Cursor::new(bytes), replace.clone()).expect("exact output budget");
    assert_eq!(text.as_str(), "A�");
    let limited = decode_stream(
        &mut Cursor::new(bytes),
        replace.clone().with_max_output_bytes(3),
    )
    .expect_err("replacement exceeds the remaining byte budget");
    assert_eq!(limited.kind(), UnicodeErrorKind::DecodeFailure);
    assert_eq!(limited.phase(), "io.decode.output_limit");

    let mut reader = Cursor::new(vec![b'x'; 1000]);
    let limited = decode_stream(&mut reader, replace.with_buffer_size(256))
        .expect_err("one read already exceeds the byte budget");
    assert_eq!(limited.phase(), "io.decode.output_limit");
    assert_eq!(reader.position(), 256);
}

#[test]
fn decode_stream_propagates_io_errors() {
    struct FailingReader;
    impl Read for FailingReader {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "boom",
            ))
        }
    }
    let mut reader = FailingReader;
    let err = decode_stream(&mut reader, TextDecodeOptions::default()).expect_err("should fail");
    assert_eq!(err.kind(), UnicodeErrorKind::DecodeFailure);
    assert_eq!(err.phase(), "io.decode.eof");
}

#[test]
fn encode_stream_writes_data_including_bom() {
    let mut writer = Cursor::new(Vec::new());
    let text = Str::from("Reml");
    encode_stream(
        &mut writer,
        text,
        TextEncodeOptions::default()
            .with_bom(true)
            .with_buffer_size(2),
    )
    .expect("encode");
    let buffer = writer.into_inner();
    assert_eq!(&buffer[..3], b"\xEF\xBB\xBF");
    assert_eq!(&buffer[3..], b"Reml");
}

#[test]
fn encode_stream_reports_write_failures() {
    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(std::io::ErrorKind::WriteZero, "boom"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = FailingWriter;
    let err = encode_stream(&mut writer, Str::from("data"), TextEncodeOptions::default())
        .expect_err("write failure");
    assert_eq!(err.kind(), UnicodeErrorKind::EncodeFailure);
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn text_encode_gate_output_path() -> PathBuf {
    repo_root().join(
        "reports/build-artifacts/stdlib-rebuild-pipeline/core-io-text-encode/runtime-fixture/output.txt",
    )
}

#[test]
fn text_encode_gate_writes_valid_fixture_output() {
    let output_path = text_encode_gate_output_path();
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).expect("gate output directory should be creatable");
    }
    if output_path.exists() {
        fs::remove_file(&output_path).expect("existing gate output should be removable");
    }

    let mut output = fs::File::create(&output_path).expect("gate output file should be creatable");
    encode_stream(&mut output, Str::from("Reml"), TextEncodeOptions::default())
        .expect("encode gate should succeed");

    let contents = fs::read_to_string(&output_path).expect("gate output should be readable");
    assert_eq!(contents, "Reml");
}

#[test]
fn decode_stream_handles_chunk_boundaries() {
    let data = "あいうえお".as_bytes().to_vec();
    let mut reader = Cursor::new(data);
    let options = TextDecodeOptions::default().with_buffer_size(2);
    let text = decode_stream(&mut reader, options).expect("decode");
    assert_eq!(text.as_str(), "あいうえお");
}

#[test]
fn decode_stream_records_effects() {
    take_text_effects_snapshot();
    let mut reader = Cursor::new(b"chunked".to_vec());
    let options = TextDecodeOptions::default().with_buffer_size(3);
    let text = decode_stream(&mut reader, options).expect("decode");
    assert_eq!(text.as_str(), "chunked");
    let effects = take_text_effects_snapshot();
    assert!(effects.io, "io effect should be recorded");
    assert!(effects.mem, "mem effect should be recorded");
    assert!(!effects.unicode, "unicode effect should be absent");
    assert_eq!(effects.mem_bytes, 7);
}

#[test]
fn decode_stream_replacement_marks_unicode_effect() {
    take_text_effects_snapshot();
    let bytes = vec![0xe3, 0x81, 0x82, 0xff, 0xe3, 0x81, 0x84];
    let mut reader = Cursor::new(bytes);
    let options = TextDecodeOptions::default()
        .with_invalid_sequence(InvalidSequenceStrategy::Replace)
        .with_buffer_size(4);
    let text = decode_stream(&mut reader, options).expect("decode with replace");
    assert_eq!(text.as_str(), "あ�い");
    let effects = take_text_effects_snapshot();
    assert!(effects.unicode, "unicode effect should be recorded");
}

#[test]
fn decode_stream_error_can_be_converted_to_diagnostic() {
    struct FailingReader;
    impl Read for FailingReader {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "decode failed",
            ))
        }
    }

    let mut reader = FailingReader;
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

    let diag = unicode_result_to_diagnostic(
        decode_stream(&mut reader, TextDecodeOptions::default()).map(|_| ()),
        span,
        "lex",
    )
    .expect_err("decode failure should become diagnostic");
    #[cfg(feature = "metrics")]
    {
        assert_eq!(diag.domain, Some(DiagnosticDomain::Parser));
        assert_eq!(diag.code.as_deref(), Some("U1099"));
    }
    #[cfg(not(feature = "metrics"))]
    {
        assert_eq!(diag.domain, "parser");
        assert_eq!(diag.code, "U1099");
    }
}

#[test]
fn text_options_rejects_oversized_limits_before_io_bom_or_flush() {
    #[derive(Default)]
    struct ObservedIo {
        reads: usize,
        writes: usize,
        flushes: usize,
    }
    impl Read for ObservedIo {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            Ok(0)
        }
    }
    impl Write for ObservedIo {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.writes += 1;
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.flushes += 1;
            Ok(())
        }
    }
    for size in [1024 * 1024 + 1, usize::MAX] {
        let mut io = ObservedIo::default();
        let err = decode_stream(&mut io, TextDecodeOptions::default().with_buffer_size(size))
            .expect_err("上限超過を確保やreadの前に拒否する");
        assert_eq!(err.kind(), UnicodeErrorKind::DecodeFailure);
        assert_eq!(err.phase(), "io.decode");
        let source = err.source().expect("InvalidInputの原因を保持する");
        assert_eq!(source.kind(), reml_runtime::io::IoErrorKind::InvalidInput);
        for text in ["", "data"] {
            for bom in [false, true] {
                let err = encode_stream(
                    &mut io,
                    Str::from(text),
                    TextEncodeOptions::default()
                        .with_buffer_size(size)
                        .with_bom(bom),
                )
                .expect_err("空textでもBOM/write/flush前に拒否する");
                assert_eq!(err.kind(), UnicodeErrorKind::EncodeFailure);
                assert_eq!(err.phase(), "io.encode");
                let source = err.source().expect("InvalidInputの原因を保持する");
                assert_eq!(source.kind(), reml_runtime::io::IoErrorKind::InvalidInput);
            }
        }
        assert_eq!((io.reads, io.writes, io.flushes), (0, 0, 0));
    }
}

#[test]
fn text_options_preserves_content_at_corrected_minimum_and_maximum_limits() {
    let input = "あ🙂Reml".repeat(100);
    for size in [0, 1, 255, 256, 1024 * 1024] {
        let mut reader = Cursor::new(input.as_bytes());
        let text = decode_stream(
            &mut reader,
            TextDecodeOptions::default().with_buffer_size(size),
        )
        .expect("0から1 MiBの入力は許可する");
        assert_eq!(text.as_str(), input);
        let mut writer = Cursor::new(Vec::new());
        encode_stream(
            &mut writer,
            Str::from(input.as_str()),
            TextEncodeOptions::default()
                .with_buffer_size(size)
                .with_bom(true),
        )
        .expect("境界値でもBOMと本文を維持する");
        assert_eq!(&writer.get_ref()[..3], b"\xEF\xBB\xBF");
        assert_eq!(&writer.get_ref()[3..], input.as_bytes());
    }
}
