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

fn assert_success(source: &str) {
    let report = typecheck_source(source);
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "共有error型が型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn shared_error_records_expose_the_canonical_fields() {
    assert_success(
        r#"
fn memory_kind(error: MemoryError) -> MemoryErrorKind { error.kind }
fn memory_message(error: MemoryError) -> string { error.message }
fn memory_os_code(error: MemoryError) -> Option<int> { error.os_code }

fn unsafe_kind(error: UnsafeError) -> UnsafeErrorKind { error.kind }
fn unsafe_message(error: UnsafeError) -> string { error.message }
fn unsafe_location(error: UnsafeError) -> Option<CodeLocation> { error.location }

fn location_module_name(location: CodeLocation) -> Option<string> { location.module_name }
fn location_line(location: CodeLocation) -> Option<int> { location.line }
fn location_column(location: CodeLocation) -> Option<int> { location.column }

fn validation_code(error: ValidationError) -> string { error.code }
fn validation_message(error: ValidationError) -> string { error.message }
"#,
    );
}

#[test]
fn memory_error_kind_has_eight_canonical_constructors() {
    assert_success(
        r#"
fn permission_denied() -> MemoryErrorKind { MemoryErrorKind.PermissionDenied }
fn invalid_argument() -> MemoryErrorKind { MemoryErrorKind.InvalidArgument }
fn out_of_memory() -> MemoryErrorKind { MemoryErrorKind.OutOfMemory }
fn alignment_error() -> MemoryErrorKind { MemoryErrorKind.AlignmentError }
fn already_exists() -> MemoryErrorKind { MemoryErrorKind.AlreadyExists }
fn not_found() -> MemoryErrorKind { MemoryErrorKind.NotFound }
fn unsupported() -> MemoryErrorKind { MemoryErrorKind.Unsupported }
fn policy_violation() -> MemoryErrorKind { MemoryErrorKind.PolicyViolation }
"#,
    );
}

#[test]
fn unsafe_error_kind_has_six_canonical_constructors() {
    assert_success(
        r#"
fn null_pointer() -> UnsafeErrorKind { UnsafeErrorKind.NullPointer }
fn out_of_bounds() -> UnsafeErrorKind { UnsafeErrorKind.OutOfBounds }
fn invalid_alignment() -> UnsafeErrorKind { UnsafeErrorKind.InvalidAlignment }
fn use_after_free() -> UnsafeErrorKind { UnsafeErrorKind.UseAfterFree }
fn double_free() -> UnsafeErrorKind { UnsafeErrorKind.DoubleFree }
fn memory_leak() -> UnsafeErrorKind { UnsafeErrorKind.MemoryLeak }
"#,
    );
}

#[test]
fn error_kind_pattern_matching_is_exhaustive() {
    let report = typecheck_source(
        r#"
fn incomplete(kind: UnsafeErrorKind) -> int =
  match kind with
  | UnsafeErrorKind.NullPointer -> 0
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "pattern.exhaustiveness.missing"),
        "closed sumの分岐欠落を拒否すること: {:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn diagnostic_record_exposes_the_complete_public_shape() {
    assert_success(
        r#"
fn schema_version(value: Diagnostic) -> string { value.schema_version }
fn diagnostic_id(value: Diagnostic) -> Option<Uuid> { value.id }
fn severity_hint(value: Diagnostic) -> Option<SeverityHint> { value.severity_hint }
fn source_dsl(value: Diagnostic) -> Option<string> { value.source_dsl }
fn codes(value: Diagnostic) -> List<string> { value.codes }
fn location(value: Diagnostic) -> Option<Location> { value.location }
fn span_trace(value: Diagnostic) -> List<TraceFrame> { value.span_trace }
fn secondary(value: Diagnostic) -> List<SpanLabel> { value.secondary }
fn notes(value: Diagnostic) -> List<DiagnosticNote> { value.notes }
fn structured_hints(value: Diagnostic) -> List<StructuredHint> { value.structured_hints }
fn fixits(value: Diagnostic) -> List<FixIt> { value.fixits }
fn expected(value: Diagnostic) -> Option<ExpectationSummary> { value.expected }
fn recoverability(value: Diagnostic) -> Recoverability { value.recoverability }
fn timestamp(value: Diagnostic) -> Timestamp { value.timestamp }
"#,
    );
}

