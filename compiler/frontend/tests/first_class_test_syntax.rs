use reml_frontend::lexer::lex_source;
use reml_frontend::parser::ast::{DeclKind, StmtKind};
use reml_frontend::parser::ParserDriver;
use reml_frontend::testing::{build_test_discovery, TestDiscoveryContext};
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use reml_frontend::TokenKind;

#[test]
fn lexer_preserves_contextual_test_tokens() {
    let output = lex_source("test sample { expect true; require true }");
    assert!(output.errors.is_empty(), "{:?}", output.errors);
    let kinds = output
        .tokens
        .iter()
        .map(|token| token.kind)
        .collect::<Vec<_>>();
    assert!(kinds.contains(&TokenKind::KeywordTest));
    assert!(kinds.contains(&TokenKind::KeywordExpect));
    assert!(kinds.contains(&TokenKind::KeywordRequire));
}

#[test]
fn parser_builds_test_decl_and_assertion_statements() {
    let parsed = ParserDriver::parse(
        "@tag(\"unit\", \"fast\")\n@timeout(\"2s\")\ntest adds \"adds values\" { expect 1 + 1 == 2; require true }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.expect("module");
    let DeclKind::Test(test) = &module.decls[0].kind else {
        panic!("expected TestDecl");
    };
    assert_eq!(test.identifier.name, "adds");
    assert_eq!(test.display_name.as_deref(), Some("adds values"));
    let reml_frontend::parser::ast::ExprKind::Block { statements, .. } = &test.body.kind else {
        panic!("expected block");
    };
    assert!(matches!(statements[0].kind, StmtKind::Expect { .. }));
    assert!(matches!(statements[1].kind, StmtKind::Require { .. }));
}

#[test]
fn typecheck_keeps_tests_separate_from_production_functions() {
    let parsed = ParserDriver::parse("fn helper() -> Int = 1\ntest works { expect helper() == 1 }");
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_eq!(report.typed_module.tests.len(), 1);
    assert_eq!(report.typed_module.tests[0].identifier, "works");
    assert_eq!(report.typed_module.functions.len(), 1);
    assert_eq!(report.mir.functions.len(), 1);
}

#[test]
fn appending_test_does_not_change_production_mir_symbols_or_payload() {
    fn production_mir(source: &str) -> serde_json::Value {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        serde_json::to_value(&report.mir.functions).expect("serialize production MIR")
    }

    let production = "fn helper() -> Int = 1";
    let with_test = "fn helper() -> Int = 1\ntest works { expect helper() == 1 }";
    assert_eq!(production_mir(production), production_mir(with_test));
}

#[test]
fn test_contract_diagnostics_are_stable() {
    let parsed = ParserDriver::parse(
        "pub test visible { expect true }\ntest duplicate { expect true }\ntest duplicate { expect true }\ntest wrong { 42 }\nfn outside() -> Unit { expect true }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert!(codes.contains(&"language.test.invalid_visibility"));
    assert!(codes.contains(&"language.test.duplicate_id"));
    assert!(codes.contains(&"language.test.invalid_return_type"));
    assert!(codes.contains(&"language.test.statement_outside_test"));
}

#[test]
fn test_return_type_resolves_the_standard_failure_identity() {
    let parsed = ParserDriver::parse(
        r#"
type TestFailure = | Rejected
fn user_result() -> Result<Unit, TestFailure> = Ok(())
fn standard_result() -> Result<Unit, std.testing.TestFailure> = Ok(())
test rejected { expect true; user_result() }
test accepted { expect true; standard_result() }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let violation = &report.violations[0];
    assert_eq!(violation.code, "language.test.invalid_return_type");
    assert!(violation.message.contains("`rejected`"));
    assert_eq!(
        report.typed_module.tests[1].return_type,
        "Result<Unit, std.testing.TestFailure>"
    );
}

#[test]
fn keyword_labels_and_member_segments_remain_compatible() {
    let parsed = ParserDriver::parse(
        "type Case = { expect: Int }\nfn read(value: Case) -> Int = value.expect\nfn use_test_module() = std.tools.test.check(true)",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert!(parsed.value.is_some());
}

#[test]
fn contextual_test_words_are_ordinary_names_outside_assertion_positions() {
    let source = r#"
module test.expect.require
type Fields = { test: Int, expect: Int, require: Int }
fn test(expect: Int, require: Int) -> Int = expect + require
fn expect(test: Int) -> Int { test }
fn require(test: Int) -> Int {
    let expect = 1
    expect - test
}
fn main() -> Int {
    let value = Fields { test: 1, expect: 2, require: 3 }
    test(expect: expect(value.test), require: require(value.expect)) + value.require
}
test contextual {
    var require = true
    require = false
    expect !require
    let expect = true
    require expect
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(report.typed_module.tests[0].identifier, "contextual");
}

#[test]
fn nested_test_reports_stable_scope_diagnostic() {
    let parsed = ParserDriver::parse("fn owner() -> Unit { test nested { expect true } }");
    assert!(parsed
        .diagnostics
        .iter()
        .any(|diagnostic| { diagnostic.code.as_deref() == Some("language.test.invalid_scope") }));
}

#[test]
fn a_braced_module_test_is_parsed_and_gets_a_migration_diagnostic() {
    let source = "module Inner { test good { expect (true); require true } }";
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert_eq!(report.violations[0].code, "language.test.invalid_scope");
    assert!(report.violations[0].message.contains("`module` ヘッダ"));
}

#[test]
fn explicit_returns_cannot_bypass_the_test_failure_identity() {
    let source = r#"
use std.testing as Testing
type TestFailure = | Rejected
fn bad() -> Result<Unit, TestFailure> = Err(TestFailure.Rejected)
test wrong {
    expect true
    if true then { return bad() } else { () }
    Testing.assert(true, "tail")
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert_eq!(
        report.violations[0].code,
        "language.test.invalid_return_type"
    );
}

#[test]
fn invalid_test_attributes_report_stable_test_code() {
    for source in [
        "@timeout(\"forever\") test invalid_timeout { expect true }",
        "@tag(\"unit\", \"unit\") test duplicate_tag { expect true }",
        "@unknown_test_attribute test unknown { expect true }",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.iter().any(|diagnostic| diagnostic
                .codes
                .iter()
                .any(|code| code == "language.test.attribute_invalid")),
            "source={source}, diagnostics={:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn generic_test_is_rejected_with_stable_code() {
    let parsed = ParserDriver::parse("test generic<T> { expect true }");
    assert!(parsed.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.test.generics_unsupported")
    }));
}

#[test]
fn typed_tests_project_to_shared_static_discovery_and_mir_descriptor() {
    let source = r#"module Cart.Price
@tag("fast", "unit")
@timeout("2s")
@ignore(reason: "tracked issue")
@serial(reason: "shared fixture")
@requires_capability(id: "net.connect", stage: "stable")
test adds "adds values" { expect true }
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let artifact = build_test_discovery(
        &report.typed_module,
        &TestDiscoveryContext {
            package: Some("cart@1.0.0"),
            module: "Cart.Price",
            logical_path: "src/cart/price.reml",
            source,
            dependency_hash: None,
        },
    )
    .expect("valid discovery");
    assert_eq!(artifact.schema, "reml.test-discovery/1");
    assert_eq!(artifact.tests.len(), 1);
    let descriptor = &artifact.tests[0];
    assert_eq!(descriptor.id, "cart@1.0.0::Cart.Price::adds");
    assert_eq!(descriptor.tags, ["fast", "unit"]);
    assert_eq!(descriptor.timeout.as_deref(), Some("2s"));
    assert_eq!(descriptor.ignored_reason.as_deref(), Some("tracked issue"));
    assert_eq!(descriptor.capabilities[0].id, "net.connect");
    assert_eq!(descriptor.effects, ["test"]);

    let mut mir = report.mir.clone();
    mir.attach_test_profile(&report.typed_module, &artifact)
        .expect("attach test profile");
    assert_eq!(mir.test_descriptors, artifact.tests);
    let harness = mir
        .functions
        .iter()
        .find(|function| function.name == descriptor.harness_symbol)
        .expect("hidden harness");
    assert!(!harness.is_public);
    assert!(harness.params.is_empty());
    assert_eq!(harness.effects, descriptor.effects);
    assert_eq!(harness.capability_requirements[0].target, harness.name);

    let mut duplicate_harness = artifact.clone();
    let mut second = descriptor.clone();
    second.id = "cart@1.0.0::Cart.Price::other".into();
    second.identifier = "other".into();
    duplicate_harness.tests.push(second);
    assert_eq!(
        duplicate_harness.validate(),
        Err("language.test.duplicate_id")
    );
}

#[test]
fn weak_test_oracles_are_reported_as_non_blocking_lints() {
    let parsed = ParserDriver::parse(
        "test empty { let value = 1 }\ntest literals { expect 1 == 2 }\ntest identical { let value = 1; expect value == value }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert!(codes.contains(&"language.test.oracle.missing"));
    assert!(codes.contains(&"language.test.oracle.literal"));
    assert!(codes.contains(&"language.test.oracle.identical"));
    assert!(report.is_success(), "lints must not block publication");
}
