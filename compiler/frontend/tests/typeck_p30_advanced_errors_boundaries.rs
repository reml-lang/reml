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
fn with_domain_accepts_qualified_calls_and_member_calls() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

fn canonical() -> Diagnostic {
  let base = Diag.builder("config mismatch")
  let configured = Diag.with_domain(base, DiagnosticDomain.Config)
  Diag.finish(configured)
}

fn member() -> Diagnostic {
  Diag.builder("parser mismatch")
    .with_domain(DiagnosticDomain.Parser)
    .finish()
}
"#,
    );
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "{:?}",
        report.violations
    );
}

#[test]
fn with_domain_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow(builder: DiagnosticBuilder, domain: DiagnosticDomain) -> DiagnosticBuilder {
  with_domain(builder, domain)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn with_domain_rejects_reuse_of_the_original_builder() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

fn invalid() -> Diagnostic {
  let base = Diag.builder("single owner")
  let _ = Diag.with_domain(base, DiagnosticDomain.Runtime)
  Diag.finish(base)
}
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "ownership.unique.use_after_move"));
    assert!(!report.can_publish_mir());
}
