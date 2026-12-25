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
  Schema.schema(name, |_builder| ())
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

#[test]
fn std_encode_schema_practical_basic_ok_is_typechecked() {
    let source =
        std::fs::read_to_string("../../tests/examples/practical/std_encode/schema/basic_ok.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-build-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_plan_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-plan-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema plan runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_removed_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-removed-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff removed runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_changed_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-changed-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff changed runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_changed_projection_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-changed-projection-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff changed projection runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_required_projection_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-required-projection-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff required projection runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_diff_description_projection_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-description-projection-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema diff description projection runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_patch_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-patch-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply_patch runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_set_required_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-required-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply set_required runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_replace_field_type_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-replace-field-type-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply replace_field_type runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_set_description_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-description-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply set_description runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_combine_patches_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-combine-patches-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply combine_patches runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_conflicting_required_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-conflicting-required-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply conflicting required runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_left_nested_combine_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-left-nested-combine-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply left-nested combine runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_left_nested_four_item_combine_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-left-nested-four-item-combine-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply left-nested four-item combine runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_replace_field_type_conflict_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-replace-field-type-conflict-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply replace_field_type conflict runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_schema_apply_set_description_conflict_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-description-conflict-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.schema apply set_description conflict runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
