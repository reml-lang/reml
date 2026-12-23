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
use std.encode.base64 as Base64
use std.encode.binary as Binary
use std.encode.csv as Csv

fn decode(text: string, options: Base64Options) -> Result<bytes, DecodeError> { Base64.decode(text, options) }
fn encode(bytes: bytes, options: Base64Options) -> string { Base64.encode(bytes, options) }
fn read<T>(reader: Reader, endian: Endian) -> Result<T, DecodeError> { Binary.read(reader, endian) }
fn write<T>(writer: Writer, value: T, endian: Endian) -> Result<Unit, EncodeError> { Binary.write(writer, value, endian) }
fn csv_reader(reader: Reader, options: CsvOptions) -> CsvReader { Csv.reader(reader, options) }
fn next(reader: CsvReader) -> Result<Option<List<string>>, CsvReadError> { Csv.read_record(reader) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_encoding_options_and_endian_keep_their_public_shapes() {
    let report = check(
        r#"
fn base64_options() -> Base64Options {
  { alphabet: "url_safe", padding: false, ignore_whitespace: true, max_decoded_bytes: 4096 }
}
fn csv_options() -> CsvOptions {
  { delimiter: ";", quote: "\"", allow_crlf: true, max_record_bytes: 4096, max_field_bytes: 1024, max_fields: 32 }
}
fn big() -> Endian { Endian.Big }
fn little() -> Endian { Endian.Little }
fn decode_code(error: DecodeError) -> string { error.code }
fn encode_message(error: EncodeError) -> string { error.message }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_encoding_apis_reject_incorrect_types() {
    for source in [
        "fn bad() -> Endian { Endian.Big(0) }",
        "fn bad() -> Base64Options { { alphabet: \"standard\", padding: true } }",
        "fn bad() -> CsvReader { { cursor: 0 } }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
