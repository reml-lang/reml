use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn racpeh_stream_request_and_batch_accessors_typecheck() {
    let source = std::fs::read_to_string(
        "../../docs/books/programming/examples/V10/runnable/stream_backpressure.reml",
    )
    .expect("G4 stream fixture should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "G4 stream fixture で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );

    let invalid = typecheck_source(
        r#"
use std.concurrency.stream as Stream

fn main() -> int {
  let stream = Stream.from_iter([1, 2])
  let _ = Stream.request(stream, "one", 2)
  0
}
"#,
    );
    assert!(
        invalid
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "demandの型違反を拒否すること"
    );
}
