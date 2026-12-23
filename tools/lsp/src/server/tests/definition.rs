//! `textDocument/definition` の位置の単位、識別子、字句スコープの回帰試験。
use super::super::definition::build_definition_response;
use super::super::positions::utf16_column_to_byte_offset;
use super::super::symbol_lookup::{scan_identifier_words, selected_identifier_range};
use super::*;
use crate::lsp::session::DocumentStore;

/// `source` 内の `name` の `at` 番目（0 始まり）にカーソルを置き、移動先のバイト位置を返す。
fn definition_offset(source: &str, name: &str, at: usize) -> Option<usize> {
    let uri = "file:///workspace/definition_scope.reml";
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {"uri": uri, "languageId": "reml", "version": 1, "text": source}
        }))
        .unwrap(),
    );
    let offset = source.match_indices(name).nth(at).expect("参照位置").0;
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let result = build_definition_response(
        JsonRpcId::Number(1),
        Some(json!({
            "textDocument": {"uri": uri},
            "position": {
                "line": source[..offset].matches('\n').count(),
                "character": source[line_start..offset].encode_utf16().count(),
            },
        })),
        &documents,
    )
    .result
    .unwrap();
    let range = &result.as_array().unwrap().first()?["range"];
    let to_offset = |position: &Value| {
        let line = position["line"].as_u64().unwrap() as usize;
        let character = position["character"].as_u64().unwrap() as u32;
        let start = source
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>();
        let content = source[start..].lines().next().unwrap_or("");
        start + utf16_column_to_byte_offset(content, character).expect("UTF-16の桁")
    };
    let start = to_offset(&range["start"]);
    assert_eq!(&source[start..to_offset(&range["end"])], name);
    Some(start)
}

#[track_caller]
fn assert_definition(source: &str, name: &str, from: usize, to: usize) {
    let expected = source.match_indices(name).nth(to).expect("定義位置").0;
    assert_eq!(
        definition_offset(source, name, from),
        Some(expected),
        "{from} 番目の `{name}`\n{source}"
    );
}

#[test]
fn definition_columns_are_utf16_units() {
    let source = "fn main() -> int = { let _note = \"日本語😀\"; target() }\n\
                  fn other() -> string = \"日本語😀\"  fn target() -> int = 1\r\n";
    assert_definition(source, "target", 0, 1);
}

#[test]
fn definition_resolves_unicode_names() {
    let source = "fn 合計(値1: int) -> int = 値1 + 1\nfn main() -> int = 合計(2)\n";
    assert_definition(source, "合計", 1, 0);
    assert_definition(source, "値1", 1, 0);
}

#[test]
fn definition_prefers_parameters_and_locals_over_top_level_names() {
    let source = "fn value() -> int = 1\n\
                  fn twice(value: int) -> int = value + value\n\
                  fn local() -> int = {\n  let value = 2\n  value\n}\n\
                  fn outer() -> int = value()\n";
    assert_definition(source, "value", 2, 1);
    assert_definition(source, "value", 3, 1);
    assert_definition(source, "value", 5, 4);
    assert_definition(source, "value", 6, 0);
}

#[test]
fn definition_follows_nested_shadowing() {
    let source = "fn main() -> int = {\n  let n = 1\n  let m = {\n    let n = n + 1\n    n\n  }\n  n + m\n}\n";
    let at = |nth| source.match_indices("n").nth(nth).unwrap().0;
    let name_at = |line: &str, delta: usize| source.find(line).unwrap() + delta;
    let outer = name_at("let n = 1", 4);
    let inner = name_at("let n = n", 4);
    let resolve = |offset: usize| {
        let nth = (0..).find(|&nth| at(nth) == offset).unwrap();
        definition_offset(source, "n", nth)
    };
    assert_eq!(resolve(name_at("let n = n", 8)), Some(outer));
    assert_eq!(resolve(name_at("    n\n", 4)), Some(inner));
    assert_eq!(resolve(name_at("n + m", 0)), Some(outer));
}

#[test]
fn definition_resolves_pattern_bindings() {
    for source in [
        "fn item() -> int = 0\nfn main() -> int = {\n  let apply = fn(item: int) = item + 1\n  apply(2)\n}\n",
        "fn item() -> int = 0\nfn main() -> int = {\n  let apply = fn(item: int) -> int = item\n  apply(2)\n}\n",
        "fn item() -> int = 0\nfn main() -> int = match 1 with\n  | item -> item\n",
        "fn item() -> int = 0\nfn main() -> int = {\n  for item in [1, 2] {\n    item\n  }\n  0\n}\n",
        "fn item() -> int = 0\nfn main() -> int = {\n  let (item, rest) = (1, 2)\n  item + rest\n}\n",
        "fn item() -> int = 0\nfn main() -> int = {\n  var item = 1\n  item = 2\n  0\n}\n",
        "fn item() -> int = 0\nfn main() -> string = {\n  let item = 1\n  f\"{item}\"\n}\n",
        "fn item() -> int = 0\nfn main() = {\n  let item = 1\n  { item: item }\n}\n",
    ] {
        let uses = source.match_indices("item").count();
        // 2 番目が束縛、最後が参照。レコードのキーは参照に数えない。
        assert_definition(source, "item", uses - 1, 1);
    }
}

#[test]
fn identifier_selection_follows_unicode_identifier_rules() {
    let selected = |text: &'static str, offset| {
        selected_identifier_range(text, offset).map(|(start, end)| &text[start..end])
    };
    assert_eq!(selected("(値_1)", 1), Some("値_1"));
    assert_eq!(selected("e\u{301}x + 1", 0), Some("e\u{301}x"));
    assert_eq!(selected("😀name", 4), Some("name"));
    assert_eq!(selected("😀", 0), None);
    assert_eq!(selected("123", 1), None);
    assert_eq!(
        scan_identifier_words("a値、値 a"),
        [(0, "a値"), (7, "値"), (11, "a")]
    );
}
