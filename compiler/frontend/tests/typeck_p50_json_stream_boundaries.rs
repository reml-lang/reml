use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn succeeds(source: &str) -> bool {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default()).is_success()
}

#[test]
fn json_stream_exposes_four_values_and_two_types() {
    let source = r#"use std.encode.json as JsonCodec
fn encoder<T: JsonEncode>(options: JsonWriteOptions) -> JsonEncoder<T> { JsonCodec.encoder(options) }
fn parse_json(text: Text, limits: JsonLimits) -> Result<Json, DecodeError> { JsonCodec.parse(text, limits) }
fn read_json<T: JsonDecode, R: Reader>(reader: &write R, options: JsonDecodeOptions) -> Result<T, DecodeError> !{io} { JsonCodec.read(reader, options) }
fn write_json<T: JsonEncode, W: Writer>(writer: &write W, value: T, options: JsonWriteOptions) -> Result<(), EncodeError> !{io} { JsonCodec.write(writer, value, options) }
fn limits() -> JsonLimits { { max_depth = 32, max_input_bytes = 4096 } }
"#;
    assert!(succeeds(source));
}

#[test]
fn json_parse_returns_concrete_json() {
    let source = r#"use std.encode.json as JsonCodec
fn parse_json(text: Text, limits: JsonLimits) -> Result<Json, DecodeError> { JsonCodec.parse(text, limits) }
fn encoder_json(options: JsonWriteOptions) -> JsonEncoder<Json> { JsonCodec.encoder(options) }
"#;
    assert!(succeeds(source));
}

#[test]
fn json_stream_rejects_incorrect_types() {
    let source = r#"use std.encode.json as JsonCodec
fn bad(text: Text, limits: JsonLimits) -> Result<Text, DecodeError> { JsonCodec.parse(text, limits) }
"#;
    assert!(!succeeds(source));
}
