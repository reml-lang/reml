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
use std.text.doc as TextDoc

fn basics(value: char, number: int, text: string, pattern: TextPattern) -> bool {
  let _ = Text.empty()
  let _ = Text.find(text, pattern)
  let _ = Text.from_char(value)
  let _ = Text.from_int(number)
  let _ = Text.len(text)
  Text.is_empty(text)
}

fn doctest(source: string) -> bool {
  match TextDoc.extract(source) with
  | Ok(page) -> match TextDoc.run_doctest(page) with
    | Ok(_) -> true
    | Err(_) -> false
  | Err(_) -> false
}

fn stats(text: string) -> bool {
  match Text.log_grapheme_stats(text) with
  | Ok(value) -> { let _ = value.grapheme_count; true }
  | Err(_) -> false
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.doc.run_doctest",
        "std.text.empty",
        "std.text.find",
        "std.text.from_char",
        "std.text.from_int",
        "std.text.is_empty",
        "std.text.len",
        "std.text.log_grapheme_stats",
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
fn fourth_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.doc as TextDoc
fn bad_char(value: string) { let _ = Text.from_char(value) }
fn bad_find(text: string) { let _ = Text.find(text, text) }
fn bad_doc(page: string) { let _ = TextDoc.run_doctest(page) }
fn bad_stats(value: int) { let _ = Text.log_grapheme_stats(value) }
"#,
    );
    assert!(!report.is_success());
}
