use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

/// 効果の上限に関する診断だけを返す。
fn codes(source: &str) -> Vec<&'static str> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}: {:?}",
        parsed.diagnostics
    );
    // 利用者定義の効果とハンドラは実験的な構文のため、有効にして検査する。
    let config = TypecheckConfig {
        experimental_effects: true,
        ..TypecheckConfig::default()
    };
    TypecheckDriver::infer_module(parsed.value.as_ref(), &config)
        .violations
        .iter()
        .map(|violation| violation.code)
        .filter(|code| matches!(*code, "effects.contract.mismatch" | "effects.contract.unproven"))
        .collect()
}

fn accepted(source: &str) {
    assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
}

fn exceeded(source: &str) {
    assert!(
        codes(source).contains(&"effects.contract.mismatch"),
        "{source}: {:?}",
        codes(source)
    );
}

const SAY: &str = "fn say() -> int !{io} { println(\"a\"); 1 }\n";
const LATER: &str = "async fn later() -> int !{io} { println(\"a\"); 1 }\n";

#[test]
fn allows_effects_within_the_bound() {
    accepted("fn f() -> int !{} = effect {} 1 + 2\n");
    accepted("fn f() -> int !{} { effect {} { var seen = 0; seen += 1; seen } }\n");
    accepted("fn f() -> int !{} { var n = 0; effect {write} { n += 1 }; n }\n");
    accepted(&format!("{SAY}fn f() -> int !{{io}} {{ effect {{io}} say() }}\n"));
}

#[test]
fn rejects_effects_above_the_bound() {
    exceeded(&format!("{SAY}fn f() -> int !{{io}} {{ effect {{}} say() }}\n"));
    // 推論で効果が決まる呼び先も同じ。
    exceeded("fn say() -> int { println(\"a\"); 1 }\nfn f() -> int { effect {} say() }\n");
    exceeded("fn f() -> int { let g = x => { println(\"a\"); x }; effect {} g(1) }\n");
    exceeded("fn f() -> int { let g = x => effect {} { println(\"a\"); x }; g(1) }\n");
    // 波括弧のない式は、右側の全体が対象。
    exceeded("fn f() -> int { effect {} 1 + { println(\"a\"); 2 } }\n");
    exceeded("let x: int = effect {} { println(\"a\"); 1 }\n");
}

#[test]
fn a_block_bound_ends_at_its_closing_brace() {
    accepted("fn say(n: int) -> int { println(\"a\"); n }\nfn f() -> int { effect {} { 1 } |> say }\n");
    exceeded("fn say(n: int) -> int { println(\"a\"); n }\nfn f() -> int { effect {} 1 |> say }\n");
}

#[test]
fn writes_are_judged_relative_to_the_bounded_range() {
    exceeded("fn f() -> int !{} { var n = 0; effect {} { n += 1 }; n }\n");
}

#[test]
fn creating_a_closure_or_future_does_not_run_it() {
    accepted("fn f() { let g = effect {} { x => { println(\"a\"); x } } }\n");
    accepted(&format!("{LATER}async fn f() -> int {{ let next = effect {{}} later(); await next }}\n"));
}

#[test]
fn awaiting_runs_the_future_inside_the_range() {
    exceeded(&format!("{LATER}async fn f() -> int {{ effect {{scheduler}} {{ await later() }} }}\n"));
    exceeded(&format!(
        "{LATER}async fn f() -> int {{ let next = later(); effect {{scheduler}} {{ await next }} }}\n"
    ));
    accepted(&format!(
        "{LATER}async fn f() -> int {{ effect {{scheduler, io}} {{ await later() }} }}\n"
    ));
}

#[test]
fn unknown_callees_are_not_assumed_to_be_within_the_bound() {
    let source = "fn f(g: fn(int) -> int) -> int { effect {} g(1) }\n";
    assert_eq!(codes(source), ["effects.contract.unproven"]);
}

#[test]
fn only_a_handler_inside_the_range_removes_an_operation() {
    let effect = "effect Counter : io {\n  operation next : Unit -> int\n}\n";
    let handler = "handler Counter {\n  operation next(resume) { resume(1) }\n  return value { value }\n}";
    accepted(&format!(
        "{effect}fn f() -> int {{ effect {{}} handle perform Counter.next(()) with\n{handler}\n}}\n"
    ));
    exceeded(&format!(
        "{effect}fn f() -> int {{ handle effect {{}} perform Counter.next(()) with\n{handler}\n}}\n"
    ));
}
