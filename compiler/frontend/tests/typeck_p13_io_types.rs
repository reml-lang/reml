use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn reader_and_writer_can_be_implemented_without_redeclaring_traits() {
    let report = check(
        r#"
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
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn reader_and_writer_implementations_require_all_mandatory_methods() {
    for name in ["Reader", "Writer"] {
        let report = check(&format!("type Local = new int\nimpl {name} for Local {{}}"));
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "typeclass.impl.method_missing"),
            "{:?}",
            report.violations
        );
        assert!(
            !report
                .violations
                .iter()
                .any(|v| v.code == "typeclass.trait.unknown"),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn reader_read_exact_requires_a_bytes_return_value() {
    let report = check(
        r#"
type LocalReader = new int
impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = Ok(0)
  fn read_exact(self: LocalReader, size: int) -> Result<int, IoError> !{io, write} = Ok(0)
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "誤ったread_exact署名を受理した"
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code.contains("mismatch")),
        "{:?}",
        report.violations
    );
}

#[test]
fn reader_bound_allows_method_calls() {
    let report = check(
        r#"
fn read_count<R: Reader>(reader: R, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} {
  reader.read(buf)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn reader_forwarding_methods_resolve_concrete_dynamic_and_generic_readers() {
    let report = check(
        r#"
type LocalReader = new bytes
impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = Ok(0)
  fn read_exact(LocalReader(value): LocalReader, size: int) -> Result<bytes, IoError> !{io, write} = Ok(value)
}
fn concrete(r: LocalReader, buf: &write u8[*]) -> Result<int, IoError> { r.read_into(buf) }
fn file(r: File, buf: &write u8[*]) -> Result<int, IoError> { r.read_into(buf) }
fn dynamic(r: Reader, buf: &write u8[*]) -> Result<int, IoError> { r.read_into(buf) }
fn generic<R: Reader>(r: R, buf: &write u8[*]) -> Result<int, IoError> { r.read_into(buf) }
fn limited<R: Reader>(r: R, count: uint) -> Result<bytes, IoError> { r.read_up_to(count) }
fn limited_dynamic(r: Reader, count: uint) -> Result<bytes, IoError> { r.read_up_to(count) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn buffered_reader_rejects_non_reader_type_arguments() {
    let report = check("fn invalid(value: BufferedReader<int>) -> int { 0 }");
    assert!(
        !report.violations.is_empty(),
        "Readerを満たさないIntを受理した"
    );
}

#[test]
fn buffered_reader_accepts_explicit_bounds_aliases_and_dynamic_readers() {
    for source in [
        "fn valid<R: Reader>(value: BufferedReader<R>) -> BufferedReader<R> { value }",
        "type Wrapped<T> = BufferedReader<T>\nfn valid<R: Reader>(value: Wrapped<R>) -> Wrapped<R> { value }",
        "fn valid(value: BufferedReader<Reader>) -> BufferedReader<Reader> { value }",
    ] {
        let report = check(source);
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
}

#[test]
fn buffered_reader_constraints_reach_generics_aliases_locals_and_returns() {
    for source in [
        "fn invalid<R>(value: BufferedReader<R>) -> int { 0 }",
        "fn invalid<R: Reader, S>(value: BufferedReader<S>) -> int { 0 }",
        "type Wrapped<T> = BufferedReader<T>\nfn invalid(value: Wrapped<int>) -> int { 0 }",
        "fn invalid() -> Option<BufferedReader<int>> { None }",
        "fn invalid() -> int { let value: Option<BufferedReader<int>> = None; 0 }",
        "fn invalid(value: (int, BufferedReader<int>)) -> int { 0 }",
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "typeclass.obligation.missing"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn inline_reader_bounds_are_required_at_call_sites() {
    let report = check(
        r#"
fn need<R: Reader>(value: R) -> int { 0 }
fn invalid() -> int { need(1) }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "typeclass.obligation.missing"),
        "{:?}",
        report.violations
    );
}

#[test]
fn buffered_reader_uses_the_concrete_reader_impl_proof() {
    let report = check(
        r#"
type LocalReader = new bytes
impl Reader for LocalReader {
  fn read(self: LocalReader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = Ok(0)
  fn read_exact(LocalReader(value): LocalReader, size: int) -> Result<bytes, IoError> !{io, write} = Ok(value)
}
fn valid(value: BufferedReader<LocalReader>) -> BufferedReader<LocalReader> { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn text_options_allows_public_record_construction_and_field_reads() {
    let report = check(
        r#"
fn decode() -> TextDecodeOptions {
  { buffer_size: 0, bom_handling: BomHandling.Auto, invalid_sequence: InvalidSequenceStrategy.Replace, max_output_bytes: Option.None }
}
fn encode() -> TextEncodeOptions { { buffer_size: 1048576, include_bom: true } }
fn capacity(value: TextDecodeOptions) -> int { value.buffer_size }
fn bom(value: TextDecodeOptions) -> BomHandling { value.bom_handling }
fn strategy(value: TextDecodeOptions) -> InvalidSequenceStrategy { value.invalid_sequence }
fn output_limit(value: TextDecodeOptions) -> Option<uint> { value.max_output_bytes }
fn enabled(value: TextEncodeOptions) -> bool { value.include_bom }
fn bom_tag(value: BomHandling) -> int {
  match value with
  | BomHandling.Auto -> 0
  | BomHandling.Require -> 1
  | BomHandling.Ignore -> 2
}
fn strategy_tag(value: InvalidSequenceStrategy) -> int {
  match value with
  | InvalidSequenceStrategy.Error -> 0
  | InvalidSequenceStrategy.Replace -> 1
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn text_options_enums_reject_integer_tag_construction() {
    for source in [
        "fn invalid() -> TextDecodeOptions { { buffer_size: 16384, bom_handling: 0, invalid_sequence: InvalidSequenceStrategy.Error, max_output_bytes: Option.None } }",
        "fn invalid() -> TextEncodeOptions { { buffer_size: 16384, include_bom: 1 } }",
        "fn invalid() -> BomHandling { BomHandling.Auto(1) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正optionsを受理した: {source}");
    }
}

#[test]
fn text_options_enum_matching_requires_all_constructors() {
    for source in [
        "fn invalid(value: BomHandling) -> int { match value with | BomHandling.Auto -> 0 | BomHandling.Require -> 1 }",
        "fn invalid(value: InvalidSequenceStrategy) -> int { match value with | InvalidSequenceStrategy.Error -> 0 }",
    ] {
        let report = check(source);
        assert!(report.violations.iter().any(|v| v.code == "pattern.exhaustiveness.missing"), "{source}: {:?}", report.violations);
    }
}

#[test]
fn text_options_rejects_field_reassignment() {
    for source in [
        "fn invalid(value: TextDecodeOptions) !{write} { value.buffer_size =  1 }",
        "fn invalid(value: TextEncodeOptions) !{write} { value.include_bom =  false }",
        "fn invalid(value: TextDecodeOptions) !{write} { var local = value; local.buffer_size =  1 }",
        "fn invalid(value: TextEncodeOptions) !{write} { var local = value; local.include_bom =  false }",
    ] {
        let report = check(source);
        assert!(report.violations.iter().any(|v| v.code == "language.record.immutable_assignment"), "{source}: {:?}", report.violations);
    }
}

#[test]
fn text_options_var_allows_replacing_the_whole_record() {
    let report = check("fn valid(value: TextEncodeOptions) -> TextEncodeOptions !{write} { var local = value; local =  { buffer_size: 256, include_bom: false }; local }");
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn io_resources_preserve_opaque_boundaries_and_type_argument_arity() {
    for source in [
        "fn invalid() -> Reader { { raw_handle: 1 } }",
        "fn invalid() -> Writer { { raw_handle: 1 } }",
        "fn invalid() -> BufferedReader<Reader> { { reader: 1, capacity: 256 } }",
        "fn invalid(value: BufferedReader<Reader>) -> Reader { value.reader }",
        "fn invalid(value: BufferedReader<Reader>) -> int { value.capacity }",
        "fn invalid(value: BufferedReader<Reader, int>) -> int { 0 }",
    ] {
        let report = check(source);
        assert!(
            !report.violations.is_empty(),
            "resource境界を迂回した: {source}"
        );
    }
}

#[test]
fn dynamic_resources_satisfy_standard_trait_methods_and_generic_bounds() {
    let report = check(
        r#"
fn exact(reader: Reader, size: int) -> Result<bytes, IoError> !{io, write} = reader.read_exact(size)
fn read(reader: Reader, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} = reader.read(buf)
fn write(writer: Writer, buf: bytes) -> Result<int, IoError> !{io, write} = writer.write(buf)
fn flush(writer: Writer) -> Result<Unit, IoError> !{io, write} = writer.flush()
fn generic<R: Reader>(reader: R, size: int) -> Result<bytes, IoError> !{io, write} = reader.read_exact(size)
fn forward(reader: Reader) -> Result<bytes, IoError> !{io, write} = generic(reader, 0)
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn source_cannot_call_native_trait_adapters_by_internal_name() {
    for (name, params, args, result) in [
        (
            "reml_std_io_reader_read_buffer_v2",
            "reader: Reader, buf: Buffer<UInt8>",
            "reader, buf",
            "Int",
        ),
        (
            "reml_std_io_reader_read_v1",
            "reader: Reader, buf: Bytes",
            "reader, buf",
            "Int",
        ),
        (
            "reml_std_io_reader_read_exact_v1",
            "reader: Reader",
            "reader, 0",
            "Bytes",
        ),
        (
            "reml_std_io_writer_write_v1",
            "writer: Writer, buf: Bytes",
            "writer, buf",
            "Int",
        ),
        (
            "reml_std_io_writer_flush_v1",
            "writer: Writer",
            "writer",
            "Unit",
        ),
        (
            "reml_std_io_buffered_with_reader_v2",
            "reader: Reader",
            "reader, 256, 0",
            "BufferedReader<Reader>",
        ),
    ] {
        for source in [
            format!("fn bypass({params}) -> Result<{result}, IoError> !{{io, write}} {{ {name}({args}) }}"),
            format!("fn bypass() -> Unit {{ let callback = {name}; () }}"),
        ] {
            let report = check(&source);
            assert!(!report.violations.is_empty(), "内部providerを受理: {source}");
            assert!(report.violations.iter().any(|v| v.message.contains(name)), "{:?}", report.violations);
        }
    }
}

#[test]
fn reader_read_requires_a_writable_byte_buffer() {
    for ty in ["Bytes", "Buffer<Int>", "&Buffer<UInt8>"] {
        for (generic, reader) in [("", "Reader"), ("<R: Reader>", "R")] {
            let report = check(&format!(
                "fn invalid{generic}(reader: {reader}, buf: {ty}) -> Result<int, IoError> !{{io, read, write, panic}} {{ reader.read(buf) }}"
            ));
            assert!(
                report
                    .violations
                    .iter()
                    .any(|violation| violation.code == "type.mismatch"),
                "{generic}, {ty}: {:?}",
                report.violations,
            );
        }
    }
}

#[test]
fn internal_providers_preserve_dynamic_trait_effect_and_allocation_inference() {
    let report = check(
        r#"
fn direct(reader: Reader) -> Result<bytes, IoError> { reader.read_exact(0) }
fn generic<R: Reader>(reader: R) -> Result<bytes, IoError> { reader.read_exact(0) }
fn forwarded(reader: Reader) -> Result<bytes, IoError> { generic(reader) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for name in ["direct", "generic", "forwarded"] {
        let function = report
            .typed_module
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        assert_eq!(
            format!("{:?}", function.allocation_summary),
            "MayAlloc",
            "{name}"
        );
        assert!(
            function.effects.iter().any(|effect| effect == "io"),
            "{name}: {:?}",
            function.effects
        );
        assert!(
            function.effects.iter().any(|effect| effect == "write"),
            "{name}: {:?}",
            function.effects
        );
    }
}

#[test]
fn concrete_io_trait_calls_use_the_selected_implementation_effects() {
    let source =
        include_str!("../../../tests/examples/runtime_smoke/authoring-io-user-trait-dispatch-smoke.reml");
    let report = check(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let report = check(
        r#"
type LocalWriter = new int
impl Writer for LocalWriter {
  fn write(self: LocalWriter, buf: bytes) -> Result<int, IoError> !{io, write} { Ok(0) }
  fn flush(self: LocalWriter) -> Result<Unit, IoError> !{io, write} { Ok(()) }
}
fn restricted(writer: LocalWriter) -> Result<Unit, IoError> !{io} { writer.flush() }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "effects.contract.mismatch"
                && violation.message.contains("超過 `write`")),
        "{:?}",
        report.violations
    );
    assert!(
        report
            .violations
            .iter()
            .all(|violation| violation.code != "effects.contract.unproven"),
        "{:?}",
        report.violations
    );
}

#[test]
fn buffered_callback_selects_reader_over_a_same_named_method() {
    let report = check(include_str!(
        "../../../tests/examples/runtime_smoke/authoring-io-user-reader-buffered-smoke.reml"
    ));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn same_named_user_trait_does_not_satisfy_the_standard_reader_bound() {
    let report = check(
        r#"
use std.io as IO
trait Reader { fn read(self: Self, buf: bytes) -> Result<int, IoError>; }
type Local = new int
impl Reader for Local { fn read(self: Local, buf: bytes) -> Result<int, IoError> = Ok(0) }
fn invalid(value: Local) -> Result<BufferedReader<Local>, IoError> !{io, write, io_blocking} { IO.buffered(value, 256) }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "typeclass.obligation.missing"),
        "{:?}",
        report.violations
    );
}

#[test]
fn p50_io_canonical_signatures_use_concrete_types_and_effects() {
    let report = check(
        r#"
fn open_file(path: Path) -> Result<File, IoError> !{io, io_blocking} {
  std.io.open(path)
}
fn create_file(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io_blocking} {
  std.io.create(path, options)
}
fn decode(reader: Reader, options: TextDecodeOptions) -> Result<string, Diagnostic> !{io, io_blocking, write} {
  std.io.decode_stream(reader, options)
}
fn encode(writer: Writer, text: string, options: TextEncodeOptions) -> Result<int, Diagnostic> !{io, io_blocking, write} {
  std.io.encode_stream(writer, text, options)
}
fn audit(event: string, path: Option<Path>, duration: Duration, sink: AuditSink) -> Result<Unit, Diagnostic> !{audit} {
  std.io.log_io(event, path, duration, sink)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn p50_io_rejects_legacy_generic_log_and_invalid_buffered_types() {
    for source in [
        "fn invalid(event: string, path: int, duration: int, sink: int) -> Unit { std.io.log_io(event, path, duration, sink) }",
        "fn invalid(value: int) -> Result<BufferedReader<int>, IoError> { std.io.buffered(value, 256) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "旧または不正署名を受理した: {source}");
    }
}

#[test]
fn p50_io_second_slice_checks_seven_canonical_signatures_and_effects() {
    let report = check(
        r#"
fn opened_reader(path: string) -> Result<Reader, IoError> !{io, io_blocking} {
  std.io.reader_open(path)
}
fn created_writer(path: string) -> Result<Writer, IoError> !{io, io_blocking} {
  std.io.writer_create(path)
}
fn synced_all(file: File) -> Result<Unit, IoError> !{io, io_blocking, write} {
  std.io.sync_all(file)
}
fn synced_data(file: File) -> Result<Unit, IoError> !{io, io_blocking, write} {
  std.io.sync_data(file)
}
fn line<R: Reader>(reader: BufferedReader<R>) -> Result<Option<string>, IoError> !{io, io_blocking, write, panic, read} {
  std.io.read_line(reader)
}
fn reader_callback(reader: Reader) -> Result<int, IoError> { Ok(1) }
fn writer_callback(writer: Writer) -> Result<int, IoError> { Ok(2) }
fn scoped_reader(path: Path) -> Result<int, IoError> !{io, io_blocking} {
  std.io.with_reader(path, reader_callback)
}
fn scoped_writer(path: Path) -> Result<int, IoError> !{io, io_blocking} {
  std.io.with_writer(path, writer_callback)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn reader_callback_effects_are_required_for_short_and_line_reads() {
    for source in [
        "fn read(reader: Reader) -> Result<bytes, IoError> !{io, read, write} { std.io.stream.read(reader, 1) }",
        "fn read(reader: BufferedReader<Reader>) -> Result<Option<string>, IoError> !{io, io_blocking, read, write} { std.io.read_line(reader) }",
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|violation| {
                violation.code == "effects.contract.mismatch" && violation.message.contains("panic")
            }),
            "{:?}",
            report.violations,
        );
    }
}

#[test]
fn stream_read_reborrows_an_owned_file_through_a_standard_alias() {
    let report = check(
        r#"
use std.io as IO
fn read_then_close(file: File) -> Result<Unit, IoError> !{io, read, write, panic} {
  let _ = IO.stream.read(file, 5)
  let _ = IO.stream.read_exact(file, 1)
  IO.stream.close(file)
}
fn read(file: File) -> Result<Unit, IoError> !{io} { IO.stream.close(file) }
fn invalid(file: File) -> Result<Unit, IoError> !{io} {
  let _ = read(file)
  IO.stream.close(file)
}
"#,
    );
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert_eq!(
        report.violations[0].code, "ownership.unique.use_after_move",
        "{:?}",
        report.violations,
    );
}

#[test]
fn p50_io_second_slice_rejects_invalid_file_reader_paths() {
    for source in [
        "fn invalid(value: int) -> Result<Unit, IoError> { std.io.sync_all(value) }",
        "fn invalid(value: BufferedReader<int>) -> Result<Option<string>, IoError> { std.io.read_line(value) }",
        "fn callback(reader: Reader) -> Result<int, IoError> { Ok(0) }\nfn invalid() -> Result<int, IoError> { std.io.with_reader(1, callback) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正な第2 slice入力を受理した: {source}");
    }
}

#[test]
fn scoped_io_distinguishes_borrowed_values_from_independent_owners() {
    let report = check(
        r#"
use std.errors.result as Errors
fn same<T>(value: T) -> T = value
fn open_other(reader: Reader) -> Result<Reader, IoError> !{io, io_blocking} {
  let _ = reader
  std.io.reader_open("other.txt")
}
fn owned(path: Path) -> Result<Reader, IoError> !{io, io_blocking} {
  std.io.with_reader(path, |reader| open_other(reader))
}
fn immediate(path: Path) -> Result<int, IoError> !{io, io_blocking} {
  std.io.with_reader(path, |reader| {
    let local = || { let _ = reader; 42 }
    Ok(local())
  })
}
fn read_inside(path: Path) -> Result<bytes, IoError> !{io, io_blocking, write} {
  std.io.with_reader(path, |reader| reader.read_exact(0))
}
fn buffer_inside(path: Path) -> Result<Option<string>, IoError> !{io, io_blocking, write, panic, read} {
  std.io.with_reader(path, |reader| {
    let buffer = try Errors.map_error(std.io.buffered(reader, 256), |failure| failure.cause)
    std.io.read_line(buffer)
  })
}
fn escaped(path: Path) -> Result<Reader, IoError> !{io, io_blocking} {
  std.io.with_reader(path, |reader| Ok(same(reader)))
}
fn captured(path: Path) -> Result<fn() -> Reader, IoError> !{io, io_blocking} {
  std.io.with_reader(path, |reader| Ok(|| { reader }))
}
fn buffered_escape(path: Path) -> Result<BufferedReader<Reader>, IoError> !{io, io_blocking, write} {
  std.io.with_reader(path, |reader| Errors.map_error(std.io.buffered(reader, 256), |failure| failure.cause))
}
fn failed_buffer_escape(path: Path) -> Result<Option<Reader>, IoError> !{io, io_blocking, write} {
  std.io.with_reader(path, |reader| {
    match std.io.buffered(reader, -1) with
    | Err(failure) -> Ok(Some(failure.reader))
    | Ok(_) -> Ok(None)
  })
}
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, ["ownership.scoped_io.borrow_escape"; 4]);
}

#[test]
fn scoped_lines_keeps_the_iterator_in_scope_but_can_return_a_line() {
    let report = check(
        r#"
fn first_line(path: Path) -> Result<string, IoError> {
  std.io.with_lines(path) <| |lines| {
    for item in lines {
      return Ok(try item)
    }
    Ok("")
  }
}
fn escaped(path: Path) -> Result<Iter<Result<string, IoError>>, IoError> {
  std.io.with_lines(path) <| |lines| { Ok(lines) }
}
fn captured(path: Path) -> Result<fn() -> Iter<Result<string, IoError>>, IoError> {
  std.io.with_lines(path) <| |lines| { Ok(|| { lines }) }
}
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, ["ownership.scoped_io.borrow_escape"; 2]);
}

#[test]
fn grouped_with_rejects_escaping_a_scoped_reader() {
    let report = check(
        r#"
fn escape(first: Path, second: Path) -> Result<Reader, IoError> !{io, io_blocking} {
  with std.io.with_reader(first) as a, std.io.with_reader(second) as b {
    let _ = b
    Ok(a)
  }
}
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, ["ownership.scoped_io.borrow_escape"]);
}

#[test]
fn atomic_writer_borrow_cannot_escape_its_callback() {
    let report = check(
        r#"
fn escape(path: Path) -> Result<Writer, IoError> {
  with std.io.fs.with_atomic_writer(path) as writer { Ok(writer) }
}
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, ["ownership.scoped_io.borrow_escape"]);
}

#[test]
fn buffered_consumes_the_original_reader_binding() {
    let report = check(
        r#"
fn reuse(reader: Reader) -> Result<bytes, IoError> !{io, write, io_blocking} {
  let _ = std.io.buffered(reader, -1)
  reader.read_exact(1)
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| { violation.code == "ownership.unique.use_after_move" }),
        "{:?}",
        report.violations
    );
}

#[test]
fn read_text_named_input_limit_uses_the_public_signature() {
    let accepted = check(
        r#"
use std.io as Fs
fn read(path: Path) -> Result<string, IoError> !{io, io_blocking} {
    Fs.read_text(options: Fs.decode_options_default(), max_input_bytes: 4, path: path)
}
"#,
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    let invalid = check(
        r#"
use std.io as Fs
fn read(path: Path) -> Result<string, IoError> !{io, io_blocking} {
    Fs.read_text(path, limit: 4, Fs.decode_options_default())
}
"#,
    );
    assert!(invalid
        .violations
        .iter()
        .any(|violation| violation.code == "call.named_arg.unknown"));

    let missing = check(
        r#"
use std.io as Fs
fn read(path: Path) -> Result<string, IoError> !{io, io_blocking} {
    Fs.read_text(path: path, options: Fs.decode_options_default())
}
"#,
    );
    assert!(!missing.violations.is_empty());
}

#[test]
fn p50_filesystem_second_slice_accepts_seven_functions_and_close_impls() {
    let report = check(
        r#"
fn temporary(prefix: string) -> Result<TempDir, IoError> !{io, io_blocking} {
  std.io.fs.temp_dir(prefix)
}
fn descendants(path: Path, depth: uint, entries: uint) -> Result<List<PathBuf>, IoError> !{io, io_blocking} {
  std.io.fs.walk(path, depth, entries)
}
fn raw_print(text: string) -> Result<Unit, IoError> !{io} { std.io.print(text) }
fn bytes(path: Path, limit: uint) -> Result<bytes, IoError> !{io, io_blocking} {
  std.io.read_bytes(path, limit)
}
fn input(limit: uint) -> Result<bytes, IoError> !{io, io_blocking} {
  std.io.read_stdin(limit)
}
fn text(path: Path, limit: uint, options: TextDecodeOptions) -> Result<string, IoError> !{io, io_blocking} {
  std.io.read_text(path, limit, options)
}
fn close_file(file: File) -> Result<Unit, IoError> !{io} {
  std.io.stream.close(file)
}
fn close_temp(temp: TempDir) -> Result<Unit, IoError> !{io} {
  std.io.stream.close(temp)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn p50_filesystem_second_slice_rejects_invalid_arguments_and_use_after_close() {
    for source in [
        "fn invalid(value: int) -> Result<Unit, IoError> !{io} { std.io.stream.close(value) }",
        "fn invalid(path: Path) -> Result<bytes, IoError> !{io, io_blocking} { std.io.read_bytes(path, -1) }",
        "fn invalid(temp: TempDir) -> Result<Unit, IoError> !{io} { let _ = std.io.stream.close(temp); std.io.stream.close(temp) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正な第2 filesystem slice入力を受理した: {source}");
    }
}

#[test]
fn p50_filesystem_slice_checks_eight_canonical_signatures_and_effects() {
    let report = check(
        r#"
fn stderr_line(text: string) -> Result<Unit, IoError> !{io} { std.io.eprintln(text) }
fn replace(source: Path, destination: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.fs.atomic_replace(source, destination) }
fn copy_path(source: Path, destination: Path) -> Result<uint, IoError> !{io, io_blocking} { std.io.fs.copy_file(source, destination) }
fn mkdir(path: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.fs.create_dir(path) }
fn stat(path: Path) -> Result<FileMetadata, IoError> !{io, io_blocking} { std.io.fs.metadata(path) }
fn move_entry(source: Path, destination: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.fs.move_path(source, destination) }
fn entries(path: Path) -> Result<List<PathBuf>, IoError> !{io, io_blocking} { std.io.fs.read_dir(path) }
fn unlink(path: Path) -> Result<Unit, IoError> !{io, io_blocking} { std.io.fs.remove(path) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn p50_filesystem_slice_rejects_mixing_paths_and_stream_copy() {
    for source in [
        "fn invalid(path: Path) -> Result<uint, IoError> { std.io.fs.copy_file(path, 1) }",
        "fn invalid(path: Path) -> Result<List<PathBuf>, IoError> { std.io.fs.read_dir(1) }",
        "fn invalid(path: Path) -> Result<Unit, IoError> { std.io.fs.move_path(path, 1) }",
        "fn invalid(path: Path) -> Result<uint, IoError> { std.io.stream.copy(path, path) }",
    ] {
        let report = check(source);
        assert!(
            !report.violations.is_empty(),
            "不正なfilesystem入力を受理した: {source}"
        );
    }
}

#[test]
fn p50_filesystem_third_slice_accepts_file_and_user_witnesses() {
    let report = check(
        r#"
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
fn open_r(path: Path) -> Result<File, IoError> !{io, io_blocking} { std.io.stream.open_reader(path) }
fn open_w(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io_blocking} { std.io.stream.open_writer(path, options) }
fn read_file(file: File, size: uint) -> Result<bytes, IoError> !{io, write, panic, read} { std.io.stream.read(file, size) }
fn exact_local(reader: LocalReader, size: uint) -> Result<bytes, IoError> !{io, write} { std.io.stream.read_exact(reader, size) }
fn write_file(file: File, bytes: bytes) -> Result<uint, IoError> !{io, write} { std.io.stream.write(file, bytes) }
fn write_local(writer: LocalWriter, bytes: bytes) -> Result<Unit, IoError> !{io, write} { std.io.stream.write_all(writer, bytes) }
fn flush_file(file: File) -> Result<Unit, IoError> !{io, write} { std.io.stream.flush(file) }
fn whole(path: Path, bytes: bytes, options: FileOptions) -> Result<Unit, IoError> !{io, io_blocking} { std.io.write_bytes(path, bytes, options) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn p50_filesystem_third_slice_rejects_incorrect_traits_and_arguments() {
    for source in [
        "fn invalid(value: int, size: uint) -> Result<bytes, IoError> !{io, write} { std.io.stream.read(value, size) }",
        "fn invalid(value: int, bytes: bytes) -> Result<Unit, IoError> !{io, write} { std.io.stream.write_all(value, bytes) }",
        "fn invalid(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io_blocking} { std.io.stream.open_writer(options, path) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正な第3 filesystem slice入力を受理した: {source}");
    }
}

#[test]
fn p50_filesystem_fourth_slice_typechecks_write_text_signature() {
    let report = check(
        r#"
fn write(path: Path, value: string, options: FileOptions) -> Result<Unit, IoError> !{io, io_blocking} {
  std.io.write_text_with_options(path, value, options)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn invalid(path: Path, options: FileOptions) -> Result<Unit, IoError> !{io, io_blocking} { std.io.write_text_with_options(path, 1, options) }",
        "fn invalid(path: Path, value: string, options: FileOptions) -> Result<Unit, IoError> !{io, io_blocking} { std.io.write_text_with_options(options, value, path) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正なwrite_text入力を受理: {source}");
    }
}
