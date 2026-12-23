use std::process::Command;

#[test]
fn portable_encode_second_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("portable encoding second workspace");
    let source = temp.path().join("portable-encoding-second.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.PortableEncodingSecond
use std.encode.hex as Hex
use std.encode.json as JsonCodec
use std.text as Text

fn decode_json(text: string, options: JsonDecodeOptions) -> Result<Json, DecodeError> { JsonCodec.decode(text, options) }
fn encode_json(value: Json, options: JsonWriteOptions) -> Result<string, EncodeError> { JsonCodec.encode(value, options) }
fn new_decoder(options: JsonDecodeOptions) -> JsonDecoder<Json> { JsonCodec.decoder(options) }

fn main() -> int {
  let decode_options = { max_input_bytes: 4096, max_depth: 32, reject_duplicate_keys: true }
  let write_options = { pretty: false, sort_keys: true, max_output_bytes: 4096 }
  let _decoder = new_decoder(decode_options)
  let encoded_hex = Hex.encode(Text.utf8.encode("Reml"), LetterCase.Upper)
  let _ = println(encoded_hex)
  match decode_json("[2,1]", decode_options) with
  | Err(_) -> 2
  | Ok(value) -> match encode_json(value, write_options) with
    | Err(_) -> 3
    | Ok(encoded_json) -> {
      let _ = println(encoded_json)
      if encoded_hex == "52656D6C" then if encoded_json == "[2,1]" then 0 else 5 else 4
    }
}
"#,
    )
    .expect("write portable encoding second source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run portable encoding second AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&aot.stdout).trim(),
        "52656D6C\n[2,1]"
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
        .expect("reject portable encoding second Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable"),
        "{diagnostic}"
    );
}
