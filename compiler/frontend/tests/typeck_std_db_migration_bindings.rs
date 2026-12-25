use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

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
fn std_db_migration_planning_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.db.migration as Migration
use std.encode.schema as Schema

fn validate_migration_json(
  old: Schema<Json>,
  next_schema: Schema<Json>
) -> Result<MigrationPlan<Json>, MigrationError> {
  Migration.validate_migration(old, next_schema)
}

fn estimate_migration_cost_json(plan: MigrationPlan<Json>) -> Result<MigrationCost, MigrationError> {
  Migration.estimate_migration_cost(plan)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.db.migration planning binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_db_migration_safety_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.db.migration as Migration

fn backup_before_migration_json(
  schema: Schema<Json>,
  data: Json,
  backup_path: Path
) -> Result<BackupHandle, MigrationError> {
  Migration.backup_before_migration(schema, data, backup_path)
}

fn rollback_migration_json(backup: BackupHandle) -> Result<Json, MigrationError> {
  Migration.rollback_migration(backup)
}

fn verify_migration_json(
  old_data: Json,
  new_data: Json,
  schema: Schema<Json>
) -> Result<(), ValidationError> {
  Migration.verify_migration(old_data, new_data, schema)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.db.migration safety binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_db_migration_summary_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.db.migration as Migration
use std.encode.schema as Schema

fn render_summary_markdown(old: Schema<Json>, next_schema: Schema<Json>) -> string {
  let diff = Schema.plan(old, next_schema)
  Migration.render_summary(diff, OutputFormat.Markdown)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.db.migration summary binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_db_migration_diff_to_table_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.db.migration as Migration
use std.encode.schema as Schema

fn diff_to_table_value(old: Schema<Json>, next_schema: Schema<Json>) -> Table<string, Json> {
  let diff = Schema.plan(old, next_schema)
  Migration.diff_to_table(diff)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.db.migration diff_to_table binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn migration_errors_do_not_expose_fields() {
    let report = typecheck_source(
        r#"
use std.db.migration as Migration
use std.encode.schema as Schema

fn describe(old: Schema<Json>, next_schema: Schema<Json>) -> string {
  match Migration.validate_migration(old, next_schema) with
  | Ok(_) -> ""
  | Err(error) -> error.message
}
"#,
    );
    let codes: Vec<_> = report.violations.iter().map(|v| v.code).collect();
    assert!(
        codes.contains(&"language.scope.unresolved_ident"),
        "{codes:?}"
    );
}
