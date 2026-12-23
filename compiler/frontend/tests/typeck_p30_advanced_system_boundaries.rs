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
fn system_accepts_qualified_functions_and_inspect_aliases() {
    let report = check(
        r#"
use std.system.audit as Audit
use std.system.inspect as Inspect

fn filtered(event: AuditEvent, policy: AuditPolicy) -> Option<AuditEvent> !{audit} {
  Audit.apply_policy(event, policy)
}

fn canonical(scope: ExecutionMetricsScope, children: List<string>) -> ResourceLimitDigest {
  let nested: ExecutionMetricsScope = Inspect.execution_metrics_scope.sub_scope(scope, children)
  let _: MetricsRegistry = Inspect.execution_metrics_scope.registry(nested)
  Inspect.execution_metrics_scope.resolved_limits(nested)
}

fn compatibility(scope: ExecutionMetricsScope, children: List<string>) -> ResourceLimitDigest {
  let nested: ExecutionMetricsScope = Inspect.ExecutionMetricsScope.sub_scope(scope, children)
  let _: MetricsRegistry = Inspect.ExecutionMetricsScope.registry(nested)
  Inspect.ExecutionMetricsScope.resolved_limits(nested)
}
"#,
    );
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_eq!(report.violations.len(), 3);
    assert!(report
        .violations
        .iter()
        .all(|v| v.code == "api.deprecated_alias"));
}

#[test]
fn advanced_system_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow(event: AuditEvent, policy: AuditPolicy, scope: ExecutionMetricsScope) {
  let _ = apply_policy(event, policy)
  let _ = sub_scope(scope, ["child"])
}
"#,
    );
    assert!(!report.violations.is_empty());
}
