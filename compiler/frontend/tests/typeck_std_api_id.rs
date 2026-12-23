use reml_api_ids::StdApiId;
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

#[test]
fn canonical_path_and_import_alias_resolve_to_the_same_std_api_id() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> int {
  let _: Parser<int> = std.parse.ok(1)
  let _: Parser<int> = Parse.ok(2)
  0
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "型検査違反がないこと: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );

    let expected = StdApiId::from_canonical_path("std.parse.ok");
    let observed = report
        .mir
        .functions
        .iter()
        .flat_map(|function| function.exprs.iter())
        .filter(|expr| expr.std_api_id == Some(expected))
        .count();
    assert!(
        observed >= 4,
        "2つの呼び出しとcalleeが同一IDを保持すること: observed={observed}"
    );
}

#[test]
fn user_defined_functions_do_not_receive_std_api_ids() {
    let report = typecheck_source(
        r#"
fn identity(value: int) -> int { value }
fn main() -> int { identity(1) }
"#,
    );
    assert!(report.violations.is_empty());
    assert!(report
        .mir
        .functions
        .iter()
        .flat_map(|function| function.exprs.iter())
        .all(|expr| expr.std_api_id.is_none()));
}

#[test]
fn ffi_alias_and_receiver_preserve_canonical_ids_and_fixed_scalar_types() {
    let report = typecheck_source(
        r#"
use std.interop.c
use std.interop.c.dsl as ffi
use std.interop.ffi as Typed

fn call(value: float) -> Result<float, FfiError> = effect {ffi, unsafe} {
  let lib = try ffi.bind_library("libm")
  let sig = ffi.fn_sig([ffi.double], ffi.double, false)
  let raw = try lib.bind_fn("cos", sig)
  let _ = try ffi.ffi_library.bind_fn(lib, "cos", sig)
  let _ = try ffi.FfiLibrary.bind_fn(lib, "cos", sig)
  Typed.call(raw, value)
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .all(|violation| violation.code == "api.deprecated_alias"),
        "FFI scalar sliceが型検査を通ること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    for path in [
        "std.interop.c.dsl.double",
        "std.interop.c.dsl.ffi_library.bind_fn",
        "std.interop.ffi.call",
    ] {
        let expected = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(expected)),
            "{path}のcanonical IDがMIRへ残ること"
        );
    }
}

#[test]
fn canonical_snake_case_and_legacy_pascal_case_system_names_share_std_api_ids() {
    let report = typecheck_source(
        r#"
fn config_paths(format: ConfigFormat) -> ConfigCompatibility {
  let _ = std.system.config.config_compatibility.default()
  let _ = std.system.config.ConfigCompatibility.default()
  let _ = std.system.config.ConfigCompatibility.stable(format)
  std.system.config.config_compatibility.stable(format)
}

fn inspect_paths(scope: ExecutionMetricsScope, children: List<string>) -> ResourceLimitDigest {
  let _ = std.system.inspect.execution_metrics_scope.sub_scope(scope, children)
  let _ = std.system.inspect.ExecutionMetricsScope.sub_scope(scope, children)
  let _ = std.system.inspect.execution_metrics_scope.registry(scope)
  let _ = std.system.inspect.ExecutionMetricsScope.registry(scope)
  let _ = std.system.inspect.ExecutionMetricsScope.resolved_limits(scope)
  std.system.inspect.execution_metrics_scope.resolved_limits(scope)
}

fn plugin_paths(payload: bytes) -> Result<bytes, PluginInvokeError> {
  let _ = std.system.runtime.Plugin.invoke("plugin.demo", "legacy", payload)
  std.system.runtime.plugin.invoke("plugin.demo", "canonical", payload)
}
"#,
    );
    assert!(
        report.can_publish_mir(),
        "system name migration sliceが型検査を通ること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(report.violations.len(), 6);
    assert!(report
        .violations
        .iter()
        .all(|v| v.code == "api.deprecated_alias"));
    for path in [
        "std.system.config.config_compatibility.default",
        "std.system.config.config_compatibility.stable",
        "std.system.inspect.execution_metrics_scope.sub_scope",
        "std.system.inspect.execution_metrics_scope.registry",
        "std.system.inspect.execution_metrics_scope.resolved_limits",
        "std.system.runtime.plugin.invoke",
    ] {
        let expected = StdApiId::from_canonical_path(path);
        let observed = report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter(|expr| expr.std_api_id == Some(expected))
            .count();
        assert!(
            observed >= 4,
            "{path}の正準名と旧名が同じcanonical IDを保持すること: observed={observed}"
        );
    }
}

#[test]
fn canonical_snake_case_and_legacy_pascal_case_grapheme_names_share_std_api_ids() {
    let report = typecheck_source(
        r#"
fn grapheme_paths(text: string) -> int {
  let _ = std.text.unicode.grapheme.graphemes(text)
  let _ = std.text.unicode.Grapheme.graphemes(text)
  let _ = std.text.unicode.grapheme.display_width(text)
  std.text.unicode.Grapheme.display_width(text)
}
"#,
    );
    assert!(
        report.can_publish_mir(),
        "text grapheme name migration sliceが型検査を通ること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(report.violations.len(), 2);
    assert!(report
        .violations
        .iter()
        .all(|v| v.code == "api.deprecated_alias"));
    for path in [
        "std.text.unicode.grapheme.graphemes",
        "std.text.unicode.grapheme.display_width",
    ] {
        let expected = StdApiId::from_canonical_path(path);
        let observed = report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter(|expr| expr.std_api_id == Some(expected))
            .count();
        assert!(
            observed >= 4,
            "{path}の正準名と旧名が同じcanonical IDを保持すること: observed={observed}"
        );
    }
}

#[test]
fn canonical_upper_snake_case_and_legacy_title_case_path_constants_share_std_api_ids() {
    let report = typecheck_source(
        r#"
use std.path as Path

fn path_style_constants() -> PathStyle {
  let _ = Path.NATIVE
  let _ = Path.Native
  let _ = Path.POSIX
  let _ = Path.Posix
  let _ = Path.WINDOWS
  Path.Windows
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "path constant name migration sliceが型検査を通ること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    for path in ["std.path.NATIVE", "std.path.POSIX", "std.path.WINDOWS"] {
        let expected = StdApiId::from_canonical_path(path);
        let observed = report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter(|expr| expr.std_api_id == Some(expected))
            .count();
        assert!(
            observed >= 2,
            "{path}の正準名と旧名が同じcanonical IDを保持すること: observed={observed}"
        );
    }
}
