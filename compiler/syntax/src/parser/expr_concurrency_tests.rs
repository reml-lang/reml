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

/// 位置を除いた構文木。書き方だけが違う式を比べる。
fn tree_without_spans(source: &str) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.retain(|name, _| !name.contains("span"));
                fields.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    let mut tree = serde_json::to_value(parsed.value.expect("AST")).expect("JSON");
    strip(&mut tree);
    tree
}

#[test]
fn braceless_forms_match_the_braced_forms() {
    for (braceless, braced) in [
        ("race with | a() | b() -> 2", "race { | a() | b() -> 2 }"),
        (
            "race with\n  | let x = a() -> x\n  | (b | c)",
            "race { | let x = a() -> x | (b | c) }",
        ),
        ("1 + race with | a | b + 1", "1 + race { | a | b + 1 }"),
        ("scope do join spawn g()", "scope { join spawn g() }"),
        ("scope jobs do run(jobs)", "scope jobs { run(jobs) }"),
        ("scope do { g(); 1 }", "scope { g(); 1 }"),
        (
            "scope do for x in xs do spawn g(x)",
            "scope { for x in xs do spawn g(x) }",
        ),
        (
            "scope do match (spawn g(), spawn h()) with\n  | (a, b) -> join a",
            "scope { match (spawn g(), spawn h()) with\n  | (a, b) -> join a }",
        ),
        (
            "scope do race with | a | b",
            "scope { race { | a | b } }",
        ),
        (
            "race with | scope do a | scope s do b",
            "race { | scope { a } | scope s { b } }",
        ),
        (
            "if c then race with | a | b else scope do d",
            "if c then race { | a | b } else scope { d }",
        ),
        (
            "race with | if c then a else b | d",
            "race { | if c then a else b | d }",
        ),
        (
            "[for x in xs -> scope do g(x)]",
            "[for x in xs -> scope { g(x) }]",
        ),
        (
            "[for x in xs -> race with | x | y]",
            "[for x in xs -> race { | x | y }]",
        ),
        (
            "match a with\n  | 1 -> scope do match b with\n    | 1 -> 10\n    | _ -> 11\n  | _ -> 12",
            "match a with\n  | 1 -> scope { match b with\n    | 1 -> 10\n    | _ -> 11 }\n  | _ -> 12",
        ),
    ] {
        let tree = |body| tree_without_spans(&format!("fn f() = {body}\n"));
        assert_eq!(tree(braceless), tree(braced), "{braceless}");
    }
}

#[test]
fn bars_after_a_braceless_race_are_operators() {
    for (rest, expected) in [
        ("\n  let y = a | b\n  y", 1),
        ("; let y = a | b; y", 1),
        ("\n  g(a | b)\n  a | b", 2),
    ] {
        for arms in ["| p | q", "\n    | p\n    | q ->\n      r", "| p |\n q"] {
            let source = format!("fn f() {{\n  let x = race with {arms}{rest}\n}}");
            assert_eq!(shapes(&source), ["r2"], "{source}");
            let mut bars = 0;
            let module = ParserDriver::parse(&source).value.expect("AST");
            walk(&module.functions[0].body, false, &mut |expr, _| {
                if let ExprKind::Binary { operator, .. } = &expr.kind {
                    bars += usize::from(operator.symbol() == "|");
                }
            });
            assert_eq!(bars, expected, "{source}");
        }
    }
    let source = "fn f(c) = if c then race with | p | q else a | b";
    assert_eq!(shapes(source), ["r2"]);
    // 括弧の外の `|` は、枝の途中の行でも次の枝の始まり。
    assert_eq!(shapes("fn f() = race with\n  | p ->\n    q | r"), ["r2"]);
}

#[test]
fn braceless_forms_keep_scope_and_race_usable_as_names() {
    for body in [
        "match race with | 3 -> 0 | _ -> 1",
        "match race with\n  | 3 -> 0\n  | _ -> 1",
        "match x + race with | 3 -> 0 | _ -> 1",
        "while scope do g()",
        "for x in scope do g(x)",
        "let y = race | 1",
        "let y = race\n  with g(1) as z { z }",
    ] {
        assert!(
            shapes(&format!("fn f() {{\n  {body}\n}}")).is_empty(),
            "{body}"
        );
    }
    let source = "fn f(race) = handle race with handler h { return x { x } }";
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn braceless_races_cannot_nest_in_arms_without_parentheses() {
    for source in [
        "fn f() = race with | race with | a | b",
        "fn f() = race { | race with | a | b }",
        "fn f() = race with | a -> race with | b | c",
        "fn f() = race with | a -> match r with | 1 -> 1 | _ -> 2",
        "fn f() = match x with | 1 -> race with | a | b",
        "fn f() = match x { | 1 -> race with | a | b }",
        "fn f() =\n  match x with\n  | 1 -> race with\n    | a\n    | b\n  | None -> 3",
    ] {
        let found = codes(source);
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|code| code == "parser.syntax.expected_tokens"),
            "{source}\n{found:?}"
        );
    }
    for (source, expected) in [
        (
            "fn f() = race with | (race with | a | b) | race { | c }",
            vec!["r2", "r2", "r1"],
        ),
        (
            "fn f() = race with | a -> match r { | 1 -> 1 | _ -> 2 } | b",
            vec!["r2"],
        ),
        (
            "fn f() = match x with | 1 -> (race with | a | b) | _ -> 3",
            vec!["r2"],
        ),
        (
            "fn f() = match x with | 1 -> { race with | a | b } | _ -> 3",
            vec!["r2"],
        ),
        (
            "fn f() {\n  let y = match x with | 1 -> 2 | _ -> 3\n  race with | a | b\n}",
            vec!["r2"],
        ),
    ] {
        assert_eq!(shapes(source), expected, "{source}");
    }
    for source in [
        "fn f() = race with a() | b()",
        "fn f() = race with",
        "fn f() = scope do",
        "fn f() = race with | let x = a() | b()",
    ] {
        assert!(!codes(source).is_empty(), "{source}");
    }
}

#[test]
fn braceless_forms_own_their_spawns() {
    for source in [
        "fn f() = scope do spawn g()",
        "fn f() = race with | { let t = spawn g(); join t }",
    ] {
        assert_eq!(codes(source), [""; 0], "{source}");
    }
    assert_eq!(
        codes("fn f() = race with | a() -> { spawn g() }"),
        ["language.spawn.outside_scope"]
    );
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
