use super::super::ast::{ExprKind, Propagation};
use super::super::ParserDriver;
use super::*;

fn codes(source: &str) -> Vec<String> {
    ParserDriver::parse(source)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.clone().unwrap_or_default())
        .collect()
}

/// `scope` は `s` か `s:名前`、`race` は `r枝の数` として、外側から順に集める。
fn shapes(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    let mut found = Vec::new();
    for function in &parsed.value.expect("AST").functions {
        walk(&function.body, false, &mut |expr, _| match &expr.kind {
            ExprKind::Scope { name: None, .. } => found.push("s".to_string()),
            ExprKind::Scope {
                name: Some(name), ..
            } => found.push(format!("s:{}", name.name)),
            ExprKind::Race { arms } => found.push(format!("r{}", arms.len())),
            _ => {}
        });
    }
    found
}

#[test]
fn scope_and_race_parse_as_expressions() {
    for (source, expected) in [
        ("fn f() -> int = scope { join spawn g() }", vec!["s"]),
        ("fn f() { scope jobs { jobs.cancel() } }", vec!["s:jobs"]),
        (
            "fn f() -> int = 1 + scope { 2 } * race { | 3 }",
            vec!["s", "r1"],
        ),
        (
            "fn f() -> int = race { | a() | b() -> 2 | let x = c() -> x }",
            vec!["r3"],
        ),
        (
            "fn f() -> int = race {\n  | race { | a() | b() } -> 1\n  | c()\n}",
            vec!["r2", "r2"],
        ),
        (
            "fn f() = if c then scope { 0 } else scope { 1 }",
            vec!["s", "s"],
        ),
        (
            "fn f() = match x with | 1 -> scope { 0 } | _ -> race { | a() }",
            vec!["s", "r1"],
        ),
        (
            "fn f() {\n  let y = match x { | _ -> 1 } |> g\n  scope { 0 }\n}",
            vec!["s"],
        ),
        ("fn f() { \"{scope { 1 }}\" }", vec!["s"]),
    ] {
        assert_eq!(shapes(source), expected, "{source}");
    }
}

#[test]
fn headers_read_scope_and_race_as_names() {
    for body in [
        "if scope { 0 } else { 1 }",
        "if a && scope { 0 } else { 1 }",
        "if let Some(y) = scope { y } else { 0 }",
        "while race { race = false }",
        "match scope { | 3 -> 0 | _ -> 1 }",
        "match race with | 3 -> 0 | _ -> 1",
        "for x in scope { g(x) }",
        "scope(1) + race(2)",
        "r.scope + r.race",
        "let r = { scope: 1, race: 2 }",
        "xs.map(scope => scope + 1)",
        "let s = scope\n  { s }",
    ] {
        assert!(
            shapes(&format!("fn f() {{\n  {body}\n}}")).is_empty(),
            "{body}"
        );
    }
    for body in ["if (scope { true }) { 0 }", "if g(scope { true }) { 0 }"] {
        assert_eq!(shapes(&format!("fn f() {{ {body} }}")), ["s"], "{body}");
    }
    assert!(!codes("fn f() { if scope { true } { 0 } else { 1 } }").is_empty());
}

#[test]
fn race_bars_separate_arms() {
    let source = "fn f() -> int = race { | (a | b) -> 1 | c -> (d | e) }";
    assert_eq!(shapes(source), ["r2"]);
    assert_eq!(shapes("fn f() -> int = race { | a | b }"), ["r2"]);
    for source in [
        "fn f() -> int = race { }",
        "fn f() -> int = race { a() }",
        "fn f() -> int = race { | let x = a() | b() }",
        "fn f() -> int = race { | a() -> 1 -> 2 }",
        "fn f() -> int = race { | a() -> match r with | 1 -> 1 | _ -> 2 }",
        "fn f() -> int = race { | race { | match r with | 1 -> 1 } }",
    ] {
        assert_eq!(codes(source), ["parser.syntax.expected_tokens"], "{source}");
    }
    for source in [
        "fn f() -> int = race { | a() -> match r { | 1 -> 1 | _ -> 2 } | b() }",
        "fn f() -> int = race { | a() -> (match r with | 1 -> 1 | _ -> 2) | b() }",
    ] {
        assert_eq!(shapes(source), ["r2"], "{source}");
    }
}

#[test]
fn try_spawn_propagates_the_spawned_task() {
    let module = ParserDriver::parse("fn f() { scope { try spawn g() } }")
        .value
        .expect("AST");
    let mut found = false;
    walk(&module.functions[0].body, false, &mut |expr, _| {
        if let ExprKind::Propagate { mode, expr } = &expr.kind {
            found = matches!(mode, Propagation::Explicit)
                && matches!(expr.kind, ExprKind::Spawn { .. });
        }
    });
    assert!(found);
}

#[test]
fn spawn_requires_a_scope_in_the_same_function() {
    for source in [
        "fn f() { scope { spawn g() } }",
        "fn f() { scope { if c { spawn g() } else { spawn h() } } }",
        "fn f() { scope { spawn { spawn g() } } }",
        "fn f() -> int = race { | { let t = spawn g(); join t } }",
        "fn f() { xs.map(x => scope { spawn g(x) }) }",
    ] {
        assert_eq!(codes(source), [""; 0], "{source}");
    }
    for source in [
        "fn f() { spawn g() }",
        "fn f() { scope { xs.map(x => spawn g(x)) } }",
        "fn f() { scope { defer spawn g() } }",
        "fn f() -> int = race { | a() -> { spawn g() } }",
    ] {
        assert_eq!(codes(source), ["language.spawn.outside_scope"], "{source}");
    }
}

#[test]
fn async_and_await_are_retired_but_usable_as_names() {
    let source = "async fn f() -> int = 1\nfn g() {\n  let a = async { 1 }\n  await f()\n}";
    assert_eq!(
        codes(source),
        [
            "language.async.retired",
            "language.async.retired",
            "language.await.retired"
        ]
    );
    let source = "fn f(r: R) { let async = 1; let await = async + 1; async(await) + r.async }";
    assert_eq!(codes(source), [""; 0]);
}
