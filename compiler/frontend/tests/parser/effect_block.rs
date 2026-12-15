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
        ExprKind::EffectBlock { body } => {
            assert!(
                matches!(body.kind, ExprKind::Block { .. }),
                "tag 付き effect block 本体は Block である必要があります"
            );
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn parses_effect_block_without_tag_set() {
    let source = r#"
fn main() = effect {
  1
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
        ExprKind::EffectBlock { body } => {
            assert!(
                matches!(body.kind, ExprKind::Block { .. }),
                "従来の effect block 本体も Block である必要があります"
            );
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}
