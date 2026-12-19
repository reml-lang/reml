//! Supplies inferred collection types for local binding hints.

use super::positions::byte_offset_to_lsp_position;
use crate::lsp::session::OpenDocument;
use crate::parser::ast::Module;
use crate::semantics::typed::{TypedExprKind, TypedPatternKind, TypedStmtKind};
use crate::typeck::visit_typed_expr;
use std::collections::BTreeMap;

pub(super) fn inferred_types(document: &OpenDocument, module: &Module) -> BTreeMap<(u32, u32), String> {
    let source = document.text.as_str();
    let report = document.infer_module_cached(module);
    let mut types = BTreeMap::new();
    for function in &report.typed_module.functions {
        visit_typed_expr(&function.body, &mut |expr| {
            let TypedExprKind::Block { statements, .. } = &expr.kind else {
                return;
            };
            for statement in statements {
                let (TypedStmtKind::Let { pattern, value } | TypedStmtKind::Var { pattern, value }) =
                    &statement.kind
                else {
                    continue;
                };
                if !matches!(pattern.kind, TypedPatternKind::Var { .. })
                    || !(value.ty.starts_with('[')
                        || value.ty.starts_with("Buffer<")
                        || value.ty.starts_with("List<"))
                {
                    continue;
                }
                if let Some(position) =
                    byte_offset_to_lsp_position(source, pattern.span.end as usize)
                {
                    types.insert(position, collection_type_label(&value.ty));
                }
            }
        });
    }
    types
}

fn collection_type_label(ty: &str) -> String {
    if let Some((element, length)) = ty
        .strip_prefix('[')
        .and_then(|ty| ty.strip_suffix(']'))
        .and_then(|inner| inner.rsplit_once(';'))
        .filter(|(_, length)| length.trim().parse::<u64>().is_ok())
    {
        return format!(
            "{}[{}]",
            collection_type_label(element.trim()),
            length.trim()
        );
    }
    if let Some((container, element)) = ty
        .strip_suffix('>')
        .and_then(|ty| ty.split_once('<'))
        .filter(|(container, _)| matches!(*container, "Buffer" | "List"))
    {
        return format!("{container}<{}>", collection_type_label(element));
    }
    match ty {
        "Int" => "int".into(),
        "UInt" => "uint".into(),
        "Bool" => "bool".into(),
        "Str" => "string".into(),
        "Char" => "char".into(),
        _ => ty.into(),
    }
}
