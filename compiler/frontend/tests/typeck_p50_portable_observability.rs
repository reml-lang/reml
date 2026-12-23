use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirExprKind;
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
fn eight_portable_observability_apis_accept_signatures_and_builtin_witnesses() {
    let report = check(
        r#"
fn debug(message: string) -> Result<(), LogError> !{observe} { std.observability.log.debug(message) }
fn emit(value: LogEvent) -> Result<(), LogError> !{observe} { std.observability.log.emit(value) }
fn attach_error(value: LogEvent, failure: string) -> Result<LogEvent, LogError> { std.observability.log.error(value, failure) }
fn make(level: LogLevel, message: string) -> Result<LogEvent, LogError> { std.observability.log.event(level, message) }
fn attach_field(value: LogEvent, key: string, field_value: Json) -> Result<LogEvent, LogError> { std.observability.log.field(value, key, field_value) }
fn flush(deadline: Deadline) -> Result<(), LogError> !{observe, io_async} { std.observability.log.flush(deadline) }
fn info(message: string) -> Result<(), LogError> !{observe} { std.observability.log.info(message) }
fn warn(message: string) -> Result<(), LogError> !{observe} { std.observability.log.warn(message) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.observability.log.debug",
        "std.observability.log.emit",
        "std.observability.log.error",
        "std.observability.log.event",
        "std.observability.log.field",
        "std.observability.log.flush",
        "std.observability.log.info",
        "std.observability.log.warn",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(report
            .mir
            .functions
            .iter()
            .flat_map(|function| &function.exprs)
            .any(|expr| expr.std_api_id == Some(id)));
    }
}

#[test]
fn portable_observability_rejects_invalid_types_and_noncanonical_witnesses() {
    for source in [
        "fn bad(value: int) -> Result<(), LogError> !{observe} { std.observability.log.info(value) }",
        "fn bad(value: string, message: string) -> Result<LogEvent, LogError> { std.observability.log.event(value, message) }",
        "fn bad(value: LogEvent, key: string, other: LogEvent) -> Result<LogEvent, LogError> { std.observability.log.field(value, key, other) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}

#[test]
fn portable_observability_borrows_builder_inputs() {
    let report = check(
        r#"
fn reuse(value: LogEvent, key: string, json: Json) -> Result<LogEvent, LogError> {
  let _ = std.observability.log.field(value, key, json)
  std.observability.log.field(value, key, json)
}
"#,
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}

#[test]
fn log_level_import_alias_lowers_to_the_canonical_constructor() {
    let report = check(
        r#"
use std.observability.log.{LogLevel as Level}

fn info() -> LogLevel { Level.Info }
fn inspect(level: Level) -> int {
  match level with
  | Level.Info -> 42
  | _ -> 0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(report.mir.functions.iter().flat_map(|f| &f.exprs).any(|expr| {
        matches!(&expr.kind, MirExprKind::Identifier { ident, .. } if ident.name == "LogLevel::Info")
    }));
}
