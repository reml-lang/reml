//! Compares types, captures, diagnostics, and MIR for concurrency expressions using fixed inputs.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn concurrent_expressions_keep_capture_types_constraints_and_diagnostics() {
    let sources = [
        ("fn future_value() = async move { 1 }", true),
        (
            "fn main() { let value = await async { 1 }; join spawn async { value } }",
            true,
        ),
        ("fn values() { yield 1; yield 2; () }", true),
        (
            "fn invalid() { let task = spawn 1; let value = await true; join value }",
            false,
        ),
    ];
    let mut actual = Vec::new();
    for (source, accepted) in sources {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            accepted,
            "{:?}",
            report.violations
        );
        actual.push(serde_json::json!({
            "functions":report.functions, "constraints":report.constraints,
            "violations":report.violations, "typed":report.typed_module, "mir":report.mir,
        }));
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value = serde_json::from_slice(include_bytes!(
        "fixtures/typeck_concurrent_expressions.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
