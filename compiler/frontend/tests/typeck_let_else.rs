use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn codes(source: &str) -> Vec<&'static str> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn let_else_accepts_every_way_of_leaving() {
    for otherwise in [
        "return 0",
        "panic(\"missing\")",
        "if flag { return 1 } else { return 2 }",
        "match flag with | true -> return 1 | false -> panic(\"x\")",
        "let n = 1; return n",
    ] {
        let source = format!(
            "fn f(x: Option<int>, flag: bool) -> int {{\n  let Some(v) = x else {{ {otherwise} }}\n  v\n}}\n"
        );
        assert!(codes(&source).is_empty(), "{otherwise}: {:?}", codes(&source));
    }
    for otherwise in [
        "return 0",
        "panic(\"missing\")",
        "\n    return 0",
        "if flag then return 1 else return 2",
    ] {
        let source = format!(
            "fn f(x: Option<int>, flag: bool) -> int {{\n  let Some(v) = x else {otherwise}\n  v\n}}\n"
        );
        assert!(codes(&source).is_empty(), "{otherwise}: {:?}", codes(&source));
    }
    let braceless_loop = "fn f(x: Option<int>) -> int {\n  var n = 0\n  while n < 3 do {\n    let Some(v) = x else continue\n    n += v\n  }\n  n\n}\n";
    assert!(codes(braceless_loop).is_empty(), "{:?}", codes(braceless_loop));
    let in_loop = "fn f(x: Option<int>) -> int {\n  var n = 0\n  while n < 3 do {\n    let Some(v) = x else { break }\n    n += v\n  }\n  n\n}\n";
    assert!(codes(in_loop).is_empty(), "{:?}", codes(in_loop));
}

#[test]
fn let_else_rejects_a_branch_that_completes() {
    for otherwise in ["{ }", "{ 0 }", "{ if flag { return 1 } }", "0", "if flag then return 1"] {
        let source = format!(
            "fn f(x: Option<int>, flag: bool) -> int {{\n  let Some(v) = x else {otherwise}\n  v\n}}\n"
        );
        assert!(
            codes(&source).contains(&"language.let_else.must_diverge"),
            "{otherwise}: {:?}",
            codes(&source)
        );
    }
}

#[test]
fn let_else_bindings_are_not_visible_in_the_else_block() {
    let source = "fn f(x: Option<int>) -> int {\n  let Some(v) = x else { return v }\n  v\n}\n";
    assert!(!codes(source).is_empty());
}

#[test]
fn let_else_is_limited_to_plain_let_statements() {
    for statement in [
        "var Some(v) = x else { return 0 }",
        "try let Some(v) = x else { return 0 }",
        "let Some(v) = x else;",
    ] {
        let source = format!("fn f(x: Option<int>) -> int {{\n  {statement}\n  0\n}}\n");
        assert!(
            !ParserDriver::parse(&source).diagnostics.is_empty(),
            "{statement}"
        );
    }
}
