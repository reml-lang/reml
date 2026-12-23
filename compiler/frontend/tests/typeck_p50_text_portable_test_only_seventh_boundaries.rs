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
use std.text.string as String
use std.text.template.filter_registry as FilterRegistry

type TemplateFilterRegistry = { token: int }

fn scalar(value: string) -> char { String.char_at(value, 1) }
fn scalar_len(value: string) -> int { String.char_len(value) }
fn repeated(value: string) -> string { String.repeat(value, 2) }
fn middle(value: string) -> string { String.slice_by_scalar(value, 1, 2) }
fn suffix(value: string) -> string { String.slice_from_scalar(value, 1) }
fn lower(value: string) -> string { String.to_lowercase(value) }
fn upper(value: string) -> string { String.to_uppercase(value) }
fn registry() -> TemplateFilterRegistry { FilterRegistry.empty() }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.string.char_at",
        "std.text.string.char_len",
        "std.text.string.repeat",
        "std.text.string.slice_by_scalar",
        "std.text.string.slice_from_scalar",
        "std.text.string.to_lowercase",
        "std.text.string.to_uppercase",
        "std.text.template.filter_registry.empty",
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
fn seventh_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text.string as String
fn bad_char_at(value: string) { let _ = String.char_at(value, "1") }
fn bad_char_len(value: int) { let _ = String.char_len(value) }
fn bad_repeat(value: string) { let _ = String.repeat(value, false) }
fn bad_slice(value: string) { let _ = String.slice_by_scalar(value, 0, "1") }
fn bad_case(value: int) { let _ = String.to_lowercase(value) }
"#,
    );
    assert!(!report.is_success());
}
