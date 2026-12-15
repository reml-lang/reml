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
fn encode_user_constructible_records_and_aliases_preserve_type_boundaries() {
    let report = check(
        r#"
fn export_ref(name: Str, signature: Option<DslExportSignature<Json>>) -> DslExportRef {
  { name: name, signature: signature }
}
fn dsl_entry(entry: Path, exports: List<DslExportRef>, kind: DslCategory, effects: Set<EffectTag>, capabilities: List<CapabilityId>) -> DslEntry {
  { entry: entry, exports: exports, kind: kind, expect_effects: effects, allow_prerelease: false, capabilities: capabilities, summary: None }
}
fn rule(name: Str, validator: (Int) -> Result<Unit, QualityViolation>, severity: QualitySeverity) -> DataQualityRule<Int> {
  { name: name, description: "", validator: validator, severity: severity }
}
fn violation(value: Diagnostic) -> QualityViolation { QualityViolation { diagnostic: value } }
fn category(value: Str) -> DslCategory { value }
fn attribute(value: Str) -> FieldAttribute { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn public_encode_records_have_read_only_fields() {
    for source in [
        "fn bad(value: DslEntry) !{mut} { value.summary =  None }",
        "fn bad(value: DslExportRef) !{mut} { value.name =  \"x\" }",
        "fn bad(value: DataQualityRule<Int>) !{mut} { value.description =  \"x\" }",
        "fn bad(value: QualityViolation) !{mut} { value.diagnostic =  value.diagnostic }",
        "fn bad(value: Field<Int>) !{mut} { value.required =  false }",
        "fn bad(value: FieldChange<Int>) !{mut} { value.name =  \"x\" }",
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
fn field_and_field_change_expose_fields_but_reject_raw_literals() {
    let report = check(
        r#"
fn field_name<T>(value: Field<T>) -> Str { value.name }
fn field_required<T>(value: Field<T>) -> Bool { value.required }
fn change_name<T>(value: FieldChange<T>) -> Str { value.name }
fn change_attributes<T>(value: FieldChange<T>) -> List<FieldAttribute> { value.attributes }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(ty: TypeRef<Int>) -> Field<Int> { { data_type: ty, description: None, name: \"x\", required: true } }",
        "fn bad(field: Field<Int>, attrs: List<FieldAttribute>) -> FieldChange<Int> { { name: \"x\", previous: field, current: field, attributes: attrs } }",
    ] {
        let report = check(source);
        assert!(codes(&report).contains(&"type.mismatch"), "{source}: {:?}", report.violations);
    }
}

#[test]
fn opaque_encode_snapshots_reject_raw_values_and_record_literals() {
    for source in [
        "fn bad() -> ChangeSet { 0 }",
        "fn bad() -> ColumnStats { 0 }",
        "fn bad() -> DataError { 0 }",
        "fn bad() -> ChangeSet { {} }",
        "fn bad() -> ColumnStats { {} }",
        "fn bad() -> DataError { {} }",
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
fn quality_severity_has_four_constructors_with_fixed_arity() {
    let report = check(
        r#"
fn info() -> QualitySeverity { QualitySeverity.Info }
fn warning() -> QualitySeverity { QualitySeverity.Warning }
fn error() -> QualitySeverity { QualitySeverity.Error }
fn critical() -> QualitySeverity { QualitySeverity.Critical }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    assert!(
        !check("fn bad() -> QualitySeverity { QualitySeverity.Info(0) }")
            .violations
            .is_empty()
    );
    assert!(
        !check("fn bad(value: QualitySeverity<Int>) -> QualitySeverity<Int> { value }")
            .violations
            .is_empty()
    );
}
