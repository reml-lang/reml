//! Regression tests for safety checks.
use super::*;

#[test]
fn no_panic_rejects_expect_and_preserves_panic_effect() {
    let report = typecheck_source(
        "@no_panic\n\
         fn require_value(value: Option<int>) -> int {\n\
           value.expect(\"required\")\n\
         }",
    );
    assert!(
        violation_codes(&report).contains("effects.contract.no_panic"),
        "violations={:?}",
        report.violations
    );
    let function = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "require_value")
        .expect("typed function");
    assert_eq!(function.effects, vec!["panic"]);
    assert!(!report.can_publish_mir());
}

#[test]
fn explicit_effect_bound_checks_callbacks_invoked_by_standard_functions() {
    let report = typecheck_source(
        "fn log(value: int) -> int { println(\"called\"); value }\n\
         fn guarded() -> Option<int> !{} = Option.map(Some(1), log)",
    );
    assert!(violation_codes(&report).contains("effects.contract.mismatch"));
    assert!(!report.can_publish_mir());
}

#[test]
fn no_panic_rejects_explicit_panic_and_assert() {
    let report = typecheck_source(
        "@no_panic\n\
         fn stop() -> int { panic(\"stopped\") }\n\
         @no_panic\n\
         fn verify(flag: bool) -> () { assert(flag) }",
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "effects.contract.no_panic")
            .count(),
        2,
        "violations={:?}",
        report.violations
    );
    assert!(report
        .typed_module
        .functions
        .iter()
        .filter(|function| matches!(function.name.as_str(), "stop" | "verify"))
        .all(|function| function.effects == vec!["panic"]));
}

#[test]
fn assert_lowers_to_conditional_panic_mir() {
    let report = typecheck_source("fn verify(flag: bool) -> () { assert(flag) }");
    assert!(
        report.violations.is_empty(),
        "violations={:?}",
        report.violations
    );
    let function = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "verify")
        .expect("MIR function");
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, mir::MirExprKind::IfElse { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, mir::MirExprKind::Panic { .. })));
}

#[test]
fn no_panic_rejects_transitive_panic_effect() {
    let report = typecheck_source(
        "fn require_value(value: Option<int>) -> int { value.expect(\"required\") }\n\
         @no_panic\n\
         fn checked(value: Option<int>) -> int { require_value(value) }",
    );
    assert!(
        violation_codes(&report).contains("effects.contract.no_panic"),
        "violations={:?}",
        report.violations
    );
    let checked = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "checked")
        .expect("typed function");
    assert_eq!(checked.effects, vec!["panic"]);
}

#[test]
fn no_panic_fails_closed_through_dynamic_callee() {
    let report = typecheck_source(
        "fn invoke(f: fn() -> int) -> int { f() }\n\
         @no_panic\n\
         fn guarded(f: fn() -> int) -> int { invoke(f) }",
    );
    assert!(
        violation_codes(&report).contains("effects.contract.no_panic"),
        "violations={:?}",
        report.violations
    );
    assert!(report.violations.iter().any(|violation| {
        violation.code == "effects.contract.no_panic"
            && violation
                .notes
                .iter()
                .any(|note| note.message.contains("未解決callee"))
    }));
}

#[test]
fn safety_attributes_reject_their_declared_effect_rows() {
    for (attribute, effect, expected_code) in [
        ("no_panic", "panic", "effects.contract.no_panic"),
        ("async_free", "io_async", "effects.contract.async_free"),
        ("no_blocking", "io_blocking", "effects.contract.no_blocking"),
        ("no_timer", "io_timer", "effects.contract.no_timer"),
    ] {
        let source = format!("@{attribute}\nfn guarded() -> int !{{{effect}}} {{ 1 }}");
        let report = typecheck_source(&source);
        assert!(
            violation_codes(&report).contains(expected_code),
            "attribute={attribute}, violations={:?}",
            report.violations
        );
    }
}

#[test]
fn explicit_effect_bounds_limit_direct_and_transitive_effects() {
    for (annotation, body, expected) in [
        ("", "println(\"ready\"); fail()", Some(vec!["io", "panic"])),
        (
            "!{io, panic}",
            "println(\"ready\"); fail()",
            Some(vec!["io", "panic"]),
        ),
        (
            "!{io, panic}",
            "println(\"ready\"); 42",
            Some(vec!["io", "panic"]),
        ),
        ("!{}", "42", Some(vec![])),
        ("!{io}", "println(\"ready\"); panic(\"stop\")", None),
        ("!{io}", "println(\"ready\"); fail()", None),
        ("!{}", "println(\"ready\"); 42", None),
    ] {
        let source = format!(
            "fn fail() -> int = panic(\"stop\")\nfn guarded() -> int {annotation} {{ {body} }}"
        );
        let report = typecheck_source(&source);
        if let Some(expected) = expected {
            assert!(
                report.can_publish_mir(),
                "{source}: {:?}",
                report.violations
            );
            let guarded = report
                .typed_module
                .functions
                .iter()
                .find(|function| function.name == "guarded")
                .unwrap();
            assert_eq!(guarded.effects, expected, "{source}");
        } else {
            let violations = report
                .violations
                .iter()
                .filter(|violation| violation.code == "effects.contract.mismatch")
                .collect::<Vec<_>>();
            assert_eq!(violations.len(), 1, "{source}: {:?}", report.violations);
            let span = violations[0].span.unwrap();
            assert!(body.contains(&source[span.start as usize..span.end as usize]));
            assert!(!report.can_publish_mir(), "{source}");
        }
    }
}

#[test]
fn effect_bounds_distinguish_creating_and_invoking_local_functions() {
    let report = typecheck_source(
        "fn factory(stop: bool) -> fn() -> int !{} = () => if stop then panic(\"stop\") else 42\n\
         fn allowed() -> int !{panic} { let fail = () => panic(\"stop\"); let call = fail; call() }\n\
         fn harmless() -> int !{} { let answer = () => 42; answer() }",
    );
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_eq!(report.typed_module.functions[0].effects.len(), 0);

    let report = typecheck_source(
        "fn forbidden() -> int !{} { let fail = () => panic(\"stop\"); let call = fail; call() }",
    );
    assert!(violation_codes(&report).contains("effects.contract.mismatch"));
    assert!(!report.can_publish_mir());

    let report = typecheck_source("fn uncertain(f: fn() -> int) -> int !{} = f()");
    assert!(violation_codes(&report).contains("effects.contract.unproven"));
    assert!(!report.can_publish_mir());
}

#[test]
fn effect_bounds_follow_module_function_aliases() {
    let report = typecheck_source(
        "fn answer() -> int !{} = 42\n\
         let ready = answer\n\
         fn main() -> int !{} = ready()",
    );
    assert!(report.can_publish_mir(), "{:?}", report.violations);

    let report = typecheck_source(
        "fn invoke(callback: fn() -> int) -> int = callback()\n\
         let forwarded = invoke\n\
         fn main() -> int !{} = forwarded(() => 42)",
    );
    assert!(violation_codes(&report).contains("effects.contract.unproven"));
    assert!(!report.can_publish_mir());
}

#[test]
fn option_result_expect_schemes_carry_panic_effect() {
    let env = prelude_env();
    for name in ["Option.expect", "Result.expect"] {
        let binding = env.lookup(name).expect("expect binding");
        assert_eq!(
            binding.scheme.effects,
            BTreeSet::from(["panic".to_string()])
        );
    }
}
