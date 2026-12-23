use std::process::Command;

#[test]
fn portable_json_stream_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("portable JSON stream workspace");
    let source = temp.path().join("portable-json-stream.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.PortableJsonStream
use std.encode.json as JsonCodec

fn parse_json(text: string, limits: JsonLimits) -> Result<Json, DecodeError> { JsonCodec.parse(text, limits) }
fn new_encoder(options: JsonWriteOptions) -> JsonEncoder<Json> { JsonCodec.encoder(options) }
fn read_json<R: Reader>(reader: &write R, options: JsonDecodeOptions) -> Result<Json, DecodeError> !{io} { JsonCodec.read(reader, options) }
fn write_json<W: Writer>(writer: &write W, value: Json, options: JsonWriteOptions) -> Result<(), EncodeError> !{io} { JsonCodec.write(writer, value, options) }

fn main() -> int {
  let limits = { max_depth: 32, max_input_bytes: 4096 }
  let write_options = { pretty: false, sort_keys: true, max_output_bytes: 4096 }
  let _encoder = new_encoder(write_options)
  match parse_json("[2,1]", limits) with
  | Err(_) -> 2
  | Ok(value) -> match JsonCodec.encode(value, write_options) with
    | Err(_) -> 3
    | Ok(text) -> {
      let _ = println(text)
      match parse_json("[", limits) with
      | Ok(_) -> 4
      | Err(_) -> if text == "[2,1]" then 0 else 5
    }
}
"#,
    )
    .expect("write portable JSON stream source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run portable JSON stream AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&aot.stdout).trim(), "[2,1]");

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
        .expect("reject portable JSON stream Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
