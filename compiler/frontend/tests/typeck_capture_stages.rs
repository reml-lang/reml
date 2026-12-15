//! Compares capture reads and rejection of mutable captures with the artifacts from before the split.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn capture_stages_keep_shadowing_types_and_mutable_rejection() {
    let sources = [
        ("fn normal(value: Int64) -> Int64 { let f = |arg| value + arg; f(2) }", true),
        ("fn apply(f: (Int64) -> Int64, value: Int64) -> Int64 { f(value) }\nfn expected(value: Int64) -> Int64 { apply(|arg| value + arg, 2) }", true),
        ("fn shadow(value: Int64) -> Int64 { let f = |value| value + 1; f(2) }", true),
        ("fn invalid() { var value = 0; let f = |arg| { value =  arg; value }; async move { value =  1; value } }", false),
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
        actual.push(
            serde_json::json!({"functions": report.functions, "constraints": report.constraints,
            "violations": report.violations, "typed": report.typed_module, "mir": report.mir}),
        );
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/typeck_capture_stages.json")).unwrap();
    assert_eq!(actual, expected);
}
