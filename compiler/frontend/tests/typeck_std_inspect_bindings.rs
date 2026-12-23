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
fn std_inspect_execution_metrics_scope_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.inspect.ExecutionMetricsScope

fn inspect_scope(scope: ExecutionMetricsScope, children: List<string>) -> ResourceLimitDigest {
  let nested: ExecutionMetricsScope = std.system.inspect.execution_metrics_scope.sub_scope(scope, children)
  let _: MetricsRegistry = std.system.inspect.execution_metrics_scope.registry(nested)
  std.system.inspect.execution_metrics_scope.resolved_limits(nested)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.inspect binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_inspect_execution_metrics_scope_legacy_aliases_are_typechecked() {
    let report = typecheck_source(
        r#"
fn inspect_legacy(scope: ExecutionMetricsScope, children: List<string>) -> ResourceLimitDigest {
  let nested = std.system.inspect.ExecutionMetricsScope.sub_scope(scope, children)
  let _ = std.system.inspect.ExecutionMetricsScope.registry(nested)
  std.system.inspect.ExecutionMetricsScope.resolved_limits(nested)
}
"#,
    );
    assert!(
        report.can_publish_mir(),
        "legacy aliases: {:?}",
        report.violations
    );
    assert_eq!(report.violations.len(), 3);
    assert!(report
        .violations
        .iter()
        .all(|v| v.code == "api.deprecated_alias"));
}
