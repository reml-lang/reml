use reml_api_ids::StdApiId;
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
fn portable_text_utf8_values_have_exact_signatures_and_std_api_ids() {
    let report = check(
        r#"
use std.text.utf8 as Utf8

fn decode_lossy(bytes: bytes) -> string { Utf8.decode_lossy(bytes) }
fn decoder(limits: DecodeLimits) -> Utf8Decoder { Utf8.decoder(limits) }
fn decoder_lossy(limits: DecodeLimits) -> Utf8Decoder { Utf8.decoder_lossy(limits) }
fn encode(text: string) -> bytes { Utf8.encode(text) }
fn feed(decoder: Utf8Decoder, bytes: bytes) -> Result<string, UnicodeError> { Utf8.feed(decoder, bytes) }
fn finish(decoder: Utf8Decoder) -> Result<string, UnicodeError> { Utf8.finish(decoder) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.utf8.decode_lossy",
        "std.text.utf8.decoder",
        "std.text.utf8.decoder_lossy",
        "std.text.utf8.encode",
        "std.text.utf8.feed",
        "std.text.utf8.finish",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path} に StdApiId が必要"
        );
    }
}

#[test]
fn third_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text.utf8 as Utf8
fn bad_decode(text: string) { let _ = Utf8.decode_lossy(text) }
fn bad_encode(bytes: bytes) { let _ = Utf8.encode(bytes) }
fn bad_feed(decoder: Utf8Decoder, text: string) { let _ = Utf8.feed(decoder, text) }
"#,
    );
    assert!(!report.is_success());
}
