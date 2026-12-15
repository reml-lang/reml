//! Regression tests for type-checking diagnostics.
use super::*;

#[test]
fn external_call_names_and_fixed_positional_slots() {
    const DECLARATION: &str = "fn digits(tens x: int, ones y: int = x) -> int = x * 10 + y\n";
    let direct = typecheck_source(&format!(
        "{DECLARATION}fn main() -> int = digits(ones: 2, 4)"
    ));
    assert!(direct.violations.is_empty(), "{:?}", direct.violations);
    let duplicate = typecheck_source(&format!(
        "{DECLARATION}fn main() -> int = digits(1, tens: 2)"
    ));
    let violation = duplicate
        .violations
        .iter()
        .find(|violation| violation.code == "call.named_arg.duplicate")
        .unwrap_or_else(|| panic!("{:?}", duplicate.violations));
    assert!(violation.notes.iter().any(|note| note.span.is_some()));
    let indirect = typecheck_source(&format!(
        "{DECLARATION}fn main() -> int {{ let f = digits; f(tens: 4, ones: 2) }}"
    ));
    assert!(violation_codes(&indirect).contains("call.named_arg.indirect"));
}

#[test]
fn fn_lambda_checks_explicit_return_type_against_both_exit_forms() {
    for lambda in [
        "fn() -> bool = 42",
        "fn() -> bool { return 42 }",
        "|x: int| -> bool { x }",
    ] {
        let report = typecheck_source(&format!("fn main() -> int {{ let f = {lambda}; 0 }}"));
        assert!(
            violation_codes(&report).contains("type.mismatch"),
            "{lambda}: {:?}",
            report.violations
        );
    }
}

#[test]
fn backward_pipe_binds_the_last_slot_with_defaults_and_forward_pipe() {
    const DECLARATIONS: &str = concat!(
        "fn apply(value: int, step scale: int = 2, transform: fn(int) -> int) -> int = ",
        "transform(value) + scale\n",
        "fn add(value: int, amount: int) -> int = value + amount\n",
    );
    let report = typecheck_source(&format!(
        "{DECLARATIONS}fn main() -> int = 20 |> apply() <| fn(x: int) {{ x * 2 }} |> add(2)"
    ));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let duplicate = typecheck_source(&format!(
        "{DECLARATIONS}fn main() -> int = apply(20, transform: |x| x) <| fn(x: int) {{ x }}"
    ));
    assert!(violation_codes(&duplicate).contains("call.named_arg.duplicate"));
}

#[test]
fn receiver_calls_use_declaration_slots_and_trait_labels() {
    const DECLARATIONS: &str = r#"
trait Offset {
  fn offset(self, by amount: Int = 2) -> Int
  fn identity(self) -> Int
}
impl Offset for Int {
  fn offset(self, delta: Int) -> Int = self + delta
  fn identity(self) -> Int = self
}
type Scalable = new Int
fn adjustment_seed() -> Int = 2
impl Scalable {
  fn scale(self, by factor: Int, adjustment: Int = factor + adjustment_seed()) -> Int =
    factor + adjustment
}
"#;
    for (ty, body) in [
        ("Int", "value.offset(by: 2)"),
        ("Int", "value.offset()"),
        ("Int", "Offset.offset(value, by: 2)"),
        ("Int", "value.offset() <| 2"),
        ("Scalable", "value.scale(by: 2)"),
        ("Scalable", "value.scale(by: 2) <| 2"),
    ] {
        let source = format!("{DECLARATIONS}fn entry(value: {ty}) -> Int = {body}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{body}: {:?}",
            parsed.diagnostics
        );
        let report = typecheck_source(&source);
        assert!(
            report.violations.is_empty(),
            "{body}: {:?}",
            report.violations
        );
    }
    let bad_label = typecheck_source(&format!(
        "{DECLARATIONS}fn entry(value: Int) -> Int = value.offset(self: 2)"
    ));
    assert!(violation_codes(&bad_label).contains("call.named_arg.unknown"));
    let receiver_only = typecheck_source(&format!(
        "{DECLARATIONS}fn entry(value: Int) -> Int = value.identity() <| 2"
    ));
    assert!(violation_codes(&receiver_only).contains("call.backward_pipe.no_parameter"));
    let declaration_mismatch = DECLARATIONS.replace("self, delta:", "self, shift delta:");
    let report = typecheck_source(&declaration_mismatch);
    assert!(violation_codes(&report).contains("typeclass.impl.argument_label_mismatch"));
}

