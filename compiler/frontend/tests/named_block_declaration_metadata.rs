//! Exercises module-level macro and actor specifications through the public entry point using the existing phase 1 fixture.

use reml_frontend::parser::ast::DeclKind;
use reml_frontend::parser::ParserDriver;

#[test]
fn parses_module_block_macro_and_actor_spec() {
    let source = r#"
module Sample.Core {
  macro build(value) { value }
  actor spec Greeter(name) { name }
  let value = 1
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    let module_decl = module
        .decls
        .iter()
        .find_map(|decl| match &decl.kind {
            DeclKind::Module(decl) => Some(decl),
            _ => None,
        })
        .expect("module decl");
    assert!(
        module_decl
            .body
            .decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::Macro(_))),
        "macro 宣言が見つかりません"
    );
    assert!(
        module_decl
            .body
            .decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::ActorSpec(_))),
        "actor spec 宣言が見つかりません"
    );
}
