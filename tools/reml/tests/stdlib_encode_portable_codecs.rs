use std::process::Command;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn csv_distinguishes_clean_eof_recoverable_records_and_terminal_failures() {
    use std::fs;

    let workspace = tempfile::tempdir().expect("CSV検証用ディレクトリ");
    let files: [(&str, &[u8]); 7] = [
        ("normal.csv", b"\"multi\nline\",\"say\"\"hi\"\r\nlast,line"),
        ("empty.csv", b""),
        (
            "recover.csv",
            b"good,first\r\n\"has\"\"quote\xff\nsecond\",discard\r\nafter,ok",
        ),
        ("recover-final.csv", b"\xff,ok"),
        ("unclosed.csv", b"\"broken\nnext,row"),
        ("syntax.csv", b"\"ok\"x,y"),
        ("limits.csv", b"a,long"),
    ];
    for (name, contents) in files {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/reliability/io/csv_record_recovery.reml"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(workspace.path())
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "filesystem",
            fixture,
        ])
        .output()
        .expect("公開CSVの実行");
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn portable_encode_codecs_reach_darwin_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("portable encoding workspace");
    let source = temp.path().join("portable-encoding.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.PortableEncoding
use std.encode.base64 as Base64
use std.encode.binary as Binary
use std.encode.csv as Csv
use std.text as Text

fn decode(text: string, options: Base64Options) -> Result<bytes, DecodeError> { Base64.decode(text, options) }
fn binary_read(reader: Reader, endian: Endian) -> Result<int, DecodeError> { Binary.read(reader, endian) }
fn binary_write<T>(writer: Writer, value: T, endian: Endian) -> Result<Unit, EncodeError> { Binary.write(writer, value, endian) }
fn csv_reader(reader: Reader, options: CsvOptions) -> CsvReader { Csv.reader(reader, options) }
fn csv_next(reader: CsvReader) -> Result<Option<List<string>>, CsvReadError> { Csv.read_record(reader) }

fn main() -> int {
  let standard = { alphabet: "standard", padding: true, ignore_whitespace: false, max_decoded_bytes: 1024 }
  let url_safe = { alphabet: "url_safe", padding: true, ignore_whitespace: false, max_decoded_bytes: 1024 }
  let no_padding = { alphabet: "standard", padding: false, ignore_whitespace: false, max_decoded_bytes: 1024 }
  let encoded = Base64.encode(Text.utf8.encode("Reml"), standard)
  let encoded_url_safe = Base64.encode(Text.utf8.encode("~~~"), url_safe)
  let encoded_no_padding = Base64.encode(Text.utf8.encode("Reml"), no_padding)
  let _ = println(encoded)
  let _ = println(encoded_url_safe)
  let _ = println(encoded_no_padding)
  if encoded == "UmVtbA==" then
    if encoded_url_safe == "fn5-" then
      if encoded_no_padding == "UmVtbA" then 0 else 3
    else 2
  else 1
}
"#,
    )
    .expect("write portable encoding source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run portable encoding AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&aot.stdout).trim(),
        "UmVtbA==\nfn5-\nUmVtbA"
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            source.to_str().unwrap(),
        ])
        .output()
        .expect("reject portable encoding Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
