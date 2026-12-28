use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirModule;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn extern_metadata_is_lossless_from_ast_through_shared_mir() {
    let parsed = ParserDriver::parse(
        r#"
@link(framework: "Foundation")
@link(library: "objc")
extern "C" {
  @target("arm64-apple-darwin")
  @link_name("native_sum")
  @callconv("aapcs64")
  @ownership(parameter: "left", mode: "borrowed", lifetime: "call")
  fn sum(left: Ptr<int>, right: int, ...) -> int;
}
"#,
    );
    assert!(
        parsed.diagnostics.is_empty(),
        "parser diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("extern fixture should parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>()
    );

    let typed = report.typed_module.externs.first().expect("typed extern");
    assert_eq!(typed.symbol, "native_sum");
    assert_eq!(typed.params.len(), 2);
    assert_eq!(typed.params[0].name, "left");
    assert_eq!(typed.params[0].ty, "Ptr<Int>");
    assert_eq!(typed.return_type, "Int");
    assert!(typed.varargs);
    assert_eq!(typed.calling_convention.as_deref(), Some("aapcs64"));
    assert_eq!(typed.target.as_deref(), Some("arm64-apple-darwin"));
    assert!(typed.ownership.is_none());
    assert_eq!(typed.ownership_contracts.len(), 1);
    assert_eq!(
        typed.ownership_contracts[0].schema_version,
        "reml.ffi-ownership/1"
    );

    let mir = MirModule::from_typed_module(&report.typed_module);
    let extern_item = mir.externs.first().expect("MIR extern");
    assert_eq!(extern_item.params.len(), 2);
    assert_eq!(extern_item.return_type, "Int");
    assert!(extern_item.varargs);
    assert_eq!(extern_item.calling_convention.as_deref(), Some("aapcs64"));
    assert_eq!(extern_item.target.as_deref(), Some("arm64-apple-darwin"));
    assert!(extern_item.ownership.is_none());
    assert_eq!(extern_item.ownership_contracts, typed.ownership_contracts);

    let shared = reml_mir::MirExternBinding::try_from(extern_item)
        .expect("shared MIR projection");
    assert_eq!(shared.params.len(), 2);
    assert_eq!(shared.return_type.as_deref(), Some("Int"));
    assert!(shared.varargs);
    assert_eq!(shared.calling_convention.as_deref(), Some("aapcs64"));
    assert_eq!(shared.target.as_deref(), Some("arm64-apple-darwin"));
    assert!(shared.ownership.is_none());
    assert_eq!(shared.ownership_contracts, typed.ownership_contracts);
    assert_eq!(
        shared.links,
        [
            reml_mir::extern_links::MirExternLink::Framework("Foundation".into()),
            reml_mir::extern_links::MirExternLink::Library("objc".into()),
        ]
    );
}