#[test]
fn trait_argument_default_uses_declaration_bindings() {
    let report = typecheck_source(
        r#"
fn seed() -> int = 2
trait Offset {
    fn offset(self, by step: int, adjustment: int = step + seed()) -> int
}
impl Offset for int {
    fn offset(self, delta: int, adjustment: int) -> int = self + delta + adjustment
}
fn main() -> int { let seed = fn() = 100; 20.offset(by: 10) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn backward_pipe_checks_the_arity_of_a_function_value() {
    for (parameters, call, code) in [
        ("", "f() <| 42", "call.backward_pipe.no_parameter"),
        ("x: Int", "f(1) <| 42", "call.named_arg.duplicate"),
        ("x: Int, y: Int", "f() <| 42", "type.mismatch"),
    ] {
        let report = typecheck_source(&format!(
            "fn main() -> Int {{ let f = fn({parameters}) = 42; {call} }}"
        ));
        assert!(
            violation_codes(&report).contains(code),
            "{call}: {:?}",
            report.violations
        );
    }
}

#[test]
fn must_use_warns_for_discarded_option_without_blocking_mir() {
    let report = typecheck_source(
        "fn main() -> Int {\n\
           Some(1)\n\
           0\n\
         }",
    );
    assert_eq!(
        violation_codes(&report),
        BTreeSet::from(["effects.contract.must_use"]),
        "violations={:?}",
        report.violations
    );
    assert_eq!(report.status, TypecheckStatus::Success);
    assert!(report.can_publish_mir());
}

#[test]
fn must_use_accepts_explicit_discard_binding_and_tail_return() {
    let report = typecheck_source(
        "fn explicit() -> Int {\n\
           let _ = Some(1)\n\
           0\n\
         }\n\
         fn tail() -> Option<Int> { Some(1) }",
    );
    assert!(
        !violation_codes(&report).contains("effects.contract.must_use"),
        "violations={:?}",
        report.violations
    );
}

#[test]
fn custom_type_and_function_must_use_contracts_are_preserved() {
    let report = typecheck_source(
        "@must_use\n\
         type Ticket\n\
         @must_use\n\
         fn issue() -> Int { 1 }\n\
         fn inspect(ticket: Ticket) -> Ticket { ticket }\n\
         fn main(ticket: Ticket) -> Int {\n\
           issue()\n\
           inspect(ticket)\n\
           0\n\
         }",
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "effects.contract.must_use")
            .count(),
        2,
        "violations={:?}",
        report.violations
    );
    assert_eq!(
        report.typed_module.must_use_types,
        vec!["Option", "Result", "Ticket"]
    );
    assert_eq!(report.typed_module.must_use_functions, vec!["issue"]);
}

#[test]
fn must_use_resolves_immutable_aliases_and_rejects_shadowed_origins() {
    let report = typecheck_source(
        "@must_use\n\
         fn compute() -> Int = 1\n\
         let global = compute\n\
         fn uses_global() -> Int { global(); 42 }\n\
         fn checked() -> Int {\n\
           let callback = compute\n\
           let invoke = callback\n\
           invoke()\n\
           let _ = callback()\n\
           42\n\
         }\n\
         fn shadowed(compute: fn() -> Int) -> Int { compute(); 42 }\n\
         fn changed() -> Int { var callback = compute; callback = || 7; callback(); 42 }\n\
         fn dynamic_value(action: fn() -> Option<Int>) -> Int { action(); 42 }",
    );
    let warnings = report
        .violations
        .iter()
        .filter(|violation| violation.code == "effects.contract.must_use")
        .collect::<Vec<_>>();
    assert_eq!(warnings.len(), 3, "{:?}", report.violations);
    assert_eq!(
        warnings
            .iter()
            .filter(|warning| warning.function.as_deref() == Some("compute"))
            .count(),
        2,
    );
    assert!(warnings.iter().any(|warning| warning.function.is_none()));
    assert!(report.can_publish_mir(), "{:?}", report.violations);
}

#[test]
fn must_await_takes_priority_over_must_use_for_same_discard() {
    let report = typecheck_source(
        "@must_await\n\
         @must_use\n\
         fn launch(task: Task<Int>) -> Task<Int> { task }\n\
         fn main(task: Task<Int>) -> Int {\n\
           launch(task)\n\
           0\n\
         }",
    );
    assert_eq!(
        violation_codes(&report),
        BTreeSet::from(["effects.contract.must_await"]),
        "violations={:?}",
        report.violations
    );
    assert!(report.can_publish_mir());
}

#[test]
fn production_profile_warns_on_expect_without_blocking_default_publication() {
    let module = ParserDriver::parse(
        "fn require_value(value: Option<Int>) -> Int { value.expect(\"required\") }",
    )
    .value
    .expect("AST");
    let config = TypecheckConfig::builder().production_lints(true).build();
    let report = TypecheckDriver::infer_module(Some(&module), &config);
    assert_eq!(
        violation_codes(&report),
        BTreeSet::from(["effects.lint.expect_in_release"]),
        "violations={:?}",
        report.violations
    );
    assert_eq!(report.status, TypecheckStatus::Success);
    assert!(report.can_publish_mir());
}
