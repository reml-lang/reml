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
fn file_options_and_permissions_accept_public_record_literals() {
    let report = typecheck_source(
        r#"
fn permissions() -> Permissions {
  Permissions { unix_mode: None, windows_attributes: None }
}

fn options() -> FileOptions {
  FileOptions { append: false, truncate: false, permissions: Some(permissions()) }
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "公開readonly recordを利用者が構築できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn file_metadata_exposes_public_fields() {
    let report = typecheck_source(
        r#"
fn size(metadata: FileMetadata) -> uint { metadata.size }
fn created(metadata: FileMetadata) -> Option<Timestamp> { metadata.created }
fn modified(metadata: FileMetadata) -> Option<Timestamp> { metadata.modified }
fn permissions(metadata: FileMetadata) -> Permissions { metadata.permissions }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "operation-produced snapshotの公開fieldを読み取れること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn file_metadata_cannot_be_constructed_from_a_record_literal() {
    let report = typecheck_source(
        r#"
fn invalid(perms: Permissions) -> FileMetadata {
  { size: 0, created: None, modified: None, permissions: perms }
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "FileMetadataの無検証literal構築はnominal readonly境界で拒否すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn file_records_reject_mistyped_and_unknown_fields() {
    for source in [
        r#"fn invalid() -> FileOptions { { append: "bad", truncate: false, permissions: None } }"#,
        r#"fn invalid() -> FileOptions { { append: false, truncate: false, permissions: None, unknown: true } }"#,
        r#"fn invalid() -> Permissions { { unix_mode: true, windows_attributes: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "field契約と異なる利用を拒否すること: {source}"
        );
    }
}

#[test]
fn canonical_file_operations_use_file_options_and_metadata() {
    let report = typecheck_source(
        r#"
fn create_file(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io_blocking} {
  std.io.create(path, options)
}

fn read_metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io_blocking} {
  std.io.fs.metadata(path)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "record型が正準operation署名へ接続されること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn copy_byte_count_and_metadata_size_share_the_builtin_uint_type() {
    let report = typecheck_source(include_str!(
        "../../../tests/examples/runtime_smoke/authoring-io-copy-metadata-lifecycle-smoke.reml"
    ));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
