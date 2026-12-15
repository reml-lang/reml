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
fn std_diagnostics_builder_and_emit_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.errors.diagnostic as Diag
use std.system.diagnostics as SysDiag

fn build_and_emit() {
  let base = Diag.builder("config mismatch")
  let coded = Diag.with_code(base, "config.compat.mismatch")
  let hinted = Diag.add_hint(coded, Diag.hint_text("check manifest compatibility"))
  let diagnostic = Diag.finish(hinted)
  SysDiag.emit(diagnostic)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std diagnostics canonical binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_diagnostic_from_error_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.errors.diagnostic as Diag

fn parse_diagnostic() {
  let _: Diagnostic = Diag.from_error("stream failed")
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Diag.from_error の型検査が通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_diagnostics_attach_audit_bridge_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.errors.diagnostic as Diag
use std.system.diagnostics as SysDiag
use std.system.audit.{AuditEnvelope as Envelope}
use std.collections.list as List
use std.collections.map as Map
use std.encode.json as Json

fn build_audit_envelope() -> Envelope {
  let change_set = List.singleton(("kind", Json.string("config.patch")))
  let metadata = List.singleton(("audit.id", Json.string("diag-audit-1")))
    |> List.push_back(("audit.source", Json.string("diagnostic.attach_audit")))
  Envelope {
    audit_id: Some("diag-audit-1"),
    change_set: Some(Json.object(Map.from_list(change_set))),
    capability: Some("audit"),
    metadata: Map.from_list(metadata),
  }
}

fn build_diagnostic() -> Diagnostic {
  let envelope = build_audit_envelope()
  Diag.builder("attach audit bridge")
    .with_code("diagnostics.attach_audit")
    .attach_audit(envelope)
    .finish()
}

fn main() -> Int {
  SysDiag.emit(build_diagnostic())
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std diagnostics attach_audit binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
