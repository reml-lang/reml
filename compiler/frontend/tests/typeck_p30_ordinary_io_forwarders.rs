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
fn three_functions_in_the_canonical_io_namespace_typecheck() {
    let report = check(
        r#"
use std.io.stream as Stream
use std.io.fs as Fs

fn copy<R: Reader, W: Writer>(reader: R, writer: W) -> Result<uint, IoError> !{io, io_blocking} {
  std.io.stream.copy(reader, writer)
}

fn metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io_blocking} { std.io.fs.metadata(path) }
fn remove(path: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.fs.remove(path) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn legacy_io_names_are_not_registered() {
    for source in [
        "fn invalid<R: Reader, W: Writer>(reader: R, writer: W) -> Result<uint, IoError> !{io, io_blocking} { std.io.copy(reader, writer) }",
        "fn invalid(path: Path) -> Result<FileMetadata, IoError> !{io, io_blocking} { std.io.metadata(path) }",
        "fn invalid(path: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.remove(path) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "旧名を受理した: {source}");
    }
}

#[test]
fn copy_rejects_types_without_reader_and_writer_implementations() {
    let report = check(
        r#"
use std.io.stream as Stream

fn invalid() -> Result<uint, IoError> !{io, io_blocking} {
  Stream.copy(true, false)
}
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.obligation.missing"));
}

#[test]
fn copy_accepts_user_defined_reader_and_writer_implementations() {
    let report = check(
        r#"
use std.io.stream as Stream

type LocalReader = new bytes
type LocalWriter = new int

impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = Ok(0)
  fn read_exact(LocalReader(value): LocalReader, size: int) -> Result<bytes, IoError> !{io, write} = Ok(value)
}

impl Writer for LocalWriter {
  fn write(self: LocalWriter, buf: bytes) -> Result<int, IoError> !{io, write} = Ok(0)
  fn flush(self: LocalWriter) -> Result<Unit, IoError> !{io, write} = Ok(())
}

fn valid(reader: LocalReader, writer: LocalWriter) -> Result<uint, IoError> !{io, io_blocking} {
  Stream.copy(reader, writer)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn canonical_io_names_require_the_same_effects() {
    let report = check(
        r#"
fn invalid(path: Path) -> Result<FileMetadata, IoError> {
  std.io.fs.metadata(path)
}
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "effects.io.missing_effect"));
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "effects.io.blocking.missing_effect"));
}

#[test]
fn no_shallow_io_reexports_are_registered() {
    let report = check(
        r#"
use std.io as Io

fn invalid(path: Path) -> Result<FileMetadata, IoError> {
  Io.fs_metadata(path)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
