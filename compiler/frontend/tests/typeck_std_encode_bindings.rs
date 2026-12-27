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
fn schema_mapping_checks_record_field_names_in_inline_descriptors() {
    let source = include_str!("../../../tools/reml/tests/fixtures/schema-mapping-static.reml");
    let valid = typecheck_source(source);
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);
    for (description, expected) in [
        (
            "typo -> id",
            "対応表の変換元にフィールド `typo` はありません",
        ),
        (
            "user_id -> typo",
            "対応表の変換先にフィールド `typo` はありません",
        ),
    ] {
        let invalid = typecheck_source(&source.replace("user_id -> id", description));
        assert!(
            invalid.violations.iter().any(|violation| violation
                .notes
                .iter()
                .any(|note| note.message.contains(expected))),
            "{:?}",
            invalid.violations
        );
    }
}

#[test]
fn std_encode_schema_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema

fn infer(samples: Iter<Json>) -> Result<SchemaRecord<Json>, DataError> {
  Schema.infer_schema(samples)
}

fn validate(data: Iter<int>, rules: List<DataQualityRule<int>>) -> QualityReport {
  Schema.validate_data_quality(data, rules)
}

fn auto_fix(data: int, rules: List<DataQualityRule<int>>) -> Result<int, DataError> {
  Schema.auto_fix_quality_issues(data, rules)
}

fn stats_flow(
  stats: ColumnStats,
  baseline: ColumnStats,
  values: Iter<Json>
) -> Result<List<MetricPoint<float>>, Diagnostic> {
  let updated: ColumnStats = try Schema.update_stats(stats, values)
  let merged: ColumnStats = Schema.merge_stats(updated, baseline)
  Ok(Schema.as_metric(merged))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.encode.schema binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_second_slice_uses_exact_version_and_quality_signatures() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema

fn compatibility(old: SchemaVersion, next: SchemaVersion) -> CompatibilityResult {
  Schema.check_compatibility(old, next)
}

fn version<T>(old: Schema<T>, next: Schema<T>) -> Result<SchemaVersion, SchemaVersionError> {
  Schema.auto_version_schema(old, next)
}

fn version_error(value: SchemaVersionError) -> (string, string) {
  (value.component, value.version)
}

fn fix<T>(value: T, rules: List<DataQualityRule<T>>) -> Result<T, DataError> {
  Schema.auto_fix_quality_issues(value, rules)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "second encode slice must expose exact named signatures: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_third_slice_uses_exact_schema_operation_signatures() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema

fn patch<T>() -> Patch<T> {
  Schema.combine_patches(Schema.identity_patch(), Schema.identity_patch())
}

fn merge<T>(left: Patch<T>, right: Patch<T>) -> Result<Patch<T>, PatchConflict> {
  Schema.merge_patches(left, right)
}

fn compare<T>(old: Schema<T>, next: Schema<T>) -> SchemaDiff<T> {
  Schema.diff(old, next)
}

fn infer(samples: Iter<Json>) -> Result<Schema<Json>, DataError> {
  Schema.infer_schema(samples)
}

fn intersect<T>(schemas: List<Schema<T>>) -> Option<Schema<T>> {
  Schema.intersect_schemas(schemas)
}

fn map<T, U>(from: Schema<T>, to: Schema<U>) -> Result<Schema<U>, MappingError> {
  let mapping: FieldMapping = { description: "source -> target" }
  Schema.map_schema(from, to, mapping)
}

fn merge_stats(left: ColumnStats, right: ColumnStats) -> ColumnStats {
  Schema.merge_stats(left, right)
}

fn plan<T>(old: Schema<T>, next: Schema<T>) -> ChangeSet {
  Schema.plan(old, next)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "third encode slice must expose exact schema-operation signatures: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_fourth_slice_uses_exact_schema_build_transform_and_stats_signatures() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema

fn build<T>(name: string) -> Schema<T> {
  Schema.schema(name, _builder => ())
}

fn project<T>(value: Schema<T>, fields: List<string>) -> Schema<T> {
  Schema.project_schema(value, fields)
}

fn replace<T>() -> Patch<T> {
  Schema.replace_field_type("id", "Number")
}

fn describe<T>() -> Patch<T> {
  Schema.set_description("id", Some("identifier"))
}

fn required_patch<T>() -> Patch<T> {
  Schema.set_required("id", true)
}

fn transform<T, U>(value: T, from: Schema<T>, to: Schema<U>) -> Result<U, TransformError> {
  Schema.transform_data(value, from, to)
}

fn union<T>(schemas: List<Schema<T>>) -> Schema<T> {
  Schema.union_schemas(schemas)
}

fn stats(value: ColumnStats, values: Iter<Json>) -> Result<ColumnStats, Diagnostic> {
  Schema.update_stats(value, values)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "fourth encode slice must expose exact build/transform/stats signatures: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_fourth_slice_rejects_wrong_transform_and_stats_inputs() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema

fn bad_transform(value: int, from: Schema<int>, to: Schema<string>) -> Result<string, TransformError> {
  Schema.transform_data("wrong", from, to)
}

fn bad_stats(value: ColumnStats, values: List<Json>) -> Result<ColumnStats, Diagnostic> {
  Schema.update_stats(value, values)
}
"#,
    );
    assert!(
        report.violations.len() >= 2,
        "wrong value and iterator inputs must be rejected: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}
