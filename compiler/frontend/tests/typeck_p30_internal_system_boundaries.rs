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

fn has_unresolved(report: &TypecheckReport) -> bool {
    report
        .violations
        .iter()
        .any(|violation| violation.code == "language.scope.unresolved_ident")
}

#[test]
fn user_source_cannot_reference_nine_internal_system_runtime_apis() {
    for name in [
        "std.system.runtime.acquire_bridge",
        "std.system.runtime.execution_scope",
        "std.system.runtime.family_tag",
        "std.system.runtime.get_capability_registry",
        "std.system.runtime.get_default_scheduler",
        "std.system.runtime.register_bridge",
        "std.system.runtime.verify_capability",
        "std.system.runtime.verify_capability_stage",
        "std.system.runtime.verify_requirement_set",
    ] {
        let report = check(&format!("fn hidden() -> Unit {{ {name}() }}"));
        assert!(has_unresolved(&report), "{name}: {:?}", report.violations);
    }
}

#[test]
fn adjacent_public_runtime_apis_remain_visible_to_user_source() {
    let report = check("fn visible() -> PlatformInfo { std.system.runtime.platform_info() }");
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
