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
fn four_migration_types_enforce_generic_arity() {
    for name in ["BackupHandle", "MigrationCost", "MigrationError"] {
        let source = format!("fn bad(value: {name}<int>) -> int {{ 0 }}");
        assert!(
            codes(&check(&source)).contains(&"type.generic_arity_mismatch"),
            "{source}"
        );
    }
    for source in [
        "fn bad(value: MigrationPlan) -> int { 0 }",
        "fn bad(value: MigrationPlan<int, string>) -> int { 0 }",
    ] {
        assert!(
            codes(&check(source)).contains(&"type.generic_arity_mismatch"),
            "{source}"
        );
    }
}

#[test]
fn operation_generated_migration_types_reject_raw_record_literals() {
    for source in [
        "fn bad() -> BackupHandle { {} }",
        "fn bad() -> MigrationCost { {} }",
        "fn bad() -> MigrationError { {} }",
        "fn bad() -> MigrationPlan<int> { {} }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn estimate_migration_cost_returns_a_result_envelope() {
    let report = check(
        r#"
use std.db.migration as Migration
fn estimate(plan: MigrationPlan<Json>) -> Result<MigrationCost, MigrationError> {
  Migration.estimate_migration_cost(plan)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn estimate_migration_cost_rejects_the_legacy_direct_return_type() {
    let report = check(
        r#"
use std.db.migration as Migration
fn estimate(plan: MigrationPlan<Json>) -> MigrationCost {
  Migration.estimate_migration_cost(plan)
}
"#,
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}
