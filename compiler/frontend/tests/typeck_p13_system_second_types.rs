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

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn audit_and_config_types_are_nongeneric() {
    for name in [
        "AuditPolicy",
        "AuditSink",
        "AuditLevel",
        "AuditError",
        "AuditErrorKind",
        "CompatibilityLayer",
        "ConfigCompatibility",
        "ConfigFormat",
        "ConfigSource",
        "DuplicateKeyPolicy",
        "KeyPolicy",
    ] {
        let source = format!("fn bad(value: {name}<int>) -> int {{ 0 }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn audit_records_and_function_aliases_preserve_their_public_shapes() {
    let report = check(
        r#"
fn make_policy(level: AuditLevel, include_patterns: List<string>, exclude_patterns: List<string>, retention_days: Option<u32>, anonymize_pii: bool) -> AuditPolicy {
  { level: level, include_patterns: include_patterns, exclude_patterns: exclude_patterns, retention_days: retention_days, anonymize_pii: anonymize_pii }
}
fn policy_level(value: AuditPolicy) -> AuditLevel { value.level }
fn make_error(kind: AuditErrorKind, message: string) -> AuditError { { kind: kind, message: message } }
fn error_message(value: AuditError) -> string { value.message }
fn sink_identity(value: AuditSink) -> fn(Diagnostic) -> Result<(), AuditError> { value }
fn sink_alias(value: fn(Diagnostic) -> Result<(), AuditError>) -> AuditSink { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: AuditPolicy) !{write} { value.anonymize_pii =  false }",
        "fn bad(value: AuditError) !{write} { value.message =  value.message }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn config_records_preserve_named_identity_with_leading_trivia() {
    let report = check(
        r#"
fn make_compat(trivia: ConfigTriviaProfile, trailing_comma: TrailingCommaMode, unquoted_key: KeyPolicy, duplicate_key: DuplicateKeyPolicy, number: NumberCompatibility, feature_guard: Set<string>) -> ConfigCompatibility {
  { trivia: trivia, trailing_comma: trailing_comma, unquoted_key: unquoted_key, duplicate_key: duplicate_key, number: number, feature_guard: feature_guard }
}
fn trivia(value: ConfigCompatibility) -> ConfigTriviaProfile { value.trivia }
fn make_layer(compatibility: ConfigCompatibilityOverrides, profile_label: Option<string>) -> CompatibilityLayer { { compatibility: compatibility, profile_label: profile_label } }
fn layer_compatibility(value: CompatibilityLayer) -> ConfigCompatibilityOverrides { value.compatibility }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let mutation =
        check("fn bad(value: ConfigCompatibility) !{write} { value.trivia =  value.trivia }");
    assert!(
        codes(&mutation).contains(&"language.record.immutable_assignment"),
        "{:?}",
        mutation.violations
    );
    let missing = check(
        "fn bad(value: ConfigCompatibility) -> CompatibilityLayer { { compatibility: value } }",
    );
    assert!(
        codes(&missing).contains(&"type.mismatch"),
        "{:?}",
        missing.violations
    );
}

#[test]
fn audit_and_config_expose_21_canonical_constructors() {
    let report = check(
        r#"
fn a0() -> AuditLevel { AuditLevel.Off } fn a1() -> AuditLevel { AuditLevel.Error }
fn a2() -> AuditLevel { AuditLevel.Warning } fn a3() -> AuditLevel { AuditLevel.Info }
fn a4() -> AuditLevel { AuditLevel.Debug } fn a5() -> AuditLevel { AuditLevel.Trace }
fn e0() -> AuditErrorKind { AuditErrorKind.Transport } fn e1() -> AuditErrorKind { AuditErrorKind.Encoding }
fn e2() -> AuditErrorKind { AuditErrorKind.PolicyViolation }
fn f0() -> ConfigFormat { ConfigFormat.Json } fn f1() -> ConfigFormat { ConfigFormat.Toml }
fn s0() -> ConfigSource { ConfigSource.Cli } fn s1() -> ConfigSource { ConfigSource.Env }
fn s2() -> ConfigSource { ConfigSource.Manifest } fn s3() -> ConfigSource { ConfigSource.Default }
fn d0() -> DuplicateKeyPolicy { DuplicateKeyPolicy.Error } fn d1() -> DuplicateKeyPolicy { DuplicateKeyPolicy.LastWriteWins }
fn d2() -> DuplicateKeyPolicy { DuplicateKeyPolicy.CollectAll }
fn k0() -> KeyPolicy { KeyPolicy.Forbid } fn k1() -> KeyPolicy { KeyPolicy.AllowAlpha }
fn k2() -> KeyPolicy { KeyPolicy.AllowAlphaNumeric }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> ConfigFormat { ConfigFormat.Yaml }",
        "fn bad() -> ConfigSource { ConfigCompatibilitySource.Cli }",
        "fn bad(value: int) -> KeyPolicy { value }",
        "fn bad(value: ConfigFormat) -> ConfigSource { value }",
    ] {
        let report = check(source);
        assert!(
            codes(&report)
                .iter()
                .any(|code| matches!(*code, "language.scope.unresolved_ident" | "type.mismatch")),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn closed_audit_and_config_sum_types_require_exhaustive_matches() {
    for source in [
        "fn bad(value: ConfigFormat) -> int { match value with | ConfigFormat.Json -> 0 }",
        "fn bad(value: ConfigSource) -> int { match value with | ConfigSource.Cli -> 0 }",
        "fn bad(value: AuditLevel) -> int { match value with | AuditLevel.Off -> 0 }",
        "fn bad(value: AuditErrorKind) -> int { match value with | AuditErrorKind.Transport -> 0 }",
        "fn bad(value: DuplicateKeyPolicy) -> int { match value with | DuplicateKeyPolicy.Error -> 0 }",
        "fn bad(value: KeyPolicy) -> int { match value with | KeyPolicy.Forbid -> 0 }",
    ] {
        let report = check(source);
        assert!(codes(&report).contains(&"pattern.exhaustiveness.missing"), "{source}: {:?}", report.violations);
    }
}
