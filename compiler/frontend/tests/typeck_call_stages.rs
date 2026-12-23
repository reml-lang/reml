//! Uses the same inputs to check typed AST, MIR, type constraints, and diagnostic order against the artifacts from before the call inference split.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn call_stages_keep_types_constraints_diagnostics_and_public_artifacts() {
    let sources = [
        // 従来のスナップショットと同じバイト位置で照合するため、ドットの後に空白を入れる。
        (
            r#"
trait Show<T> { fn show(value: T) -> i64; }
impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }
fn apply(f: (i64) -> i64, value: i64) -> i64 { f(value) }
fn add(left: i64, right: i64 = 2) -> i64 { left + right }
fn main() -> i64 { apply(|value| add(right : 2, left : value), Show. show(40)) }
"#,
            true,
        ),
        (
            r#"
use std.io as IO
type LocalReader = new bytes
impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = Ok(0)
  fn read_exact(LocalReader(value): LocalReader, size: int) -> Result<bytes, IoError> !{io, write} = Ok(value)
}
fn buffered<R: Reader>(reader: R) -> Result<BufferedReader<R>, { cause: IoError, reader: R }> !{io, write, io_blocking} {
  IO. buffered(reader, 256)
}
fn direct(reader: LocalReader, size: uint) -> Result<bytes, IoError> !{io, write} {
  std.io.stream.read_exact(reader, size)
}
"#,
            true,
        ),
        (
            r#"
use std.collections.iter as Iter
fn collect<C>(xs: Iter<int>, builder: C) -> Result<CollectOutcome<List<int>>, CollectError>
where C: Collector<int, CollectOutcome<List<int>>> { Iter.collect(xs, builder, 128) }
"#,
            true,
        ),
        (
            "fn invalid() { let empty = format(); let typed = format(\"{:d}\", true); missing(1) }",
            false,
        ),
    ];
    let mut actual = Vec::new();
    for (source, accepted) in sources {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            accepted,
            "{:?}",
            report.violations
        );
        actual.push(serde_json::json!({
            "status":format!("{:?}", report.status),
            "functions":report.functions, "violations":report.violations,
            "constraints":report.constraints, "used_impls":report.used_impls,
            "typed":report.typed_module, "mir":report.mir,
            "qualified_calls":report.qualified_call_table,
        }));
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/typeck_call_stages.json")).unwrap();
    assert_eq!(actual, expected);
}
