use reml_api_ids::StdApiId;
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
fn eight_portable_system_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn audit_emit(diag: Diagnostic, sink: AuditSink) -> Result<(), AuditError> !{audit} { std.system.audit.emit(diag, sink) }
fn audit_context(event: AuditEvent, context: AuditContext) -> AuditEvent { std.system.audit.with_context(event, context) }
fn audit_policy(event: AuditEvent, policy: AuditPolicy) -> Option<AuditEvent> !{audit} { std.system.audit.apply_policy(event, policy) }
fn config_profile(name: string) -> Result<ConfigCompatibility, Diagnostic> { std.system.config.compatibility_profile(name) }
fn config_stage(format: ConfigFormat, stage: Stage) -> ConfigCompatibility { std.system.config.compatibility_profile_for_stage(format, stage) }
fn config_default() -> ConfigCompatibility { std.system.config.config_compatibility.default() }
fn config_compare<T>(old: T, next: T, schema: Schema<T>) -> Result<ConfigComparison<T>, Diagnostic> { std.system.config.compare(old, next, schema) }
fn config_apply<T>(value: T, patch: ConfigPatch<T>, schema: Schema<T>) -> Result<T, Diagnostic> !{config} { std.system.config.apply_diff(value, patch, schema) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.system.audit.apply_policy",
        "std.system.audit.emit",
        "std.system.audit.with_context",
        "std.system.config.apply_diff",
        "std.system.config.compare",
        "std.system.config.compatibility_profile",
        "std.system.config.compatibility_profile_for_stage",
        "std.system.config.config_compatibility.default",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}"
        );
    }
}

#[test]
fn portable_system_rejects_legacy_emit_shape_and_invalid_config_type() {
    for source in [
        r#"fn bad() !{audit} { std.system.audit.emit("legacy") }"#,
        r#"fn bad(format: ConfigFormat) -> ConfigCompatibility { std.system.config.compatibility_profile_for_stage(format, format) }"#,
        r#"fn bad<T>(value: T, schema: Schema<T>) -> Result<ConfigComparison<T>, Diagnostic> { std.system.config.compare(value, schema, schema) }"#,
        r#"fn bad(value: string, patch: ConfigPatch<int>, schema: Schema<string>) -> Result<string, Diagnostic> !{config} { std.system.config.apply_diff(value, patch, schema) }"#,
        r#"fn legacy(value: int, diff: ChangeSet, schema: Schema<int>) -> Result<int, Diagnostic> !{config} { std.system.config.apply_diff(value, diff, schema) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
