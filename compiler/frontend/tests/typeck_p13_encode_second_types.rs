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
fn encode_opaque_types_reject_raw_values_and_record_literals() {
    for name in [
        "Json",
        "Manifest",
        "Patch<Int>",
        "QualityReport",
        "Schema<Int>",
        "SchemaBuilder<Int>",
    ] {
        for body in ["0", "{}"] {
            let source = format!("fn bad() -> {name} {{ {body} }}");
            let report = check(&source);
            assert!(
                codes(&report).contains(&"type.mismatch"),
                "{source}: {:?}",
                report.violations
            );
        }
    }
}

#[test]
fn metric_point_and_schema_diff_expose_fields_but_reject_raw_construction() {
    let report = check(
        r#"
fn metric_name<T>(value: MetricPoint<T>) -> string { value.name }
fn metric_value<T>(value: MetricPoint<T>) -> T { value.value }
fn metric_timestamp<T>(value: MetricPoint<T>) -> Timestamp { value.timestamp }
fn metric_tags<T>(value: MetricPoint<T>) -> Map<string, string> { value.tags }
fn metric_audit<T>(value: MetricPoint<T>) -> Option<string> { value.audit_id }
fn diff_added<T>(value: SchemaDiff<T>) -> List<Field<T>> { value.added }
fn diff_removed<T>(value: SchemaDiff<T>) -> List<Field<T>> { value.removed }
fn diff_modified<T>(value: SchemaDiff<T>) -> List<FieldChange<T>> { value.modified }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad<T>(point: MetricPoint<T>) -> MetricPoint<T> { { name = point.name, value = point.value, timestamp = point.timestamp, tags = point.tags, audit_id = point.audit_id } }",
        "fn bad<T>(diff: SchemaDiff<T>) -> SchemaDiff<T> { { added = diff.added, removed = diff.removed, modified = diff.modified } }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn metric_point_and_schema_diff_have_read_only_fields() {
    for source in [
        "fn bad<T>(value: MetricPoint<T>) !{write} { value.name =  value.name }",
        "fn bad<T>(value: SchemaDiff<T>) !{write} { value.added =  value.added }",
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
fn metric_and_schema_types_enforce_generic_arity() {
    for source in [
        "fn bad(value: MetricPoint) -> int { 0 }",
        "fn bad(value: Patch<int, string>) -> int { 0 }",
        "fn bad(value: Schema) -> int { 0 }",
        "fn bad(value: SchemaBuilder<int, string>) -> int { 0 }",
        "fn bad(value: SchemaDiff) -> int { 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn schema_builder_rejects_reuse_after_ownership_transfer() {
    let report = check(
        r#"
fn consume(value: SchemaBuilder<int>) -> int { 0 }
fn bad(value: SchemaBuilder<int>) -> int {
  let _ = consume(value)
  consume(value)
}
"#,
    );
    assert!(
        codes(&report).contains(&"ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}
