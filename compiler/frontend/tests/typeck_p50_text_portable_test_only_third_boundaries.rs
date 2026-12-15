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
use std.text.char as TextChar
use std.text.doc as TextDoc

fn xid_continue(value: Char) -> Bool { TextChar.is_xid_continue(value) }
fn xid_start(value: Char) -> Bool { TextChar.is_xid_start(value) }
fn utf8_len(value: Char) -> Int { TextChar.utf8_len(value) }
fn char_at(text: Str, index: Int) -> Char { Text.char_at(text, index) }
fn display_width(text: Str) -> Int { Text.display_width(text) }
fn render_doc(source: Str) -> Str {
  match TextDoc.extract(source) with
  | Ok(page) -> {
      let _ = TextDoc.render_html(page)
      TextDoc.render_markdown(page)
    }
  | Err(_) -> "doc:error"
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.char.is_xid_continue",
        "std.text.char.is_xid_start",
        "std.text.char.utf8_len",
        "std.text.char_at",
        "std.text.display_width",
        "std.text.doc.extract",
        "std.text.doc.render_html",
        "std.text.doc.render_markdown",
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
fn third_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.char as TextChar
use std.text.doc as TextDoc
fn bad_char(value: Str) { let _ = TextChar.utf8_len(value) }
fn bad_index(text: Str) { let _ = Text.char_at(text, text) }
fn bad_doc(page: Str) { let _ = TextDoc.render_html(page) }
"#,
    );
    assert!(!report.is_success());
}
