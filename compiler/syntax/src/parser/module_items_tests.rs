use super::*;

fn before_collect_module_body(items: Vec<ModuleItem>) -> ModuleBody {
    let mut effects_vec = Vec::new();
    let mut functions_vec = Vec::new();
    let mut active_patterns_vec = Vec::new();
    let mut decls_vec = Vec::new();
    let mut exprs_vec = Vec::new();
    for item in items {
        match item {
            ModuleItem::Effect(effect) => effects_vec.push(effect),
            ModuleItem::Function(function) => functions_vec.push(function),
            ModuleItem::ActivePattern(active) => active_patterns_vec.push(active),
            ModuleItem::Decl(decl) => decls_vec.push(decl),
            ModuleItem::Expr(expr) => exprs_vec.push(expr),
        }
    }
    ModuleBody {
        effects: effects_vec,
        functions: functions_vec,
        active_patterns: active_patterns_vec,
        decls: decls_vec,
        exprs: exprs_vec,
    }
}
fn before_finish_module(items: Vec<ModuleItem>) -> Module {
    let body = before_collect_module_body(items);
    Module {
        inserted_delimiters: Vec::new(),
        cfg_exclusions: Vec::new(),
        header: None,
        uses: Vec::new(),
        effects: body.effects,
        functions: body.functions,
        active_patterns: body.active_patterns,
        decls: body.decls,
        exprs: body.exprs,
    }
}

fn sample_items() -> Vec<ModuleItem> {
    let input = "effect E\nfn f()=1\npattern (|P|)(x)=x\nlet v=1\n2\n";
    let parsed = super::super::ParserDriver::parse(input);
    let mut module = parsed.value.expect("全五item fixture");
    vec![
        ModuleItem::Effect(module.effects.remove(0)),
        ModuleItem::Function(module.functions.remove(0)),
        ModuleItem::ActivePattern(module.active_patterns.remove(0)),
        ModuleItem::Decl(module.decls.remove(0)),
        ModuleItem::Expr(module.exprs.remove(0)),
    ]
}
fn compare(items: Vec<ModuleItem>) {
    let expected = before_collect_module_body(items.clone());
    let current = collect_module_body(items.clone());
    assert_eq!(
        serde_json::to_value(current).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    let expected = before_finish_module(items.clone());
    let current = finish_module(items);
    assert!(current.header.is_none());
    assert!(current.uses.is_empty());
    assert_eq!(
        serde_json::to_value(current).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}
fn permutations(items: &mut [ModuleItem], index: usize) {
    if index == items.len() {
        compare(items.to_vec());
        return;
    }
    for i in index..items.len() {
        items.swap(index, i);
        permutations(items, index + 1);
        items.swap(index, i);
    }
}
#[test]
fn module_item_classification_preserves_all_categories_and_spans_in_any_order() {
    compare(vec![]);
    let mut items = sample_items();
    for item in &items {
        compare(vec![item.clone()]);
        compare(vec![item.clone(), item.clone()]);
    }
    compare(items.clone());
    let repeated = items.iter().cycle().take(35).cloned().collect();
    compare(repeated);
    permutations(&mut items, 0);
}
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
