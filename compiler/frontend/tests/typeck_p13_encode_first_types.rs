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
fn export_ref(name: string, signature: Option<DslExportSignature<Json>>) -> DslExportRef {
  { name: name, signature: signature }
}
fn dsl_entry(entry: Path, exports: List<DslExportRef>, kind: DslCategory, effects: Set<EffectTag>, capabilities: List<CapabilityId>) -> DslEntry {
  { entry: entry, exports: exports, kind: kind, expect_effects: effects, allow_prerelease: false, capabilities: capabilities, summary: None }
}
fn rule(name: string, validator: (int) -> Result<Unit, QualityViolation>, severity: QualitySeverity) -> DataQualityRule<int> {
  { name: name, description: "", validator: validator, severity: severity }
}
fn violation(value: Diagnostic) -> QualityViolation { QualityViolation { diagnostic: value } }
fn category(value: string) -> DslCategory { value }
fn attribute(value: string) -> FieldAttribute { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn public_encode_records_have_read_only_fields() {
    for source in [
        "fn bad(value: DslEntry) !{write} { value.summary =  None }",
        "fn bad(value: DslExportRef) !{write} { value.name =  \"x\" }",
        "fn bad(value: DataQualityRule<int>) !{write} { value.description =  \"x\" }",
        "fn bad(value: QualityViolation) !{write} { value.diagnostic =  value.diagnostic }",
        "fn bad(value: Field<int>) !{write} { value.required =  false }",
        "fn bad(value: FieldChange<int>) !{write} { value.name =  \"x\" }",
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
fn field_name<T>(value: Field<T>) -> string { value.name }
fn field_required<T>(value: Field<T>) -> bool { value.required }
fn change_name<T>(value: FieldChange<T>) -> string { value.name }
fn change_attributes<T>(value: FieldChange<T>) -> List<FieldAttribute> { value.attributes }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(ty: TypeRef<int>) -> Field<int> { { data_type: ty, description: None, name: \"x\", required: true } }",
        "fn bad(field: Field<int>, attrs: List<FieldAttribute>) -> FieldChange<int> { { name: \"x\", previous: field, current: field, attributes: attrs } }",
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
        !check("fn bad(value: QualitySeverity<int>) -> QualitySeverity<int> { value }")
            .violations
            .is_empty()
    );
}
