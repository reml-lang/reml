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
fn std_audit_emit_gate_contract_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.audit as Audit

fn emit_bridge_audit(diag: Diagnostic, sink: AuditSink) -> Result<(), AuditError> !{audit} =
  Audit.emit(diag, sink)

fn main() -> int { 0 }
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
