//! レコードと `std.encode.data` の値との変換を、プログラムに現れる形ごとに作る。
//!
//! レコードは構造で同じ型になるので、欄の型を型引数にした実装を、欄の名前の組に1つ置く。

use crate::parser::{
    ast::{Decl, DeclKind, Module, TypeDeclBody, TypeKind},
    ParserDriver,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const PATH: &str = "std.encode.data.derived";

/// レコードの欄の名前。並び順は型の同一性に関係しない。
type Shape = BTreeSet<String>;

/// ソースと依存パッケージの型宣言に現れるレコードの変換を持つモジュール。なければ `None`。
pub(super) fn module<'a, 't>(
    modules: impl Iterator<Item = &'a Module> + Clone,
    dependencies: impl Iterator<Item = &'t Decl>,
) -> Option<Module> {
    let mut shapes = BTreeSet::new();
    for module in modules.clone() {
        collect(&serde_json::to_value(module).ok()?, &mut shapes);
    }
    for declaration in dependencies {
        collect(&serde_json::to_value(declaration).ok()?, &mut shapes);
    }
    let written = handwritten(modules);
    let mut source = format!(
        "module {PATH}\n\nuse package.std.encode.data.{{Data, Encode, Decode, field, record}}\n"
    );
    let header = source.len();
    for shape in &shapes {
        for (name, implementation) in [
            ("Encode", encode as fn(&Shape) -> String),
            ("Decode", decode),
        ] {
            // 利用者が書いた変換を優先する。
            if !written.get(name).is_some_and(|written| written.contains(shape)) {
                source.push_str(&implementation(shape));
            }
        }
    }
    if source.len() == header {
        return None;
    }
    let parsed = ParserDriver::parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{PATH}: {:?}\n{source}",
        parsed.diagnostics
    );
    parsed.value
}

/// `impl Encode for T` のように、利用者がレコードに付けた変換を、トレイトの名前ごとに集める。
fn handwritten<'a>(
    modules: impl Iterator<Item = &'a Module> + Clone,
) -> BTreeMap<&'a str, BTreeSet<Shape>> {
    let mut aliases = BTreeMap::<&str, Vec<&TypeKind>>::new();
    for declaration in modules.clone().flat_map(|module| &module.decls) {
        if let DeclKind::Type { decl } = &declaration.kind {
            if let Some(TypeDeclBody::Alias { ty }) = &decl.body {
                aliases.entry(&decl.name.name).or_default().push(&ty.kind);
            }
        }
    }
    let mut written = BTreeMap::<&str, BTreeSet<Shape>>::new();
    for declaration in modules.flat_map(|module| &module.decls) {
        let DeclKind::Impl(implementation) = &declaration.kind else {
            continue;
        };
        let Some(trait_ref) = &implementation.trait_ref else {
            continue;
        };
        let mut pending = vec![&implementation.target.kind];
        let mut seen = BTreeSet::new();
        while let Some(kind) = pending.pop() {
            let name = match kind {
                TypeKind::Record { fields } => {
                    written
                        .entry(last_segment(&trait_ref.name.name))
                        .or_default()
                        .insert(
                            fields
                                .iter()
                                .map(|field| field.label.name.clone())
                                .collect(),
                        );
                    continue;
                }
                TypeKind::Ident { name } | TypeKind::App { callee: name, .. } => {
                    last_segment(&name.name)
                }
                _ => continue,
            };
            if seen.insert(name) {
                pending.extend(aliases.get(name).into_iter().flatten());
            }
        }
    }
    written
}

fn last_segment(name: &str) -> &str {
    name.rsplit(['.', ':']).next().unwrap_or(name)
}

/// レコードの型と、型名を書かないレコードの値を、構文木の全体から探す。
fn collect(value: &Value, shapes: &mut BTreeSet<Shape>) {
    match value {
        Value::Array(values) => values.iter().for_each(|value| collect(value, shapes)),
        Value::Object(entries) => {
            if entries.get("kind").and_then(Value::as_str) == Some("record")
                && !entries.contains_key("type_name")
            {
                let fields = entries.get("fields").and_then(Value::as_array);
                let shape = fields.and_then(|fields| {
                    fields
                        .iter()
                        .map(|field| {
                            // 文字列のキーがあれば、レコードではなく `Json` か `Map` のリテラル。
                            if field.get("quoted").is_some() {
                                return None;
                            }
                            let name = field.get("label").or_else(|| field.get("key"))?;
                            name.get("name")?.as_str().map(str::to_owned)
                        })
                        .collect::<Option<Shape>>()
                });
                shapes.extend(shape.filter(|shape| !shape.is_empty()));
            }
            entries.values().for_each(|value| collect(value, shapes));
        }
        _ => {}
    }
}

/// `impl<T0, T1> Trait for { a: T0, b: T1 } where T0: Trait, T1: Trait`
fn head(name: &str, shape: &Shape) -> String {
    let list = |item: &dyn Fn(usize, &str) -> String| {
        shape
            .iter()
            .enumerate()
            .map(|(index, field)| item(index, field))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "impl<{}> {name} for {{ {} }} where {}",
        list(&|index, _| format!("T{index}")),
        list(&|index, field| format!("{field}: T{index}")),
        list(&|index, _| format!("T{index}: {name}")),
    )
}

fn encode(shape: &Shape) -> String {
    let entries = shape
        .iter()
        .map(|field| format!("(\"{field}\", try self.{field}.encode())"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{} {{\n  fn encode(self: Self) -> Result<Data, EncodeError> = Ok(record([{entries}]))\n}}\n",
        head("Encode", shape)
    )
}

fn decode(shape: &Shape) -> String {
    let entries = shape
        .iter()
        .map(|field| format!("{field}: try field(data, \"{field}\")"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{} {{\n  fn decode(data: Data) -> Result<Self, DecodeError> = Ok({{ {entries} }})\n}}\n",
        head("Decode", shape)
    )
}
