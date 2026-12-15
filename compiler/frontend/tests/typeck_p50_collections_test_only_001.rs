use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn slot_and_iterator_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.iter as Iter

fn slot_roundtrip(value: int) -> int {
  let slot = Slot(value)
  slot.value = slot.value + 1
  slot.value
}

fn drop_filter_flat_map(
  xs: Iter<Int>,
  xss: Iter<Iter<Int>>,
  count: Int
) -> Iter<Int> {
  let dropped = Iter.drop(xs, count)
  let filtered = Iter.filter(dropped, |value| value > 0)
  let flattened = Iter.flat_map(xss, |inner| inner)
  Iter.zip(filtered, flattened) |> Iter.map(|pair| pair.0 + pair.1)
}

fn sum(xs: Iter<Int>) -> Int {
  Iter.fold(xs, 0, |acc, value| acc + value)
}

fn generated(generator: Generator<Int>) -> Iter<Int> {
  Iter.from_generator(generator)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn slot_value_reads_require_copy_and_iter_drop_requires_an_int_count() {
    for source in [
        r#"
fn bad() -> string { Slot("not copy").value }
"#,
        r#"
use std.collections.iter as Iter
fn bad(xs: Iter<Int>) -> Iter<Int> { Iter.drop(xs, 1.5) }
"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
