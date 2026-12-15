use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn canonical_default_method_keeps_sibling_resolution_and_mir_body() {
    let parsed = ParserDriver::parse(
        r#"
trait Label<T> {
  fn base(value: T) -> Int64;
  fn label(value: T) -> Int64 { base(value) }
}
impl Label<Int64> for Int64 { fn base(value: Int64) -> Int64 = value }
fn main() -> Int64 { Label.label(42) }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert!(report
        .mir
        .functions
        .iter()
        .any(|function| function.name == "impl__Int64__label"));
    assert_evaluates_to_42(&report);
}

#[test]
fn canonical_explicit_override_preserves_the_selected_body() {
    let parsed = ParserDriver::parse(
        r#"
trait Label<T> { fn label(value: T) -> Int64 { 1 } }
impl Label<Int64> for Int64 { fn label(value: Int64) -> Int64 = value }
fn main() -> Int64 { Label.label(42) }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let functions = report
        .mir
        .functions
        .iter()
        .filter(|function| function.name == "impl__Int64__label")
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), 1);
    assert_evaluates_to_42(&report);
}

fn assert_evaluates_to_42(report: &reml_frontend::typeck::TypecheckReport) {
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn canonical_default_keeps_local_shadowing_of_associated_const() {
    let parsed = ParserDriver::parse(
        r#"
trait Label<T> {
  const offset: Int64 = 7;
  fn label(value: T) -> Int64 { let offset = value; offset }
}
impl Label<Int64> for Int64 {}
fn main() -> Int64 { Label.label(42) }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_evaluates_to_42(&report);
}

#[test]
fn canonical_default_substitutes_self_without_changing_impl_identity() {
    let parsed = ParserDriver::parse(
        r#"
trait Identity<T> { fn identity(value: Self) -> Self { value } }
impl Identity<Int64> for Int64 {}
fn main() -> Int64 { Identity.identity(42) }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_evaluates_to_42(&report);
}
