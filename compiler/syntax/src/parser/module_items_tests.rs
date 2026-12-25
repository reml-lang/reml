#[test]
fn module_items_keep_their_categories_in_root_and_nested_modules() {
    let input="module Outer {effect E\nfn f()=1\npattern (|P|)(x)=x\nlet v=1\nmodule Inner {macro m(x){x}\nactor spec A{}\n2}\n3}";
    let parsed = super::super::ParserDriver::parse(input);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.expect("Module");
    assert!(module.functions.is_empty());
    assert!(module.effects.is_empty());
    let outer = match &module.decls[0].kind {
        super::super::DeclKind::Module(v) => v,
        _ => panic!("Outer"),
    };
    assert_eq!(outer.body.effects.len(), 1);
    assert_eq!(outer.body.functions.len(), 1);
    assert_eq!(outer.body.active_patterns.len(), 1);
    assert_eq!(outer.body.decls.len(), 2);
    assert_eq!(outer.body.exprs.len(), 1);
    let inner = outer
        .body
        .decls
        .iter()
        .find_map(|v| match &v.kind {
            super::super::DeclKind::Module(m) => Some(m),
            _ => None,
        })
        .expect("Inner");
    assert_eq!(inner.body.decls.len(), 2);
    assert_eq!(inner.body.exprs.len(), 1);
}
