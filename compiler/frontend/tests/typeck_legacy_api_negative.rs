use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn assert_unresolved(source: &str) {
    let parsed = ParserDriver::parse(source);
    let module = parsed
        .value
        .expect("negative fixtureもASTまでは生成できること");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !report.violations.is_empty(),
        "旧APIが解決されてはならない: {source}"
    );
    assert!(
        report.violations.iter().any(|violation| {
            violation.code.contains("unresolved")
                || violation.message.contains("見つかりません")
                || violation.message.contains("未解決")
        }),
        "unresolved診断が必要: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn legacy_roots_are_unresolved() {
    for source in [
        "fn main() -> Int { Core.Parse.ok(1) }",
        "fn main() -> Int { Platform.System.Process.spawn(\"x\") }",
        "fn main() -> Int { Interop.C.bind_library(\"x\") }",
    ] {
        assert_unresolved(source);
    }
}

#[test]
fn legacy_member_and_bare_facade_are_unresolved() {
    for source in [
        "fn main() -> Int { Parse.charLit(\"x\") }",
        "fn main() -> Int { TextBuilder__builder() }",
    ] {
        assert_unresolved(source);
    }
}
