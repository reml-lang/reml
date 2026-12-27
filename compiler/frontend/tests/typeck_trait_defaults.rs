use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn canonical_default_method_keeps_sibling_resolution_and_mir_body() {
    let parsed = ParserDriver::parse(
        r#"
trait Label<T> {
  fn base(value: T) -> i64;
  fn label(value: T) -> i64 { base(value) }
}
impl Label<i64> for i64 { fn base(value: i64) -> i64 = value }
fn main() -> i64 { Label.label(42) }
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
trait Label<T> { fn label(value: T) -> i64 { 1 } }
impl Label<i64> for i64 { fn label(value: i64) -> i64 = value }
fn main() -> i64 { Label.label(42) }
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
  const offset: i64 = 7;
  fn label(value: T) -> i64 { let offset = value; offset }
}
impl Label<i64> for i64 {}
fn main() -> i64 { Label.label(42) }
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
impl Identity<i64> for i64 {}
fn main() -> i64 { Identity.identity(42) }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_evaluates_to_42(&report);
}

#[test]
fn unknown_bounds_are_reported_where_they_are_declared() {
    let parsed = ParserDriver::parse(
        r#"
use package.names.Named
trait Label { fn label<V>(self, value: V) -> int where V: InTrait }
struct Pair { x: int }
impl<T> Label for List<T> where T: InImpl {
  fn label<V>(self, value: V) -> int where V: InMethod = 1
}
fn show<T>(value: T) -> int where T: Named, T: Debug, T: InFunction, T: Pair = 1
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    let mut unknown = report
        .violations
        .iter()
        .filter(|violation| violation.code == "typeclass.trait.unknown")
        .map(|violation| violation.message.split('`').nth(1).unwrap_or_default())
        .collect::<Vec<_>>();
    unknown.sort_unstable();
    // `Named` は取り込みの側の問題なので、ここでは報告しない。`Debug` は標準の関数が要求する。
    assert_eq!(
        unknown,
        ["InFunction", "InImpl", "InMethod", "InTrait", "Pair"]
    );
}
