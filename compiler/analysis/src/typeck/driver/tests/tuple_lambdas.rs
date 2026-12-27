//! `=>` ラムダの引数を、期待される関数の引数の個数に合わせて読む規則を確かめる。
use super::*;

const DECLARATIONS: &str = "type Pair = fn((int, int)) -> int
fn on_pair(f: fn((int, int)) -> int) -> int = f((3, 4))
fn on_alias(f: Pair) -> int = f((3, 4))
fn on_two(f: fn(int, int) -> int) -> int = f(3, 4)
fn call<A, B>(value: A, f: fn(A) -> B) -> B = f(value)
fn add(a: int, b: int) -> int = a + b
";

fn codes(body: &str) -> Vec<String> {
    let report = typecheck_source(&format!("{DECLARATIONS}fn main() -> int {{ {body} }}"));
    violation_codes(&report)
        .iter()
        .map(|code| (*code).to_string())
        .collect()
}

#[test]
fn one_expected_parameter_untuples_arrow_parameters() {
    for body in [
        "on_pair((a, b) => a + b)",
        "on_alias((a, b) => a + b)",
        "on_pair((_, b) => b)",
        "call((3, 4), (a, b) => a + b)",
        "call(((1, 2), 3), ((a, _), c) => a + c)",
        "on_pair((a: int, b: int) -> int => a + b)",
        "on_pair((a: int, b) => a + b)",
        "on_alias((_, b: int) => b)",
        "call(((1, 2), 3), ((a, _), c: int) => a + c)",
        "call((3, 4), (a, b: int) => a + b)",
        "let f: Pair = (a, b) => a + b; f((3, 4))",
        "let f: Pair = if true then (a, b) => a + b else (a, b) => a - b; f((3, 4))",
    ] {
        assert!(codes(body).is_empty(), "{body}: {:?}", codes(body));
    }
}

#[test]
fn arrow_parameters_stay_separate_without_one_expected_parameter() {
    for body in [
        "on_two((a, b) => a + b)",
        "let f = (a, b) => a + b; f(3, 4)",
        "let f = (a, b) => a + b; on_two(f)",
    ] {
        assert!(codes(body).is_empty(), "{body}: {:?}", codes(body));
    }
    for body in [
        "let f = (a, b) => a + b; f((3, 4))",
        "let f = (a, b) => a + b; on_pair(f)",
        "on_two(((a, b)) => a + b)",
    ] {
        assert_eq!(codes(body), ["type.mismatch"], "{body}");
    }
}

#[test]
fn only_arrow_lambdas_are_untupled() {
    for body in ["on_pair(fn(a, b) = a + b)", "on_pair(add)"] {
        assert_eq!(codes(body), ["type.mismatch"], "{body}");
    }
}

#[test]
fn untupled_parameters_report_the_same_errors_as_a_tuple_pattern() {
    for (short, full) in [
        ("on_pair((a, b, c) => a)", "on_pair(((a, b, c)) => a)"),
        ("on_pair((a, a) => a)", "on_pair(((a, a)) => a)"),
        ("call(3, (a, b) => a + b)", "call(3, ((a, b)) => a + b)"),
        (
            "on_pair((a: string, b: int) => b)",
            "on_pair(((a, b): (string, int)) => b)",
        ),
        (
            "on_pair((a: string, b) => b)",
            "on_pair(((a, b): (string, int)) => b)",
        ),
        (
            "on_pair((a: Nope, b) => b)",
            "on_pair(((a, b): (Nope, int)) => b)",
        ),
        (
            "on_pair((a: int, b: int, c: int) => a)",
            "on_pair(((a, b, c): (int, int, int)) => a)",
        ),
    ] {
        assert!(!codes(short).is_empty(), "{short}");
        assert_eq!(codes(short), codes(full), "{short}");
    }
}

#[test]
fn lambda_mistakes_explain_the_intended_form() {
    let report =
        |body: &str| typecheck_source(&format!("{DECLARATIONS}fn main() -> int {{ {body} }}"));
    let hint = "二重の括弧で囲みます";
    for (body, hinted) in [
        ("let f = (a, b) => a + b; on_pair(f)", true),
        ("on_pair(add)", true),
        ("let f = (a, b, c) => a; on_pair(f)", false),
        ("let f = x => x; on_two(f)", false),
    ] {
        let report = report(body);
        assert_eq!(violation_codes(&report), ["type.mismatch"].into(), "{body}");
        assert_eq!(
            report.violations[0].message.contains(hint),
            hinted,
            "{body}"
        );
    }
    for (body, hinted) in [
        ("let x = 5; if x => 3 { 1 } else { 0 }", true),
        ("var x = 5; while x => 3 { x = 0 }; x", true),
        ("match 5 with | x when x => 3 -> 1 | _ -> 0", true),
        ("let x = 5; if x { 1 } else { 0 }", false),
    ] {
        let report = report(body);
        assert_eq!(violation_codes(&report), ["E7006"].into(), "{body}");
        let notes = &report.violations[0].notes;
        assert_eq!(
            notes.iter().any(|note| note.message.contains("`>=`")),
            hinted,
            "{body}"
        );
    }
}
