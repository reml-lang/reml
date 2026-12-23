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

fn xid_continue(value: char) -> bool { TextChar.is_xid_continue(value) }
fn xid_start(value: char) -> bool { TextChar.is_xid_start(value) }
fn utf8_len(value: char) -> int { TextChar.utf8_len(value) }
fn char_at(text: string, index: int) -> char { Text.char_at(text, index) }
fn display_width(text: string) -> int { Text.display_width(text) }
fn render_doc(source: string) -> string {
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
fn bad_char(value: string) { let _ = TextChar.utf8_len(value) }
fn bad_index(text: string) { let _ = Text.char_at(text, text) }
fn bad_doc(page: string) { let _ = TextDoc.render_html(page) }
"#,
    );
    assert!(!report.is_success());
}
