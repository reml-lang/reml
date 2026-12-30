//! `scope`、`spawn`、`join`、`race` の型と、`Task` を `scope` の外へ出さない規則の試験。
use super::*;

const PRELUDE: &str = "\
use std.concurrency.task as Task
use std.collections.list as List
use std.collections.iter as Iter
use std.collections.buffer as Buffer
fn num() -> int { 1 }
fn text() -> string { \"a\" }
fn load() -> Result<int, string> { Ok(1) }
fn load_other() -> Result<int, int> { Ok(1) }
fn maybe() -> Option<int> { Some(1) }
fn wait(t: Task<int>) -> int { join t }
fn use_int(f: (int) -> int) -> int { f(1) }
type Job = { task: Task<int>, name: string }
type Slot2 = { item: Option<Task<int>> }
type Tree = | Leaf(Task<int>) | Empty
";

fn codes(body: &str) -> BTreeSet<String> {
    let source = format!("{PRELUDE}{body}\n");
    let parsed = ParserDriver::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{body}\n{:?}", parsed.diagnostics);
    let config = TypecheckConfig::builder().experimental_effects(true).build();
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
    let violations = report.violations.iter().filter(|item| !item.is_warning());
    violations.map(|item| item.code.to_owned()).collect()
}

#[test]
fn accepts_tasks_used_inside_their_scope() {
    let cases = [
        ("join", r#"fn f() -> int { scope { let t = spawn num(); join t } }"#),
        ("join sum", r#"fn f() -> int = scope { let a = spawn num(); let b = spawn { let x = 2; x }; (join a) + (join b) }"#),
        ("try spawn", r#"fn f() -> Result<int, string> { scope { let a = try spawn load(); let b = try spawn load(); Ok((join a) + (join b)) } }"#),
        ("list", r#"fn f() -> int { scope { let ts = [spawn num(), spawn num()]; var s = 0; for t in ts { s = s + (join t) }; s } }"#),
        ("named cancel", r#"fn f() -> () { scope jobs { let _ = spawn num(); jobs.cancel() } }"#),
        ("nested join outer", r#"fn f() -> int { scope { let t = spawn num(); scope { join t } } }"#),
        ("spawn captures task", r#"fn f() -> int { scope { let t = spawn num(); let u = spawn { (join t) + 1 }; join u } }"#),
        ("helper", r#"fn f() -> int { scope { wait(spawn num()) } }"#),
        ("struct inside", r#"fn f() -> int { scope { let j = Job { task: spawn num(), name: "a" }; join j.task } }"#),
        ("race", r#"fn f() -> int { race { | num() | 2 } }"#),
        ("race pattern", r#"fn f() -> string { race { | let n = num() -> "n" | let s = text() -> s | num() -> "z" } }"#),
        ("race try in arm", r#"fn f() -> Result<int, string> { race { | { let x = try load(); Ok(x) } | load() } }"#),
        ("race right try", r#"fn f() -> Result<int, string> { race { | let r = load() -> Ok(try r) | num() -> Err("late") } }"#),
        ("return int in scope", r#"fn f() -> int { scope { let t = spawn num(); return join t } }"#),
        ("try in body", r#"fn f() -> Result<int, string> { scope { let t = spawn num(); let x = try load(); Ok((join t) + x) } }"#),
        ("infer return", r#"fn f() { scope { let t = try spawn load(); Ok(join t) } }"#),
        ("lambda own scope", r#"fn f() -> int { use_int(x => scope { let t = spawn num(); (join t) + x }) }"#),
        ("buffer inside", r#"fn f() -> int { scope { let b: Buffer<Task<int>> = Buffer.new([]); b.push(spawn num()); 1 } }"#),
        ("generic", r#"fn g<T>(x: T) -> T { x }
fn f() -> int { scope { let t = g(spawn num()); join t } }"#),
        ("loop break inside", r#"fn f() -> int { scope { let t = loop { break spawn num() }; join t } }"#),
        ("shadow", r#"fn f() -> int { let t = None; scope { var t: Option<Task<int>> = None; t = Some(spawn num()); 1 } }"#),
        ("mixed try", r#"fn f() -> Result<int, string> { scope { let a = spawn load(); let x = try join a; Ok(x) } }"#),
        ("try spawn in task own scope", r#"fn f() -> int { scope { let a = spawn { scope { let b = try spawn load(); Ok(join b) } }; 1 } }"#),
        ("expected", r#"trait Dec { fn dec(s: string) -> Result<Self, string> }
fn decode<T>(s: string) -> Result<T, string> where T: Dec { T.dec(s) }
impl Dec for int { fn dec(s: string) -> Result<int, string> { Ok(1) } }
fn f() -> Result<int, string> { scope { let a: Task<int> = try spawn decode("a"); Ok(join a) } }"#),
        ("unit scope loop", r#"fn f() -> () { for i in [1, 2] { scope { let _ = spawn num() } } }"#),
        ("lazy iter consumed", r#"fn f() -> int { scope { let xs = List.iter(List.singleton(spawn num())) |> Iter.map(t => join t) |> List.from_iter; 1 } }"#),
        ("race try spawn in arm", r#"fn f() -> Result<int, string> { race { | { let a = try spawn load(); Ok(join a) } | load() } }"#),
        ("race task from outside", r#"fn f() -> int { scope { let t = spawn num(); race { | join t | num() } } }"#),
        ("outer fn param", r#"fn f(g: (int) -> int) -> int { scope { let t = spawn g(1); join t } }"#),
        ("generic scope", r#"fn f<T>(g: () -> T) -> T { scope { join (spawn g()) } }"#),
        ("try alias", r#"type R = Result<int, string>
fn lr() -> R { Ok(1) }
fn f() -> R { scope { let a = try spawn lr(); Ok(join a) } }"#),
        ("try inside spawn", r#"fn f() -> int { scope { let a = spawn { let x = try load(); Ok(x + 1) }; match join a with | Ok(v) -> v | Err(_) -> 0 } }"#),
        ("tail break without value", r#"fn f() -> int { var n = 0; while n < 3 { scope { let t = spawn num(); n = n + (join t); break } }; n }"#),
        ("control write user sum", r#"type Cell = | Full(int) | Hole
fn put(o: &write Cell, t: int) -> () { *o = Full(t) }
fn f() -> int { var t: Cell = Hole; put(t, 1); 1 }"#),
    ];
    for (name, body) in cases {
        assert_eq!(codes(body), BTreeSet::new(), "{name}\n{body}");
    }
}

#[test]
fn rejects_wrong_types_and_escaping_tasks() {
    let cases = [
        ("join int", "type.mismatch", r#"fn f() -> int { scope { let t = spawn text(); join t } }"#),
        ("join nontask", "type.mismatch", r#"fn f() -> int { join 1 }"#),
        ("value", "language.task.escapes_scope", r#"fn f() -> int { let t = scope { spawn num() }; join t }"#),
        ("value return", "language.task.escapes_scope", r#"fn f() -> Task<int> { scope { let t = spawn num(); t } }"#),
        ("value option", "language.task.escapes_scope", r#"fn f() -> int { let t = scope { Some(spawn num()) }; 1 }"#),
        ("value struct", "language.task.escapes_scope", r#"fn f() -> int { let j = scope { Job { task: spawn num(), name: "a" } }; 1 }"#),
        ("value sum", "language.task.escapes_scope", r#"fn f() -> int { let j = scope { Leaf(spawn num()) }; 1 }"#),
        ("value lambda", "language.task.escapes_scope", r#"fn f() -> int { let g = scope { let t = spawn num(); () => join t }; g() }"#),
        ("value alias", "language.task.escapes_scope", r#"fn f() -> int { let j = scope { let s: Slot2 = { item: Some(spawn num()) }; s }; 1 }"#),
        ("assign", "language.task.escapes_scope", r#"fn f() -> int { var t: Option<Task<int>> = None; scope { t = Some(spawn num()); 1 } }"#),
        ("assign field", "language.task.escapes_scope", r#"fn f() -> int { var s: Slot2 = { item: None }; scope { s = { item: Some(spawn num()) }; 1 } }"#),
        ("return", "language.task.escapes_scope", r#"fn f() -> Option<Task<int>> { scope { let t = spawn num(); return Some(t) } }"#),
        ("break", "language.task.escapes_scope", r#"fn f() -> int { let t = loop { scope { break spawn num() } }; 1 }"#),
        ("lambda capture", "language.task.escapes_scope", r#"fn f() -> int { scope { let t = spawn num(); use_int(x => (join t) + x) } }"#),
        ("lambda capture param", "language.task.escapes_scope", r#"fn hide(t: Task<int>) -> (() -> int) { () => join t }"#),
        ("nested lambda", "language.task.escapes_scope", r#"fn f() -> int { scope { let t = spawn num(); let g = () => () => join t; 1 } }"#),
        ("buffer", "language.task.escapes_scope", r#"fn f() -> int { let b: Buffer<Task<int>> = Buffer.new([]); scope { b.push(spawn num()); 1 } }"#),
        ("buffer param", "language.task.escapes_scope", r#"fn f(b: Buffer<Task<int>>) -> int { scope { b.push(spawn num()); 1 } }"#),
        ("sink fn", "language.task.escapes_scope", r#"fn f(put: (Task<int>) -> ()) -> int { scope { put(spawn num()); 1 } }"#),
        ("generic sink", "language.task.escapes_scope", r#"fn mk<T>(b: Buffer<T>) -> ((T) -> ()) { x => b.push(x) }
fn f() -> int { let b: Buffer<Task<int>> = Buffer.new([]); let put = mk(b); scope { put(spawn num()); 1 } }"#),
        ("generic hold", "language.task.escapes_scope", r#"fn hold<T>(x: T) -> (() -> T) { () => x }
fn f() -> int { let g = scope { hold(spawn num()) }; join g() }"#),
        ("taskscope value", "language.task.escapes_scope", r#"fn f() -> int { let s = scope jobs { jobs }; 1 }"#),
        ("taskscope lambda", "language.task.escapes_scope", r#"fn f() -> int { let s = scope jobs { () => jobs.cancel() }; 1 }"#),
        ("nested scope inner assign", "language.task.escapes_scope", r#"fn f() -> int { scope { var t: Option<Task<int>> = None; scope { t = Some(spawn num()) }; 1 } }"#),
        ("race value", "language.task.escapes_scope", r#"fn f() -> int { let t = race { | spawn num() | spawn num() }; 1 }"#),
        ("race types", "type.mismatch", r#"fn f() -> int { race { | num() | text() } }"#),
        ("race refutable", "pattern.exhaustiveness.missing", r#"fn f() -> int { race { | let Some(x) = maybe() -> x | num() } }"#),
        ("race sink", "language.task.escapes_scope", r#"fn f() -> int { let b: Buffer<Task<int>> = Buffer.new([]); race { | { b.push(spawn num()); 1 } | num() } }"#),
        ("try spawn int", "language.spawn.try_requires_result", r#"fn f() -> Result<int, string> { scope { let a = try spawn num(); Ok(join a) } }"#),
        ("try spawn option", "language.spawn.try_requires_result", r#"fn f() -> Option<int> { scope { let a = try spawn maybe(); Some(join a) } }"#),
        ("try spawn error type", "type.propagate.error_type_incompatible", r#"fn f() -> Result<int, string> { scope { let a = try spawn load_other(); Ok(join a) } }"#),
        ("try spawn return int", "type.propagate.return_container_incompatible", r#"fn f() -> int { scope { let a = try spawn load(); join a } }"#),
        ("try spawn in task", "language.spawn.try_outside_scope", r#"fn f() -> int { scope { let a = spawn { let b = try spawn load(); Ok(join b) }; 1 } }"#),
        ("module", "language.task.escapes_scope", r#"let g: Option<Task<int>> = None"#),
        ("payload", "language.task.escapes_scope", r#"effect Keep : state {
  operation put : Task<int> -> ()
}
fn f() -> int !{state} { scope { perform Keep.put(spawn num()); 1 } }"#),
        ("error value", "language.task.escapes_scope", r#"fn bad() -> Result<int, Task<int>> { scope { let t = spawn num(); try Err(t); Ok(1) } }"#),
        ("outer var write in spawn", "typeck.lambda.capture_mut_unsupported", r#"fn f() -> int { scope { var n = 0; let t = spawn { n = 1; n }; join t } }"#),
        ("trait hole", "language.task.may_escape_scope", r#"trait Fin { fn fin(self) -> int }
impl Fin for Task<int> { fn fin(self) -> int { join self } }
fn hold<T>(x: T) -> (() -> int) where T: Fin { () => x.fin() }
fn f() -> int { let g = scope { hold(spawn num()) }; g() }"#),
        ("for shadow", "language.task.escapes_scope", r#"fn f() -> int { let b: Buffer<Task<int>> = Buffer.new([]); scope { for b in [1] { let _ = b }; b.push(spawn num()); 1 } }"#),
        ("generic hidden fn", "language.task.may_escape_scope", r#"fn hold<T>(x: T, g: (T) -> int) -> (() -> int) { () => g(x) }
fn f() -> int { let g = scope { hold(spawn num(), wait) }; g() }"#),
        ("lazy iter", "language.task.may_escape_scope", r#"fn f() -> int { let g = scope { List.iter(List.singleton(spawn num())) |> Iter.map(t => join t) }; 1 }"#),
        ("assign fn", "language.task.may_escape_scope", r#"fn hold<T>(x: T, g: (T) -> int) -> (() -> int) { () => g(x) }
fn f() -> int { var g: () -> int = () => 1; scope { g = hold(spawn num(), wait) }; g() }"#),
        ("race try spawn int arm", "type.propagate.return_container_incompatible", r#"fn f() -> int { race { | { let a = try spawn load(); join a } | num() } }"#),
        ("join in spawn mismatch", "type.mismatch", r#"fn f() -> Result<int, string> { scope { let a = spawn load(); Ok(join a) } }"#),
        ("unresolved work", "language.spawn.try_requires_result", r#"fn f<T>(x: T) -> Result<int, string> { scope { let a = try spawn x; Ok(1) } }"#),
        ("try inside spawn wrong", "type.propagate.return_container_incompatible", r#"fn f() -> Result<int, string> { scope { let a = spawn { (try load()) + 1 }; Ok(join a) } }"#),
        ("module var", "language.task.escapes_scope", r#"var g: Option<Task<int>> = None"#),
        ("write user sum task", "type.mismatch", r#"type Cell = | Full(Task<int>) | Hole
fn put(o: &write Cell, t: Task<int>) -> () { *o = Full(t) }
fn f() -> int { var t: Cell = Hole; scope { put(t, spawn num()) }; 1 }"#),
    ];
    for (name, expected, body) in cases {
        assert!(codes(body).contains(expected), "{name}: {:?}\n{body}", codes(body));
    }
}

/// 総称関数で `Task` を隠した関数を、外側の入れ物に入れる経路は検査できない。
/// `scope` はタスクの終わりを待つので、外で呼んでも動作中のタスクには触れない。
#[test]
fn hidden_task_in_an_outer_container_is_a_known_gap() {
    let body = r#"fn hold<T>(x: T, g: (T) -> int) -> (() -> int) { () => g(x) }
fn f(r: Buffer<() -> int>) -> () { scope { r.push(hold(spawn num(), wait)) } }"#;
    assert_eq!(codes(body), BTreeSet::new());
}

/// 借りた側が待つ間は、貸した側の関数も止まっている。ほかのタスクは借用を受け取れない。
#[test]
fn borrows_stay_valid_while_waiting_but_not_across_tasks() {
    for body in [
        "fn f(s: &Slot<int>) -> int { scope { let t = spawn num(); let n = join t; n + s.value } }",
        "fn f(s: &write Slot<int>) -> () { scope { let t = spawn num(); s.value = join t } }",
        "fn add(s: &write Slot<int>, n: int) -> () { s.value = n }
fn f() -> int { let s = Slot(1); scope { let t = spawn num(); add(s, join t) }; s.value }",
        "fn f(s: &Slot<int>) -> int { let n = race { | num() | 2 }; n + s.value }",
    ] {
        assert_eq!(codes(body), BTreeSet::new(), "{body}");
    }
    for body in [
        "fn f(s: &Slot<int>) -> int { scope { let t = spawn s.value; join t } }",
        "fn f(s: &write Slot<int>) -> int { scope { let t = spawn { s.value = 2; 1 }; join t } }",
        "fn f(s: &Slot<int>) -> int { race { | s.value | num() } }",
    ] {
        assert!(codes(body).contains("ownership.storage.borrow_escape"), "{:?}\n{body}", codes(body));
    }
}

/// 子は起動した側のハンドラを使えないので、処理されない操作が残る起動を断る。
#[test]
fn tasks_must_handle_their_own_operations() {
    const ASK: &str = "effect Ask : state {
  operation ask : int -> int
}
fn asked() -> int { perform Ask.ask(1) }
fn through() -> int { asked() + 1 }
fn own() -> int { handle asked() with handler Ask {
  operation ask(_, resume) { resume(1) }
  return value { value }
} }
effect Time : time {
  operation sleep : (Duration, Cancellation) -> Result<(), AsyncError>
}
fn nap(d: Duration, c: Cancellation) -> int { let _ = perform Time.sleep((d, c)); 1 }
";
    let unhandled = |body: &str| codes(&format!("{ASK}{body}")).contains("language.task.unhandled_effect");
    for body in [
        "fn f() -> int { scope { let t = spawn asked(); join t } }",
        "fn f() -> int { scope { let t = spawn { through() + 1 }; join t } }",
        "fn f() -> int { race { | asked() | 1 } }",
        "fn load_asked() -> Result<int, string> { Ok(asked()) }
fn f() -> Result<int, string> { scope { let t = try spawn load_asked(); Ok(join t) } }",
        "fn f() -> int { handle (scope { let t = spawn asked(); join t }) with handler Ask {
  operation ask(_, resume) { resume(1) }
  return value { value }
} }",
        "fn f() -> int { scope { let t = spawn { scope { let u = spawn asked(); join u } }; join t } }",
        "fn f() -> int { use_int(x => scope { let t = spawn asked(); join t }) }",
        "fn again(n: int) -> int { if n == 0 then asked() else again(n - 1) }
fn f() -> int { scope { let t = spawn again(3); join t } }",
        "fn f() -> int { scope { let t = spawn { handle 1 with handler Ask {
  operation ask(_, resume) { resume(asked()) }
  return value { value + asked() }
} }; join t } }",
    ] {
        assert!(unhandled(body), "{:?}\n{body}", codes(&format!("{ASK}{body}")));
    }
    for body in [
        "fn f() -> int { scope { let t = spawn own(); (join t) + asked() } }",
        "fn f() -> int { race { | own() | num() } }",
        "fn f(d: Duration, c: Cancellation) -> int { scope { let t = spawn nap(d, c); join t } }",
        "fn f(asked: int) -> int { scope { let t = spawn asked + 1; join t } }",
        "fn f() -> int { scope { let t = spawn { handle through() with handler Ask {
  operation ask(_, resume) { resume(1) }
  return value { value }
} }; join t } }",
    ] {
        assert!(!unhandled(body), "{:?}\n{body}", codes(&format!("{ASK}{body}")));
    }
}
