//! 並列ワーカーへの捕捉と効果の境界。

use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn violations(source: &str) -> Vec<&'static str> {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    report
        .violations
        .into_iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn parallel_rejects_io_and_mutable_captures() {
    for code in [
        r#"fn example() -> Result<int[*], ParallelError> =
  Par.generate(8, i => { let _ = println("{i}"); i })"#,
        r#"fn example() -> Result<int[*], ParallelError> {
  var total = 0
  Par.generate(8, i => { total += i; total })
}"#,
    ] {
        let source = format!("use std.concurrency.parallel as Par\n{code}");
        let codes = violations(&source);
        assert!(
            codes.contains(&"effects.contract.safety_violation"),
            "{code}: {codes:?}"
        );
    }
}

#[test]
fn parallel_allows_a_read_only_scalar_and_local_updates() {
    let source = r#"
use std.concurrency.parallel as Par
fn example(bias: int) -> Result<int[*], ParallelError> =
  Par.generate(8) <| i => {
    var total = i
    total += bias
    total
  }
"#;
    assert!(violations(source).is_empty(), "{:?}", violations(source));
}

#[test]
fn parallel_api_values_cannot_bypass_callback_validation() {
    let source = r#"
use std.concurrency.parallel as Par
fn example() -> Result<int[*], ParallelError> {
  let generate = Par.generate
  generate(8, i => i)
}
"#;
    assert!(violations(source).contains(&"effects.contract.safety_violation"));
}

#[test]
fn parallel_rejects_reads_of_mutable_module_bindings() {
    let source = r#"
use std.concurrency.parallel as Par
var shared = 1
fn inner(i: int) -> int = i + shared
fn outer(i: int) -> int = inner(i)
fn example() -> Result<int[*], ParallelError> = Par.generate(8, outer)
"#;
    assert!(violations(source).contains(&"effects.contract.safety_violation"));
}

#[test]
fn parallel_capture_allows_only_read_only_int_lists() {
    for (binding, allowed) in [
        ("let items: List<int> = [3, 5, 7]", true),
        ("var items: List<int> = [3, 5, 7]", false),
        ("let items: List<string> = [\"a\", \"b\"]", false),
        ("let items: int[*] = [3, 5, 7, *]", false),
    ] {
        let source = format!(
            r#"use std.concurrency.parallel as Par
fn example() -> Result<int[*], ParallelError> {{
  {binding}
  Par.generate(8) <| i => {{
    i + len(items)
  }}
}}
"#
        );
        let codes = violations(&source);
        if allowed {
            assert!(codes.is_empty(), "{binding}: {codes:?}");
        } else {
            assert!(codes.contains(&"effects.contract.safety_violation"), "{binding}: {codes:?}");
        }
    }
}