#[test]
fn diagnostic_nested_records_expose_canonical_fields() {
    assert_success(
        r#"
fn span_label_message(value: SpanLabel) -> Option<string> { value.message }
fn note_span(value: DiagnosticNote) -> Option<Span> { value.span }
fn structured_actions(value: StructuredHint) -> List<FixIt> { value.actions }
fn location_end_column(value: Location) -> int { value.end_column }
fn trace_span(value: TraceFrame) -> Span { value.span }
fn token_hint(value: ExpectedToken) -> Option<string> { value.hint }
fn expected_tokens(value: ExpectationSummary) -> List<ExpectedToken> { value.expected_tokens }
"#,
    );
}

#[test]
fn diagnostic_closed_sums_and_fixit_payloads_are_registered() {
    assert_success(
        r#"
fn severity() -> Severity { Severity.Warning }
fn domain() -> DiagnosticDomain { DiagnosticDomain.Parser }
fn severity_hint() -> SeverityHint { SeverityHint.Retry }
fn recoverability() -> Recoverability { Recoverability.Recoverable }
fn insert(span: Span, text: string) -> FixIt { FixIt.Insert(span, text) }
fn replace(span: Span, text: string) -> FixIt { FixIt.Replace(span, text) }
fn delete(span: Span) -> FixIt { FixIt.Delete(span) }
"#,
    );
}

#[test]
fn hint_and_uuid_are_string_aliases() {
    assert_success(
        r#"
fn hint_to_string(value: Hint) -> string { value }
fn string_to_hint(value: string) -> Hint { value }
fn uuid_to_string(value: Uuid) -> string { value }
fn string_to_uuid(value: string) -> Uuid { value }
"#,
    );
}

#[test]
fn diagnostic_builder_owner_cannot_be_finished_twice_or_reused() {
    assert_success(
        r#"
fn valid_transfer() -> int {
  let builder = std.errors.diagnostic.builder("transfer")
  let forwarded = builder
  let _ = forwarded.finish()
  0
}

fn valid_setter_transfer() -> int {
  let builder = std.errors.diagnostic.builder("setter transfer")
  let updated = std.errors.diagnostic.with_code(builder, "updated.code")
  let _ = std.errors.diagnostic.finish(updated)
  0
}

fn valid_exclusive_branch(flag: bool) -> int {
  let builder = std.errors.diagnostic.builder("branch transfer")
  let _ = if flag then {
    let _ = std.errors.diagnostic.finish(builder)
    0
  } else {
    let _ = std.errors.diagnostic.finish(builder)
    0
  }
  0
}

fn forward(builder: DiagnosticBuilder) -> DiagnosticBuilder { builder }

fn valid_return_transfer() -> int {
  let builder = std.errors.diagnostic.builder("return transfer")
  let returned = forward(builder)
  let _ = std.errors.diagnostic.finish(returned)
  0
}
"#,
    );

    let double_finish = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single use")
  let _ = builder.finish()
  let _ = builder.finish()
  0
}
"#,
    );
    assert!(
        double_finish
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "double finishを拒否すること: {:?}",
        double_finish.violations
    );

    let use_after_finish = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single use")
  let _ = std.errors.diagnostic.finish(builder)
  let _ = std.errors.diagnostic.with_code(builder, "late.code")
  0
}
"#,
    );
    assert!(
        use_after_finish
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "finish後の再利用を拒否すること: {:?}",
        use_after_finish.violations
    );

    let alias_reuse = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single owner")
  let forwarded = builder
  let _ = forwarded.finish()
  let _ = builder.finish()
  0
}
"#,
    );
    assert!(
        alias_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "alias経由の二重消費を拒否すること: {:?}",
        alias_reuse.violations
    );

    let parameter_reuse = typecheck_source(
        r#"
fn consume_twice(builder: DiagnosticBuilder) -> int {
  let _ = std.errors.diagnostic.finish(builder)
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        parameter_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "引数として受けたownerの二重消費を拒否すること: {:?}",
        parameter_reuse.violations
    );

    let call_transfer_reuse = typecheck_source(
        r#"
fn consume(builder: DiagnosticBuilder) -> int {
  let _ = std.errors.diagnostic.finish(builder)
  0
}

fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("call transfer")
  let _ = consume(builder)
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        call_transfer_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "関数引数へ移譲したownerの再利用を拒否すること: {:?}",
        call_transfer_reuse.violations
    );

    let branch_join_reuse = typecheck_source(
        r#"
fn invalid(flag: bool) -> int {
  let builder = std.errors.diagnostic.builder("branch join")
  let _ = if flag then {
    let _ = std.errors.diagnostic.finish(builder)
    0
  } else {
    0
  }
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        branch_join_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "一経路で消費されたownerの分岐後再利用を拒否すること: {:?}",
        branch_join_reuse.violations
    );
}
