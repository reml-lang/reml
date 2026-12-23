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
fn eight_test_only_portable_text_values_have_exact_signatures() {
    let report = check(
        r#"
use std.text as Text
use std.text.builder as Builder
use std.text.bytes as TextBytes

fn append(left: string, right: string) -> string { Text.append(left, right) }
fn as_bytes(text: string) -> bytes { Text.utf8.encode(text) }
fn builder_new() -> TextBuilder { Builder.new() }
fn builder_push(builder: TextBuilder, text: string) -> Unit { Builder.push_str(builder, text) }
fn builder_finish(builder: TextBuilder) -> string { Builder.finish(builder) }
fn byte_len(text: string) -> int { Text.byte_len(text) }
fn decode(bytes: bytes) -> Result<string, UnicodeError> { std.text.utf8.decode(bytes) }
fn from_list(values: List<int>) -> Result<bytes, UnicodeError> { TextBytes.from_list(values) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.append",
        "std.text.utf8.encode",
        "std.text.builder.finish",
        "std.text.builder.new",
        "std.text.builder.push_str",
        "std.text.byte_len",
        "std.text.utf8.decode",
        "std.text.bytes.from_list",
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
fn first_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.builder as Builder
use std.text.bytes as TextBytes
fn bad_append(value: int) { let _ = Text.append(value, "x") }
fn bad_push(builder: TextBuilder, value: int) { let _ = Builder.push_str(builder, value) }
fn bad_decode(text: string) { let _ = std.text.utf8.decode(text) }
fn bad_from_list(values: List<string>) { let _ = TextBytes.from_list(values) }
"#,
    );
    assert!(!report.is_success());
}
