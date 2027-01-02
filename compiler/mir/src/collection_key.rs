//! Key type information retained by native collections.
//!
//! Distinguishes `Option` layers with the same pointer representation, selects `Result` payload types,
//! and tells native collections to compare byte sequence contents across carriers.
//! Node references also support recursive sum types. Plain keys use the existing value tags for comparison.

use super::{rewrite_type_identifiers, MirSumType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type RecordKeyTypes = BTreeMap<String, Vec<(String, String)>>;
const LAYOUT_VERSION: u32 = 1;

pub fn display_bytes_key(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::from("0x");
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to a String cannot fail");
    }
    text
}

/// The typed variant appends the address and length of the compiler-generated layout to the original arguments.
pub fn typed_collection_symbol(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "reml_std_collections_iter_max_with_key_v1" => "reml_iter_max_with_key_typed_v1",
        "reml_std_collections_iter_collect_set" | "reml_iter_collect_set_propagating" => {
            "reml_iter_collect_set_typed"
        }
        "reml_std_collections_iter_collect_map" | "reml_iter_collect_map_propagating" => {
            "reml_iter_collect_map_typed"
        }
        "reml_std_collections_iter_collect_table_v2" | "reml_iter_collect_table_propagating_v2" => {
            "reml_iter_collect_table_typed_v2"
        }
        "reml_std_collections_map_from_pairs" => "reml_map_from_pairs_typed",
        "reml_std_collections_map_from_list" => "reml_map_from_list_typed",
        "reml_std_collections_map_empty" | "reml_std_collections_map_empty_map" => {
            "reml_map_empty_typed"
        }
        "reml_table_new_checked_v2" => "reml_table_new_typed_v2",
        "reml_std_collections_set_from_list" => "reml_set_from_list_typed",
        "reml_std_collections_set_empty" | "reml_std_collections_set_empty_set" => {
            "reml_set_empty_typed"
        }
        _ => return None,
    })
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct CollectionKeyLayout {
    version: u32,
    pub nodes: Vec<KeyNode>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub enum KeyNode {
    Plain,
    Bytes,
    NullaryAdt,
    Option(usize),
    Result { ok: usize, err: usize },
    Tuple(Vec<usize>),
    Record(BTreeMap<String, usize>),
    Sum(BTreeMap<String, Vec<usize>>),
}

impl CollectionKeyLayout {
    pub fn for_collection(
        result: &str,
        records: &RecordKeyTypes,
        sums: &[MirSumType],
    ) -> Option<Self> {
        let mut result = result.trim();
        let key = loop {
            let (name, args) = type_application(result)?;
            match (name, args.as_slice()) {
                ("Result", [value, _]) | ("CollectOutcome", [value]) => result = value,
                ("Map" | "Table", [key, _]) | ("Set", [key]) => break *key,
                _ => return None,
            }
        };
        Self::for_storage_key(key, records, sums)
    }

    pub fn for_max_with_key(
        result: &str,
        records: &RecordKeyTypes,
        sums: &[MirSumType],
    ) -> Option<Self> {
        let ("Option", values) = type_application(result.trim())? else {
            return None;
        };
        let [pair] = values.as_slice() else {
            return None;
        };
        let ("Tuple", fields) = type_application(pair)? else {
            return None;
        };
        let [_, key] = fields.as_slice() else {
            return None;
        };
        Self::for_storage_key(key, records, sums)
    }

    fn for_storage_key(key: &str, records: &RecordKeyTypes, sums: &[MirSumType]) -> Option<Self> {
        let layout = Self::for_type(key, records, sums)?;
        layout
            .nodes
            .iter()
            .any(|node| {
                matches!(
                    node,
                    KeyNode::Bytes | KeyNode::Option(_) | KeyNode::Result { .. }
                )
            })
            .then_some(layout)
    }

    pub fn for_adt_equality(
        ty: &str,
        records: &RecordKeyTypes,
        sums: &[MirSumType],
    ) -> Option<Self> {
        let layout = Self::for_type(ty, records, sums)?;
        matches!(
            layout.nodes.first(),
            Some(
                KeyNode::Option(_) | KeyNode::Result { .. } | KeyNode::Sum(_) | KeyNode::NullaryAdt
            )
        )
        .then_some(layout)
    }

    /// Leaves the comparison to the tags that the values carry.
    pub fn plain() -> Self {
        Self {
            version: LAYOUT_VERSION,
            nodes: vec![KeyNode::Plain],
        }
    }

    pub fn for_type(ty: &str, records: &RecordKeyTypes, sums: &[MirSumType]) -> Option<Self> {
        let mut builder = LayoutBuilder {
            records,
            sums,
            nodes: Vec::new(),
            indices: BTreeMap::new(),
            expanding: Vec::new(),
        };
        builder.resolve(ty)?;
        Some(Self {
            version: LAYOUT_VERSION,
            nodes: builder.nodes,
        })
    }

    pub fn valid(&self) -> bool {
        if self.version != LAYOUT_VERSION || self.nodes.is_empty() {
            return false;
        }
        let within_layout = |id: &usize| *id < self.nodes.len();
        self.nodes.iter().all(|node| match node {
            KeyNode::Plain | KeyNode::Bytes | KeyNode::NullaryAdt => true,
            KeyNode::Option(child) => {
                // A `Some(T)` can resolve to the same physical pointer, so reject cycles consisting only of `Option`.
                let mut next = *child;
                for _ in 0..self.nodes.len() {
                    match self.nodes.get(next) {
                        Some(KeyNode::Option(child)) => next = *child,
                        Some(_) => return true,
                        None => return false,
                    }
                }
                false
            }
            KeyNode::Result { ok, err } => within_layout(ok) && within_layout(err),
            KeyNode::Tuple(fields) => fields.iter().all(within_layout),
            KeyNode::Record(fields) => fields.values().all(within_layout),
            KeyNode::Sum(variants) => variants.values().flatten().all(within_layout),
        })
    }
}

struct LayoutBuilder<'a> {
    records: &'a RecordKeyTypes,
    sums: &'a [MirSumType],
    nodes: Vec<KeyNode>,
    indices: BTreeMap<String, usize>,
    expanding: Vec<(&'a str, usize)>,
}

impl<'a> LayoutBuilder<'a> {
    fn resolve(&mut self, token: &str) -> Option<usize> {
        let token = token.trim();
        if let Some(index) = self.indices.get(token) {
            return Some(*index);
        }
        let index = self.nodes.len();
        self.indices.insert(token.to_owned(), index);
        self.nodes.push(KeyNode::Plain);
        let node = if let Some(fields) = self.records.get(token) {
            KeyNode::Record(
                fields
                    .iter()
                    .map(|(name, ty)| Some((name.clone(), self.resolve(ty)?)))
                    .collect::<Option<_>>()?,
            )
        } else if let Some(sum) = self.sums.iter().find(|sum| sum.name == token) {
            self.sum_node(sum, &[], token.len())?
        } else if matches!(token, "Bytes" | "bytes") {
            KeyNode::Bytes
        } else if matches!(
            token,
            "IoErrorKind"
                | "std.io.IoErrorKind"
                | "PathErrorKind"
                | "std.path.PathErrorKind"
                | "UrlErrorKind"
                | "std.net.UrlErrorKind"
                | "UnicodeErrorKind"
                | "std.text.UnicodeErrorKind"
                | "TextPositionErrorKind"
                | "std.text.TextPositionErrorKind"
                | "ArchiveFormat"
                | "official.archive.ArchiveFormat"
                | "ArchiveErrorKind"
                | "official.archive.ArchiveErrorKind"
                | "FfiErrorKind"
                | "std.c.FfiErrorKind"
                | "GpuErrorKind"
                | "std.gpu.GpuErrorKind"
                | "GuiErrorKind"
                | "std.gui.native.GuiErrorKind"
                | "GuiEvent"
                | "std.gui.native.GuiEvent"
                | "GuiMessageKind"
                | "std.gui.native.GuiMessageKind"
                | "GuiRenderer"
                | "std.gui.native.GuiRenderer"
                | "AudioErrorKind"
                | "profile.audio.AudioErrorKind"
                | "AudioEventKind"
                | "profile.audio.AudioEventKind"
                | "AudioTakeReason"
                | "profile.audio.AudioTakeReason"
                | "ImageErrorKind"
                | "std.image.ImageErrorKind"
        ) {
            KeyNode::NullaryAdt
        } else if let Some((name, args)) = type_application(token) {
            match (name, args.as_slice()) {
                ("Option", [child]) => KeyNode::Option(self.resolve(child)?),
                ("Result", [ok, err]) => KeyNode::Result {
                    ok: self.resolve(ok)?,
                    err: self.resolve(err)?,
                },
                ("Tuple", _) => KeyNode::Tuple(
                    args.into_iter()
                        .map(|ty| self.resolve(ty))
                        .collect::<Option<_>>()?,
                ),
                _ => match self.sums.iter().find(|sum| sum.name == name) {
                    Some(sum) => self.sum_node(sum, &args, token.len())?,
                    None => KeyNode::Plain,
                },
            }
        } else if let Some(body) = token
            .strip_prefix('{')
            .and_then(|token| token.strip_suffix('}'))
        {
            let mut fields = BTreeMap::new();
            for field in split_fields(body).ok()? {
                let (name, ty) = field.split_once(':')?;
                fields.insert(name.trim().to_owned(), self.resolve(ty)?);
            }
            KeyNode::Record(fields)
        } else {
            KeyNode::Plain
        };
        self.nodes[index] = node;
        Some(index)
    }

    fn sum_node(&mut self, sum: &'a MirSumType, args: &[&str], len: usize) -> Option<KeyNode> {
        if sum.type_parameters.len() != args.len() {
            return None;
        }
        // 同じ実型への再帰は indices で解決済み。Nest<Option<T>> のように
        // 引数が際限なく増える再帰では有限の比較レイアウトを作れない。
        if self
            .expanding
            .iter()
            .any(|&(name, size)| name == sum.name && len > size)
        {
            return None;
        }
        self.expanding.push((&sum.name, len));
        let mut variants = BTreeMap::new();
        for variant in &sum.variants {
            let mut fields = Vec::with_capacity(variant.parameters.len());
            for ty in &variant.parameters {
                let child = if args.is_empty() {
                    self.resolve(ty)?
                } else {
                    let concrete = rewrite_type_identifiers(ty, |id| {
                        let i = sum.type_parameters.iter().position(|param| param == id)?;
                        Some(args[i].to_owned())
                    });
                    self.resolve(&concrete)?
                };
                fields.push(child);
            }
            variants.insert(variant.name.clone(), fields);
        }
        self.expanding.pop();
        Some(KeyNode::Sum(variants))
    }
}

fn type_application(token: &str) -> Option<(&str, Vec<&str>)> {
    let (name, body) = token.strip_suffix('>')?.split_once('<')?;
    Some((name.trim(), split_fields(body).ok()?))
}

/// Splits a type label only at its outermost commas.
pub fn split_fields(fields: &str) -> Result<Vec<&str>, String> {
    if fields.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    let mut closers = Vec::new();
    let mut start = 0;
    for (index, character) in fields.char_indices() {
        match character {
            '<' => closers.push('>'),
            '{' => closers.push('}'),
            '[' => closers.push(']'),
            '(' => closers.push(')'),
            '>' if fields[..index].ends_with('-') => {}
            '>' | '}' | ']' | ')' => {
                if closers.pop() != Some(character) {
                    return Err("集約型の区切りが不正です".into());
                }
            }
            ',' if closers.is_empty() => {
                result.push(fields[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if !closers.is_empty() {
        return Err("集約型の区切りが不正です".into());
    }
    result.push(fields[start..].trim());
    Ok(result)
}

#[cfg(test)]
mod generic_sum_tests {
    use super::*;
    use crate::MirSumVariant;

    fn chain(tail: &str) -> MirSumType {
        MirSumType {
            name: "Chain".into(),
            type_parameters: vec!["'t1".into()],
            variants: vec![MirSumVariant {
                name: "Link".into(),
                parameters: vec!["Option<'t1>".into(), tail.into()],
            }],
        }
    }

    #[test]
    fn substitutes_nested_arguments_and_reuses_recursive_node() {
        let layout = CollectionKeyLayout::for_adt_equality(
            "Chain<Bytes>",
            &RecordKeyTypes::new(),
            &[chain("Chain<'t1>")],
        )
        .unwrap();
        assert!(layout.valid());
        let KeyNode::Sum(variants) = &layout.nodes[0] else {
            panic!()
        };
        assert_eq!(variants["Link"], [1, 0]);
        assert!(matches!(layout.nodes[1], KeyNode::Option(2)));
        assert!(matches!(layout.nodes[2], KeyNode::Bytes));
    }

    #[test]
    fn expanding_recursion_does_not_build_an_unbounded_layout() {
        let layout = CollectionKeyLayout::for_adt_equality(
            "Chain<i64>",
            &RecordKeyTypes::new(),
            &[chain("Chain<Option<'t1>>")],
        );
        assert!(layout.is_none());
    }
}
