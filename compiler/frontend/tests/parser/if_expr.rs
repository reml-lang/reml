use reml_frontend::parser::ast::ExprKind;
use reml_frontend::parser::ParserDriver;

#[test]
fn parses_then_style_if_without_else() {
    let source = "fn main(flag: Bool) = if flag then 1";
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
        ExprKind::IfElse { else_branch, .. } => {
            assert!(else_branch.is_none(), "else は省略可能である必要があります");
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn parses_block_style_if_with_else_if_chain() {
    let source = r#"
fn main(a: Int, b: Int) = if a == b {
  0
} else if a < b {
  1
} else {
  2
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
        ExprKind::IfElse {
            then_branch,
            else_branch,
            ..
        } => {
            assert!(
                matches!(then_branch.kind, ExprKind::Block { .. }),
                "block 形式の then 側は Block である必要があります"
            );
            let nested = else_branch
                .as_ref()
                .expect("else-if chain の else 側が必要です");
            assert!(
                matches!(nested.kind, ExprKind::IfElse { .. }),
                "else if は IfElse ノードとして連結される必要があります"
            );
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn rejects_non_block_else_in_block_style_if() {
    let source = "fn main(flag: Bool) = if flag { 1 } else 2";
    let result = ParserDriver::parse(source);
    let codes = result
        .diagnostics
        .iter()
        .filter_map(|diag| diag.code.as_deref())
        .collect::<Vec<_>>();
    assert!(
        codes.contains(&"parser.syntax.expected_tokens"),
        "parser.syntax.expected_tokens が必要です: {:?}",
        codes
    );
}
