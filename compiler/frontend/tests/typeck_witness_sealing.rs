//! Compares public typed AST and MIR artifacts and hashes with those produced before the witness code was split.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn witness_carriers_keep_definition_identity_ordinals_and_sealed_hashes() {
    let sources = [
        "module Witness\nfn choose(flag: Bool) -> Int64 { match flag with | true -> 1 | false -> 2 }",
        "module Witness\nfn consume() -> Int64 { for value in [1, 2, 3] { value }; 0 }",
    ];
    let mut actual = Vec::new();
    for source in sources {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.can_publish_mir(), "{:?}", report.violations);
        actual.push(serde_json::json!({"typed":report.typed_module,"mir":report.mir}));
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/typeck_witness_sealing.json")).unwrap();
    assert_eq!(actual, expected);
}
