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

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn stream_codecs_publish_io_effects_instead_of_accepting_pure_callers() {
    let source = r#"
use std.encode.json as JsonCodec
use std.encode.binary as BinaryCodec
use std.encode.csv as CsvCodec
fn json_read(reader: Reader, options: JsonDecodeOptions) -> Result<Int, DecodeError> { JsonCodec.read(reader, options) }
fn json_write(writer: Writer, options: JsonWriteOptions) -> Result<(), EncodeError> { JsonCodec.write(writer, 1, options) }
fn binary_read(reader: Reader, endian: Endian) -> Result<Int, DecodeError> { BinaryCodec.read(reader, endian) }
fn binary_write(writer: Writer, endian: Endian) -> Result<(), EncodeError> { BinaryCodec.write(writer, 1, endian) }
fn csv_read(reader: CsvReader) -> Result<Option<List<Str>>, CsvReadError> { CsvCodec.read_record(reader) }
fn csv_write(writer: Writer, row: Iter<Str>, options: CsvOptions) -> Result<(), EncodeError> { CsvCodec.write_record(writer, row, options) }
"#;
    let report = check(source);
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(report.mir.functions.len(), 6);
    for function in &report.mir.functions {
        let expected: &[&str] = if function.name == "csv_read" {
            &["mut", "io", "io.blocking"]
        } else {
            &["io"]
        };
        assert_eq!(function.effects, expected, "{}", function.name);
    }

    let pure = check(&source.replace("\nfn ", "\n@pure\nfn "));
    assert_eq!(codes(&pure), ["effects.purity.violated"; 6]);
    let control = check(
        "@pure\nfn parse_json(text: Str, limits: JsonLimits) -> Result<Json, DecodeError> { std.encode.json.parse(text, limits) }",
    );
    assert!(control.is_success(), "{:?}", control.violations);
}

#[test]
fn codec_defaults_apply_only_to_direct_calls() {
    let report = check(
        r#"
use std.encode.base64.{decode as decode_base64, encode as encode_base64}
use std.encode.hex as HexCodec
use std.encode.json as JsonCodec
fn decode(text: Str) -> Result<Bytes, DecodeError> { decode_base64(text: text) }
fn encode(bytes: Bytes) -> Str { encode_base64(bytes) }
fn hex(bytes: Bytes) -> Str { HexCodec.encode(bytes) }
fn json(text: Str) -> Result<Json, DecodeError> { JsonCodec.parse(text) }
fn fixed_arity() -> (Bytes, LetterCase) -> Str { HexCodec.encode }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);

    let report = check(
        "use std.encode.hex as HexCodec\nfn invalid(bytes: Bytes) -> Str { let encode = HexCodec.encode; encode(bytes) }",
    );
    assert_eq!(codes(&report), ["type.mismatch"]);
}

#[test]
fn schema_record_and_schema_have_the_same_type_identity() {
    let report = check(
        r#"
fn to_record<T>(value: Schema<T>) -> SchemaRecord<T> { value }
fn to_schema<T>(value: SchemaRecord<T>) -> Schema<T> { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn type_ref_rejects_raw_strings_and_record_literals() {
    for body in [r#""int""#, "{}"] {
        let source = format!("fn bad() -> TypeRef<Int> {{ {body} }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn type_ref_exposes_no_public_fields() {
    let report = check("fn bad<T>(value: TypeRef<T>) -> Str { value.name }");
    assert!(
        !report.violations.is_empty(),
        "opaque TypeRef projection must fail"
    );
    assert!(
        codes(&report).contains(&"language.scope.unresolved_ident"),
        "{:?}",
        report.violations
    );
}

#[test]
fn schema_record_and_type_ref_enforce_generic_arity() {
    for source in [
        "fn bad(value: SchemaRecord) -> Int { 0 }",
        "fn bad(value: SchemaRecord<Int, Str>) -> Int { 0 }",
        "fn bad(value: TypeRef) -> Int { 0 }",
        "fn bad(value: TypeRef<Int, Str>) -> Int { 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}
