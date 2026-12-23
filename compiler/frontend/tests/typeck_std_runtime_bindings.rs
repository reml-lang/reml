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
fn std_runtime_platform_capability_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.runtime as Runtime

fn runtime_profile(
  cap: RuntimeCapability,
  target: TargetCapability
) -> Result<string, Diagnostic> {
  let info: PlatformInfo = Runtime.platform_info()
  let _: Set<RuntimeCapability> = Runtime.platform_capabilities()
  let _: Set<string> = Runtime.platform_features()
  let _: Set<RuntimeCapability> = Runtime.runtime_capabilities()
  let _: Option<CapabilityDescriptor> = Runtime.describe(cap)
  let _: Result<(), CapabilityCheckError> = Runtime.check_capability(cap, StageId.Stable, "native")
  let _: Set<TargetCapability> = Runtime.target_capabilities()
  let _: bool = Runtime.has_capability(cap)
  let _: bool = Runtime.has_target_capability(target)
  let _: string = Runtime.capability_name(target)
  let _: Option<string> = Runtime.platform_variant()
  Ok(Runtime.capability_name(target))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.runtime binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_runtime_plugin_invoke_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.runtime as Runtime
use std.text as Text

fn invoke_echo() -> Result<bytes, PluginInvokeError> {
  Runtime.plugin.invoke(
    "plugin.demo.runtime_smoke",
    "plugin.echo",
    Text.utf8.encode("hello")
  )
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Plugin.invoke binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_runtime_plugin_invoke_legacy_alias_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.runtime as Runtime

fn invoke_legacy(payload: bytes) -> Result<bytes, PluginInvokeError> {
  Runtime.Plugin.invoke("plugin.demo", "plugin.echo", payload)
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(
        report
            .violations
            .iter()
            .map(|issue| issue.code)
            .collect::<Vec<_>>(),
        ["api.deprecated_alias"]
    );
}

#[test]
fn std_runtime_public_bridge_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.runtime as Runtime

fn bridge_flow(id: RuntimeBridgeId) -> Option<RuntimeBridgeDescriptor> {
  Runtime.describe_bridge(id)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.runtime bridge/scope binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_runtime_internal_operations_are_not_public_bindings() {
    let report = typecheck_source(
        r#"
use std.system.runtime as Runtime
fn internal_flow(
  id: CapabilityId,
  requirement: StageRequirement,
  contract: CapabilityRequirementSet,
  descriptor: RuntimeBridgeDescriptor
) -> Unit {
  let _ = Runtime.verify_capability(id)
  let _ = Runtime.verify_capability_stage(id, requirement)
  let _ = Runtime.verify_requirement_set(contract)
  let _ = Runtime.register_bridge(descriptor)
  ()
}
"#,
    );

    let messages = report
        .violations
        .iter()
        .filter(|violation| violation.code == "language.scope.unresolved_ident")
        .map(|violation| violation.message.as_str())
        .collect::<Vec<_>>();
    for path in [
        "std.system.runtime.verify_capability",
        "std.system.runtime.verify_capability_stage",
        "std.system.runtime.verify_requirement_set",
        "std.system.runtime.register_bridge",
    ] {
        assert!(
            messages.iter().any(|message| message.contains(path)),
            "{path}"
        );
    }
}
