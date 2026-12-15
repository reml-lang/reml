//! Uses the same inputs to check typed AST, MIR, type constraints, and diagnostic order against the artifacts from before the call inference split.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn call_stages_keep_types_constraints_diagnostics_and_public_artifacts() {
    let sources = [
        // 従来のスナップショットと同じバイト位置で照合するため、ドットの後に空白を入れる。
        (
            r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn apply(f: (Int64) -> Int64, value: Int64) -> Int64 { f(value) }
fn add(left: Int64, right: Int64 = 2) -> Int64 { left + right }
fn main() -> Int64 { apply(|value| add(right : 2, left : value), Show. show(40)) }
"#,
            true,
        ),
        (
            r#"
use std.io as IO
type LocalReader = new Bytes
impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &mut Buffer<UInt8>) -> Result<Int, IoError> !{io, mut, panic, read} = Ok(0)
  fn read_exact(LocalReader(value): LocalReader, size: Int) -> Result<Bytes, IoError> !{io, mut} = Ok(value)
}
fn buffered<R: Reader>(reader: R) -> Result<BufferedReader<R>, { cause: IoError, reader: R }> !{io, mut, io_blocking} {
  IO. buffered(reader, 256)
}
fn direct(reader: LocalReader, size: UInt) -> Result<Bytes, IoError> !{io, mut} {
  std.io.stream.read_exact(reader, size)
}
"#,
            true,
        ),
        (
            r#"
use std.collections.iter as Iter
fn collect<C>(xs: Iter<Int>, builder: C) -> Result<CollectOutcome<List<Int>>, CollectError>
where C: Collector<Int, CollectOutcome<List<Int>>> { Iter.collect(xs, builder, 128) }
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
