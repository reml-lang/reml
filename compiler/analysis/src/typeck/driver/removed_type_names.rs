//! ソースの型注釈で、組み込み型を指さなくなった名前を未解決として報告する。
//!
//! 旧名は型の内部表記と標準ライブラリの契約に残るため、型の解決は変えない。

use super::{DeclKind, Module, TypecheckViolation};
use crate::span::Span;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};

const REMOVED: [&str; 17] = [
    "Int8", "Int16", "Int32", "Int64", "Int", "UInt8", "UInt16", "UInt32", "UInt64", "UInt",
    "Float32", "Float64", "Float", "Bool", "Char", "Str", "Bytes",
];

pub(super) fn check(module: &Module, violations: &mut Vec<TypecheckViolation>) {
    // 型注釈は宣言と式の両方に現れるため、構文木の直列化結果をたどって漏れを防ぐ。
    let Ok(tree) = serde_json::to_value(module) else {
        return;
    };
    let declared = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Type { decl } => Some(decl.name.name.as_str()),
            DeclKind::Struct(decl) => Some(decl.name.name.as_str()),
            DeclKind::Enum(decl) => Some(decl.name.name.as_str()),
            _ => None,
        })
        .collect::<HashSet<_>>();
    let mut found = BTreeSet::new();
    collect(&tree, &mut found);
    violations.extend(
        found
            .into_iter()
            .filter(|(_, _, name)| !declared.contains(name.as_str()))
            .map(|(start, end, name)| {
                TypecheckViolation::type_unresolved_ident(Span::new(start, end), &name)
            }),
    );
}

fn collect(node: &Value, found: &mut BTreeSet<(u32, u32, String)>) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| collect(item, found)),
        Value::Object(fields) => {
            let type_name = match fields.get("kind").and_then(Value::as_str) {
                Some("ident") => fields.get("name"),
                Some("app") => fields.get("callee"),
                _ => None,
            };
            if let Some(ident) = type_name {
                let name = ident.get("name").and_then(Value::as_str);
                let offset = |key| ident.get("span")?.get(key)?.as_u64()?.try_into().ok();
                if let (Some(name), Some(start), Some(end)) = (name, offset("start"), offset("end"))
                {
                    // 成果物から合成した注釈は位置を持たないため、ソースの表記として扱わない。
                    if start < end && REMOVED.contains(&name) {
                        found.insert((start, end, name.to_string()));
                    }
                }
            }
            fields.values().for_each(|value| collect(value, found));
        }
        _ => {}
    }
}
