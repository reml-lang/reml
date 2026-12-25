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
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("ASTを取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn canonical_file_operations_share_the_nominal_file_type() {
    let report = typecheck_source(
        r#"
fn open_file(path: Path) -> Result<File, IoError> !{io, io_blocking} {
  std.io.open(path)
}

fn sync_file(file: File) -> Result<(), IoError> !{write, io, io_blocking} {
  std.io.sync_all(file)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "File型が正準署名へ接続されること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn file_cannot_be_constructed_from_records_or_other_resource_types() {
    for source in [
        r#"fn wrong() -> File { {} }"#,
        r#"fn wrong(fd: int, path: Path) -> File { { fd: fd, path: path } }"#,
        r#"fn wrong(reader: Reader) -> File { reader }"#,
        r#"fn wrong(writer: Writer) -> File { writer }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "opaque Fileのliteral・異種handle偽造を拒否すること: {source}"
        );
    }
}
