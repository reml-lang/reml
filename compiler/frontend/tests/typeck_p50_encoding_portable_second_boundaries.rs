use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn six_portable_encoding_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.encode.csv as Csv
use std.encode.hex as Hex
use std.encode.json as JsonCodec

fn write(writer: Writer, fields: Iter<string>, options: CsvOptions) -> Result<Unit, EncodeError> { Csv.write_record(writer, fields, options) }
fn hex_decode(text: string) -> Result<bytes, DecodeError> { Hex.decode(text) }
fn hex_encode(bytes: bytes, case: LetterCase) -> string { Hex.encode(bytes, case) }
fn json_decode<T>(text: string, options: JsonDecodeOptions) -> Result<T, DecodeError> { JsonCodec.decode(text, options) }
fn json_decoder<T>(options: JsonDecodeOptions) -> JsonDecoder<T> { JsonCodec.decoder(options) }
fn json_encode<T>(value: T, options: JsonWriteOptions) -> Result<string, EncodeError> { JsonCodec.encode(value, options) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn json_options_and_letter_case_keep_their_public_shapes() {
    let report = check(
        r#"
fn decode_options() -> JsonDecodeOptions {
  { max_input_bytes: 4096, max_depth: 32, reject_duplicate_keys: true }
}
fn write_options() -> JsonWriteOptions {
  { pretty: false, sort_keys: true, max_output_bytes: 4096 }
}
fn lower() -> LetterCase { LetterCase.Lower }
fn upper() -> LetterCase { LetterCase.Upper }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_json_encoding_apis_reject_incorrect_types() {
    for source in [
        "fn bad() -> LetterCase { LetterCase.Lower(0) }",
        "fn bad() -> JsonDecodeOptions { { max_input_bytes: 1, max_depth: 1 } }",
        "fn bad() -> JsonDecoder<Json> { { terminal: false } }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
