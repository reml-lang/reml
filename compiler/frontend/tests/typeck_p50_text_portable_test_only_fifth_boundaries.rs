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
use std.text.pretty as Pretty

fn layout() -> string {
  let hard = Pretty.concat(Pretty.line(), Pretty.softline())
  let nested = Pretty.nest(2, hard)
  Pretty.render(Pretty.group(nested), 80)
}

fn from_cst(node: CstNode) -> Doc {
  Pretty.cst_doc(Pretty.cst_printer(), node)
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.pretty.concat",
        "std.text.pretty.cst_doc",
        "std.text.pretty.cst_printer",
        "std.text.pretty.group",
        "std.text.pretty.line",
        "std.text.pretty.nest",
        "std.text.pretty.render",
        "std.text.pretty.softline",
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
fn portable_pretty_printing_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text.pretty as Pretty
fn bad_concat(value: string) { let _ = Pretty.concat(value, value) }
fn bad_nest(doc: Doc) { let _ = Pretty.nest(doc, 2) }
fn bad_render(doc: Doc) { let _ = Pretty.render(80, doc) }
fn bad_cst(node: CstNode) { let _ = Pretty.cst_doc(node, Pretty.cst_printer()) }
"#,
    );
    assert!(!report.is_success());
}
