use reml_frontend::parser::ast::ExprKind;
use reml_frontend::parser::ParserDriver;

#[test]
fn parses_effect_block_with_tag_set() {
    let source = r#"
fn main() = effect {ffi, unsafe} {
  let value = 1
  value
}
"#;
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "diagnostics: {:?}",
        result.diagnostics
    );
    let module = result.value.expect("module");
    let main_fn = module
        .functions
        .iter()
        .find(|func| func.name.name == "main")
        .expect("main");
    match &main_fn.body.kind {
        ExprKind::EffectBlock { body, .. } => {
            assert!(
                matches!(body.kind, ExprKind::Block { .. }),
                "tag 付き effect block 本体は Block である必要があります"
            );
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn rejects_effect_block_without_tag_set() {
    let result = ParserDriver::parse("fn main() = effect {\n  1\n}\n");
    assert!(!result.diagnostics.is_empty());
}

fn tail(source: &str) -> ExprKind {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{source}: {:?}", result.diagnostics);
    let module = result.value.expect("module");
    module.functions[0].body.kind.clone()
}

#[test]
fn braceless_body_takes_the_whole_expression_and_a_block_ends_at_its_brace() {
    let ExprKind::EffectBlock { tags, body } = tail("fn f() = effect {io.net, unsafe,} a() + b()\n")
    else {
        panic!("式全体が対象になる必要があります");
    };
    let names: Vec<_> = tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, ["io.net", "unsafe"]);
    assert!(matches!(body.kind, ExprKind::Binary { .. }));

    let ExprKind::Binary { left, .. } = tail("fn f() = effect {} { a() } + b()\n") else {
        panic!("ブロックの後ろの演算子は範囲の外です");
    };
    assert!(matches!(left.kind, ExprKind::EffectBlock { .. }));
}

#[test]
fn rejects_a_missing_body_and_reports_it() {
    for source in [
        "fn f() { effect {io} }\n",
        "fn f() -> int { effect {flush}\n  1 }\n",
        "let x = effect {}\n",
    ] {
        let result = ParserDriver::parse(source);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("`effect {…}` の後ろには")),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn rejects_braceless_assignment_and_mut_tags() {
    for source in [
        "fn f() { var n = 0; effect {write} n = 1 }\n",
        "fn f() { effect {mut} 1 }\n",
        "fn f() -> int effect {} { 1 }\n",
    ] {
        assert!(!ParserDriver::parse(source).diagnostics.is_empty(), "{source}");
    }
}
