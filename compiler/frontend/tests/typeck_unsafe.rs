use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{SourceModuleInput, TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn expression_and_block_have_the_same_effect_and_preserve_the_call_contract() {
    let report = check(
        r#"
unsafe fn mark(x: i32) -> i32 = x
fn apply(f: unsafe fn(i32) -> i32, value: i32) -> i32 = unsafe f(value)
fn prefix(value: i32) -> i32 = unsafe mark(value) + 1
fn block(value: i32) -> i32 = (unsafe { mark(value) }) + 1
fn through_alias(value: i32) -> i32 {
  let call = mark
  apply(call, value)
}
fn pipes(value: i32) -> i32 = unsafe (mark() <| value)
fn wrapper(value: i32) -> i32 = prefix(value)
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for name in ["prefix", "block", "wrapper"] {
        let function = report
            .mir
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap();
        assert!(!function.is_unsafe);
        assert!(function
            .call_effects
            .as_ref()
            .unwrap()
            .effects
            .iter()
            .any(|effect| effect == "unsafe"));
    }
}

#[test]
fn unsafe_calls_cannot_escape_contract_checks() {
    for (body, code) in [
        ("fn probe() -> i32 = mark()", "effects.unsafe.call_required"),
        (
            "unsafe fn probe() -> i32 = mark()",
            "effects.unsafe.call_required",
        ),
        (
            "fn probe() -> i32 { let invoke = mark; invoke() }",
            "effects.unsafe.call_required",
        ),
        (
            "fn probe(f: unsafe fn() -> i32) -> i32 = f()",
            "effects.unsafe.call_required",
        ),
        (
            "fn probe() -> i32 = unsafe { let deferred = () => { mark() }; deferred() }",
            "effects.unsafe.call_required",
        ),
        ("fn probe() -> fn() -> i32 = mark", "type.mismatch"),
        (
            "fn invoke(f: fn() -> i32) -> i32 = f()\nfn probe() -> i32 = invoke(mark)",
            "type.mismatch",
        ),
        (
            "fn probe(value: bool) -> i32 { let invoke = if value { mark } else { mark }; invoke() }",
            "effects.unsafe.call_required",
        ),
    ] {
        let report = check(&format!("unsafe fn mark() -> i32 = 42\n{body}"));
        assert!(
            report.violations.iter().any(|entry| entry.code == code),
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn backward_pipe_requires_an_explicit_unsafe_scope() {
    let source = "fn probe(input: i32) -> i32 = unsafe f() <| input";
    let parsed = ParserDriver::parse(source);
    assert!(!parsed.diagnostics.is_empty(), "{parsed:?}");
}

#[test]
fn generic_trait_dispatch_keeps_the_declared_unsafe_contract() {
    let report = check(
        "trait Mark { unsafe fn mark(self: Self) -> i32; }\n\
         fn rejected<T: Mark>(value: T) -> i32 = value.mark()\n\
         fn accepted<T: Mark>(value: T) -> i32 = unsafe value.mark()",
    );
    let codes: Vec<_> = report.violations.iter().map(|entry| entry.code).collect();
    assert_eq!(
        codes,
        ["effects.unsafe.call_required"],
        "{:?}",
        report.violations
    );
}

#[test]
fn generic_trait_dispatch_checks_callable_arguments_and_results() {
    let report = check(
        "trait Callback {\n\
           fn apply(self: Self, f: fn() -> i32) -> i32;\n\
           fn getter(self: Self) -> unsafe fn() -> i32;\n\
         }\n\
         unsafe fn mark() -> i32 = 42\n\
         fn pass<T: Callback>(value: T) -> i32 = value.apply(mark)\n\
         fn call<T: Callback>(value: T) -> i32 { let f = value.getter(); f() }",
    );
    for code in ["type.mismatch", "effects.unsafe.call_required"] {
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn imported_unsafe_functions_keep_their_caller_contract() {
    let provider = ParserDriver::parse("module sample.provider\npub unsafe fn mark() -> i32 = 42");
    let consumer = ParserDriver::parse(
        "module sample.consumer\nuse package.sample.provider.mark\n\
         fn rejected() -> i32 { let run = mark; run() }\n\
         fn accepted() -> i32 = unsafe mark()",
    );
    assert!(
        provider.diagnostics.is_empty(),
        "{:?}",
        provider.diagnostics
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let modules = [
        SourceModuleInput {
            module_path: "sample.provider",
            module: provider.value.as_ref().unwrap(),
            source: None,
        },
        SourceModuleInput {
            module_path: "sample.consumer",
            module: consumer.value.as_ref().unwrap(),
            source: None,
        },
    ];
    let report = TypecheckDriver::infer_source_modules(&modules, 1, &TypecheckConfig::default())
        .expect("公開関数を別モジュールから読み込む");
    let codes: Vec<_> = report.violations.iter().map(|entry| entry.code).collect();
    assert_eq!(
        codes,
        ["effects.unsafe.call_required"],
        "{:?}",
        report.violations
    );
}

#[test]
fn numeric_literals_take_the_expected_type_through_a_block() {
    let report = check(
        r#"
fn last() -> i32 = unsafe { let y = 1; 0 }
fn branch(a: i32, b: bool) -> i32 = unsafe { if b { a } else { -1 } }
fn early(b: bool) -> i32 = unsafe { if b { return 5 }; 0 }
fn nested() -> f32 = unsafe { { 2.5 } }
fn sum() -> u8 = unsafe { 7 + 8 }
fn local() -> i64 = { let x: i64 = unsafe { 9 }; x }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for (source, code) in [
        (
            "fn wide() -> u8 = unsafe { 256 }",
            "language.literal.integer_out_of_range",
        ),
        ("fn other(v: int) -> i32 = unsafe { v }", "type.mismatch"),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|entry| entry.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}
