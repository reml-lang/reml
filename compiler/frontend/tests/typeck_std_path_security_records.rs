use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport, TypecheckStatus};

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
fn security_policy_uses_canonical_fields_for_construction_and_access() {
    let report = typecheck_source(
        r#"
fn policy(roots: List<PathBuf>) -> SecurityPolicy {
  SecurityPolicy { allowed_roots: roots, allow_relative: true, allow_symlinks: false }
}
fn relative(policy: SecurityPolicy) -> bool { policy.allow_relative }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "正準fieldが無警告で型検査できること: {:?}",
        report.violations
    );
}

#[test]
fn allow_traversal_normalizes_to_allow_relative_with_a_warning() {
    let report = typecheck_source(
        r#"
fn policy(roots: List<PathBuf>) -> SecurityPolicy {
  SecurityPolicy { allowed_roots: roots, allow_traversal: true, allow_symlinks: false }
}
fn relative(policy: SecurityPolicy) -> bool { policy.allow_traversal }
"#,
    );
    assert_eq!(
        report.status,
        TypecheckStatus::Success,
        "{:?}",
        report.violations
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "stdlib.field.deprecated")
            .count(),
        2,
        "互換aliasのliteralとfield accessを共に診断すること: {:?}",
        report.violations
    );
    assert!(report.is_success(), "互換warningはMIR公開を妨げないこと");
    let typed = serde_json::to_string(&report.typed_module).expect("typed module JSON");
    assert!(typed.contains("allow_relative"));
    assert!(!typed.contains("allow_traversal"), "typed module: {typed}");
}

#[test]
fn path_security_error_exposes_fields_but_rejects_literal_construction() {
    let fields = typecheck_source(
        r#"
fn kind(error: PathSecurityError) -> PathSecurityErrorKind { error.kind }
fn message(error: PathSecurityError) -> string { error.message }
fn path(error: PathSecurityError) -> Option<PathBuf> { error.path }
fn reason(error: PathSecurityError) -> string { error.reason }
"#,
    );
    assert!(fields.violations.is_empty(), "公開4 fieldを読めること");

    let forged = typecheck_source(
        r#"
fn invalid() -> PathSecurityError {
  { kind: InvalidInput, message: "invalid", path: None, reason: "invalid_input" }
}
"#,
    );
    assert!(
        forged
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "operation-produced nominal errorをliteralから偽造できないこと"
    );
}
