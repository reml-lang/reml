use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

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
fn std_audit_emit_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.audit as Audit

fn emit_audit(diag: Diagnostic, sink: AuditSink) -> Result<(), AuditError> !{audit} =
  Audit.emit(diag, sink)
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Audit.emit binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_audit_practical_emit_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_system_audit/emit/canonical.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "std.system.audit emit practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_audit_envelope_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_system_audit/stage_tag_capture.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "std.system.audit envelope practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_audit_emit_gate_contract_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.audit as Audit

fn emit_bridge_audit(diag: Diagnostic, sink: AuditSink) -> Result<(), AuditError> !{audit} =
  Audit.emit(diag, sink)

fn main() -> Int { 0 }
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.audit emit gate contract で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn audit_emit_rejects_the_legacy_text_bridge_shape() {
    let report = typecheck_source(
        r#"
use std.system.audit as Audit

fn bad() !{audit} = Audit.emit("runtime.bridge.registered")
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "旧Str -> Unit形状をcanonical emitとして受理してはならない"
    );
}
