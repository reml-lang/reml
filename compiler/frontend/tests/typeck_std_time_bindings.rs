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
fn std_time_canonical_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
fn roundtrip(
  ts: Timestamp,
  fmt: TimeFormat,
  input: string
) -> Result<Timestamp, Diagnostic> {
  let _: Result<Timestamp, TimeError> = std.time.now()
  let _: Result<Instant, TimeError> = std.time.instant_now()
  let _: Result<string, Diagnostic> = std.time.format(ts, fmt)
  std.time.parse(input, fmt)
}

fn convert(ts: Timestamp) -> Result<Timestamp, TimeError> {
  match std.time.local() with
  | Err(error) -> Err(error)
  | Ok(from) -> match std.time.timezone("UTC") with
    | Err(error) -> Err(error)
    | Ok(to) -> std.time.convert_timezone(ts, from, to)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.time正準bindingで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn timestamp_rejects_construction_from_record_literals() {
    let report = typecheck_source(
        r#"
fn forged() -> Timestamp {
  { seconds: 0, nanos: 0 }
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "opaque Timestampをrecord literalで構築できないこと"
    );
}

#[test]
fn time_records_expose_only_public_fields() {
    let report = typecheck_source(
        r#"
fn fields(duration: Duration, error: TimeError, zone: Timezone) -> int {
  let _: int = duration.nanos
  let _: TimeErrorKind = error.kind
  let _: string = error.message
  let _: Option<Timestamp> = error.timestamp
  let _: Option<string> = error.timezone
  let _: Option<string> = error.format_pattern
  let _: Option<string> = error.locale
  let _: string = zone.name
  let _: Duration = zone.offset
  duration.seconds
}
fn format_kind(fmt: TimeFormat) -> int {
  match fmt with
  | TimeFormat.Rfc3339 -> 0
  | TimeFormat.Unix -> 1
  | TimeFormat.Custom(pattern) -> 2
}
fn error_kind(kind: TimeErrorKind) -> int {
  match kind with
  | TimeErrorKind.SystemClockUnavailable -> 0
  | TimeErrorKind.InvalidTimezone -> 1
  | TimeErrorKind.TimeOverflow -> 2
  | TimeErrorKind.InvalidFormat -> 3
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn time_records_reject_construction_from_raw_literals() {
    for source in [
        "fn forge() -> Duration { { seconds: 0, nanos: 2000000000 } }",
        "fn forge(d: Duration) -> Timezone { { name: \"fake\", offset: d } }",
        r#"fn forge() -> TimeError {
          { kind: TimeErrorKind.InvalidFormat, message: "fake",
            timestamp: None, timezone: None, format_pattern: None, locale: None }
        }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            report.violations.iter().any(|v| v.code == "type.mismatch"),
            "operation生成専用型を偽造できないこと: {:?}",
            report.violations
        );
    }
}

#[test]
fn time_error_hides_internal_metadata() {
    let report = typecheck_source("fn hidden(error: TimeError) -> string { error.platform }");
    assert!(!report.violations.is_empty());
}

#[test]
fn time_format_aliases_preserve_payload_types() {
    for (variant, arguments) in [("Rfc3339", ""), ("Unix", ""), ("Custom", "(\"yyyy\")")] {
        let canonical = format!("TimeFormat.{variant}");
        for spelling in [variant, canonical.as_str()] {
            let source = format!(
                "fn value() -> TimeFormat = {spelling}{arguments}\n\
                 fn check(value: TimeFormat) -> int {{\n\
                   match value {{ | {spelling}{arguments} -> 42 | _ -> 7 }}\n\
                 }}"
            );
            let report = typecheck_source(&source);
            let expected_warnings = if spelling == canonical { 0 } else { 2 };
            assert_eq!(
                report.violations.len(),
                expected_warnings,
                "{source}: {:?}",
                report.violations
            );
            assert!(report.can_publish_mir());
            for warning in report.violations {
                assert_eq!(warning.code, "api.deprecated_alias");
                assert!(warning.message.contains(&canonical));
                let span = warning.span.expect("互換表記の位置");
                assert_eq!(&source[span.start as usize..span.end as usize], spelling);
            }
        }

        let legacy = ParserDriver::parse(&format!(
            "fn value() -> TimeFormat = TimeFormat::{variant}{arguments}\n\
             fn check(value: TimeFormat) -> int {{\n\
               match value {{ | TimeFormat::{variant}{arguments} -> 42 | _ -> 7 }}\n\
             }}"
        ));
        assert_eq!(
            legacy
                .diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.code.as_deref() == Some("language.path.legacy_selection_separator")
                })
                .count(),
            2,
            "{:?}",
            legacy.diagnostics
        );
    }
    for spelling in ["Custom", "TimeFormat.Custom"] {
        let invalid = typecheck_source(&format!("fn value() -> TimeFormat = {spelling}(123)"));
        assert!(invalid.violations.iter().any(|v| v.code == "type.mismatch"));
    }
}

#[test]
fn user_declarations_and_import_renames_do_not_trigger_time_alias_warnings() {
    let report = typecheck_source(
        r#"
use std.text.unicode.grapheme.{display_width as Custom}

fn Unix() -> int = 42
fn number() -> int = Unix()
fn width() -> int = Custom("abc")
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_time_arithmetic_and_deadlines_preserve_full_signatures() {
    let report = typecheck_source(
        r#"
fn arithmetic(instant: Instant, timestamp: Timestamp, delta: Duration) -> Ordering {
  let _: Result<Instant, TimeError> = std.time.add(instant, delta)
  let _: Result<Timestamp, TimeError> = std.time.add_timestamp(timestamp, delta)
  std.time.compare(instant, instant)
}
fn units(value: int) -> Result<Duration, TimeError> {
  let _: TimeUnit = TimeUnit.Nanoseconds
  std.time.duration(value, TimeUnit.Microseconds)
}
fn deadline_ops(delta: Duration, deadline: Deadline, since: Instant) -> Result<Duration, TimeError> {
  let _: Result<Deadline, TimeError> = std.time.deadline.after(delta)
  let _: Result<bool, TimeError> = std.time.deadline.has_expired(deadline)
  let _: Result<Duration, TimeError> = std.time.elapsed(since)
  std.time.deadline.remaining(deadline)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn time_unit_is_a_closed_sum_with_four_constructors() {
    let report = typecheck_source(
        r#"
fn unit_tag(unit: TimeUnit) -> int {
  match unit with
  | TimeUnit.Seconds -> 0
  | TimeUnit.Milliseconds -> 1
  | TimeUnit.Microseconds -> 2
  | TimeUnit.Nanoseconds -> 3
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_time_rejects_draft_default_clock_arguments() {
    let report = typecheck_source(
        "fn bad(delta: Duration, clock: int) { std.time.deadline.after(delta, clock) }",
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn portable_time_second_slice_preserves_existing_identities_and_explicit_cancellation() {
    let report = typecheck_source(
        r#"
fn clocks() -> Result<Timestamp, TimeError> {
  let _: Result<Instant, TimeError> = std.time.instant_now()
  std.time.now()
}
fn waits(duration: Duration, deadline: Deadline, cancellation: Cancellation) -> Result<(), AsyncError> {
  let _: Result<(), AsyncError> = std.time.sleep(duration, cancellation)
  std.time.sleep_until(deadline, cancellation)
}
fn timer_value(duration: Duration) -> Result<Timer, TimeError> {
  std.time.timer(duration)
}
fn fake(start: Instant, clock: FakeClock, duration: Duration) -> Result<(), TimeError> {
  let _: Result<FakeClock, TimeError> = std.time.testing.fake_clock(start)
  std.time.testing.advance(clock, duration)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(clock: int) { std.time.instant_now(clock) }",
        "fn bad(duration: Duration) { std.time.sleep(duration) }",
        "fn bad(duration: Duration, options: int) { std.time.timer(duration, options) }",
    ] {
        assert!(!typecheck_source(source).violations.is_empty());
    }
}
