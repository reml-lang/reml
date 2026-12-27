use reml_frontend::parser::ParserDriver;
use reml_fmt::format_document_text;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn valid(source: &str) {
    let report = check(source);
    assert!(report.is_success(), "{source}\n{:?}", report.violations);
}

fn roundtrip(source: &str) {
    valid(source);
    let formatted = format_document_text(source);
    assert_eq!(formatted, format_document_text(&formatted));
    valid(&formatted);
}

const READ: &str = "fn read(n: int) -> Result<int, int> = Ok(n)\n";
const NEST: &str = "fn nested(n: int) -> Result<Result<int, int>, int> = Ok(Ok(n))\n";

#[test]
fn examples_and_format() {
    for source in [
        include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_pipe.reml"),
        include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_block.reml"),
        include_str!("../../../spec/control/cases/try/block-expanded.reml"),
        include_str!("../../../spec/control/cases/try/loop-result.reml"),
        include_str!("../../../spec/control/cases/try/related-check.reml"),
        include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_control.reml"),
    ] {
        roundtrip(source);
    }
}

#[test]
fn migration_guide() {
    let guide = include_str!("../../../docs/guides/tooling/try.md");
    let old = include_str!("../../../spec/control/cases/try/block-current.reml");
    let prefix = old.split_once("fn block()").unwrap().0;
    let cases = guide
        .split("```reml")
        .nth(2)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    roundtrip(&format!("{prefix}{cases}"));
}

#[test]
fn declarations_and_pipe() {
    roundtrip(&format!(
        r#"{READ}
fn pair() -> Result<(int, int), int> = Ok((20, 22))
fn add(n: int, extra: int) -> Result<int, int> = Ok(n + extra)
fn f() -> Result<int, int> {{
  try let (x, y): (int, int) = pair()
  try var count: int = x |> try read |> add(y)
  try let _ = read(count)
  count = try read(count)
  let ignored = {{ try let count = read(3); count }}
  Ok(count |> try read)
}}"#
    ));
}

#[test]
fn block_tail_and_boundaries() {
    for body in [
        "try { var n = read(1); n += read(20); n = read(42); n }",
        "try ({ let n = read(42); n })",
        "try { let n = try { read(42) }; n }",
        "try { let n = if true then read(1) else read(2); n }",
        "try { keep let a = nested(1); keep var b = try a; let c = b; c }",
        "try { let r = 42 |> try nested; let n = r; n }",
        "try { let r = try nested(42); let n = r; n }",
        "try { let r = match nested(1) with | Ok(a) -> a | Err(e) -> Err(e); r }",
        "try { let f = x => { let r = read(x); r }; f(42) }",
        "try { let _ = read(1); return Err(3) }",
        "try (if true then read(42) else read(0))",
        "try (match 42 with | n -> read(n))",
        "try { value: read(42) }.value",
        "(try { Ok({ value: 42 }) }).value",
    ] {
        valid(&format!(
            "{READ}{NEST}fn f() -> Result<int, int> = Ok({body})"
        ));
    }
}

#[test]
fn aliases_and_delayed_types() {
    for source in [
        "type alias Answer = Result<int, int>\nfn call() -> Answer = read(42)\nfn f() -> Result<int, int> = Ok(try { let n: int = call(); n })",
        "fn id<T>(x: T) -> Result<T, int> = Ok(try { let a = read(1); x })",
        "fn f() -> Option<int> = Some(try { let n = Some(42); n })",
        "fn f() -> Result<int, int> = Ok((try { Ok([42]) })[0])",
        "fn inc(n: int) -> int = n + 1\nfn f() -> Result<int, int> = Ok((try { Ok(inc) })(41))",
        "fn f() -> Result<(), int> = Ok(try { Ok(42); })",
    ] {
        roundtrip(&format!("{READ}{source}"));
    }
    let unresolved = check("fn make<T>() -> T = panic(\"x\")\nfn f() -> Result<int, int> = Ok(try { let n: int = make(); n })");
    assert!(unresolved
        .violations
        .iter()
        .any(|v| v.code == "type.propagate.ambiguous"));
    assert!(!unresolved
        .violations
        .iter()
        .any(|v| v.code == "type.propagate.empty_block"));
}

#[test]
fn postfix_and_async_hints() {
    for (source, hint) in [
        ("fn get() -> Result<{ value: int }, int> = Ok({ value: 42 })\nfn f() -> Result<int, int> = Ok(try get().value)", "(try get()).value"),
        ("fn get() -> Result<List<int>, int> = Ok([42])\nfn f() -> Result<int, int> = Ok(try get()[0])", "(try get())[i]"),
        ("fn inc(x: int) -> int = x + 1\nfn get() -> Result<(int) -> int, int> = Ok(inc)\nfn f() -> Result<int, int> = Ok(try get()(41))", "(try get())(…)"),
        ("fn f() = spawn { 42 }", "spawn async"),
    ] {
        let report = check(source);
        assert!(!report.is_success());
        assert!(report.violations.iter().any(|v| v.message.contains(hint)), "{hint} {:?}", report.violations);
    }
}

#[test]
fn rejected_syntax() {
    for source in [
        "fn f() = try match n with | _ -> Ok(1)",
        "fn f() = try if true then Ok(1) else Ok(2)",
        "fn f() = try { Ok(1) }.value",
        "fn f() = try { Ok(1) }[0]",
        "fn f() = try { Ok(1) }(2)",
        "try let x = Ok(1)",
        "fn f() { try n = read(1) }",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn rejected_types() {
    for body in [
        "try { let x: Result<int, int> = read(1); 42 }",
        "try { let x: int = nested(42); x }",
        "try { read(1); 42 }",
        "try { let r = if true then try nested(1) else read(2); 42 }",
        "try { Some(42) }",
        "{ keep let x = read(1); 42 }",
        "{ try let n = 42; n }",
        "{ try let Some(n) = read(1); n }",
        "try { keep var r = read(1); r = read(2); let n = r; n }",
        "{ defer { try let x = read(1) }; 42 }",
    ] {
        let source = format!("{READ}{NEST}fn f() -> Result<int, int> = Ok({body})");
        assert!(!check(&source).is_success(), "{source}");
    }
}

#[test]
fn only_warn_for_lost_temporary_errors() {
    let source = format!(
        r#"{READ}
fn f() {{
  let saved = read(42)
  if let Ok(n) = saved {{ () }}
  if let Ok(n) = read(1) {{ () }}
  while let Ok(n) = read(2) {{ break }}
  if let Err(e) = read(3) {{ () }}
  if let Ok(n) = read(4) {{ () }} else {{ () }}
  if let Some(n) = Some(1) {{ () }}
}}"#
    );
    let report = check(&source);
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|v| v.code == "pattern.result.unhandled_error")
            .count(),
        2
    );
}
