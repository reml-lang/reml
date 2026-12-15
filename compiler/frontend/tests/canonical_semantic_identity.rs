use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn canonical_builtin_types_publish_typed_and_mir_identity() {
    for ty in [
        "Str", "Int8", "Int16", "Int32", "Int64", "UInt8", "UInt16", "UInt32", "UInt64", "Float32",
        "Float64",
    ] {
        let source = format!("fn identity(value: {ty}) -> {ty} = value");
        let parsed = ParserDriver::parse(&source);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            report.can_publish_mir(),
            "canonical type {ty} must publish MIR: {:?}",
            report.violations
        );
        assert_eq!(report.typed_module.functions.len(), 1);
        assert_eq!(report.mir.functions.len(), 1);
    }
}

#[test]
fn canonical_effect_guard_assignment_and_record_shapes_publish_mir() {
    for source in [
        "fn update() = { var current = 0; current =  1; current }",
        "fn make() = { legacy: 1, canonical: 2 }",
        "fn positive(value: Int) -> Int = match value with | n when n > 0 -> n | _ -> 0",
    ] {
        let parsed = ParserDriver::parse(source);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            report.can_publish_mir(),
            "canonical source must publish MIR: {source}; {:?}",
            report.violations
        );
    }
}
