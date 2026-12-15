//! Classifies owned module items and builds the root Module independently of grammar and streaming state.

use super::{ActivePatternDecl, Decl, EffectDecl, Expr, Function, Module, ModuleBody};

#[derive(Clone)]
pub(super) enum ModuleItem {
    Effect(EffectDecl),
    Function(Function),
    ActivePattern(ActivePatternDecl),
    Decl(Decl),
    Expr(Expr),
}

pub(super) fn collect_module_body(items: Vec<ModuleItem>) -> ModuleBody {
    let mut body = ModuleBody {
        effects: Vec::new(),
        functions: Vec::new(),
        active_patterns: Vec::new(),
        decls: Vec::new(),
        exprs: Vec::new(),
    };
    for item in items {
        match item {
            ModuleItem::Effect(effect) => body.effects.push(effect),
            ModuleItem::Function(function) => body.functions.push(function),
            ModuleItem::ActivePattern(active) => body.active_patterns.push(active),
            ModuleItem::Decl(decl) => body.decls.push(decl),
            ModuleItem::Expr(expr) => body.exprs.push(expr),
        }
    }
    body
}
pub(super) fn finish_module(items: Vec<ModuleItem>) -> Module {
    let body = collect_module_body(items);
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

#[cfg(test)]
#[path = "module_items_tests.rs"]
mod tests;
