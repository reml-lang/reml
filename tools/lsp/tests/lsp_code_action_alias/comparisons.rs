//! Compares alias candidates and their helpers with the reference implementation and checks the public response.
use super::*;
use reml_syntax::parser::ast::UseTree;
#[path = "leaves.rs"]
mod leaves;
#[path = "original.rs"]
mod original;
fn identity_reference(tree: &UseTree, start: usize, end: usize) -> Option<(String, String, bool)> {
    match tree {
        UseTree::Item {
            path, item, alias, ..
        } => {
            let binding = alias.as_ref().unwrap_or(item);
            (binding.span.start as usize == start && binding.span.end as usize == end).then(|| {
                (
                    item.name.clone(),
                    path.render().trim_start_matches("::").to_string(),
                    alias.is_some(),
                )
            })
        }
        UseTree::StaticItems { path, items } => items.iter().find_map(|item| {
            let definition = item.name.as_ref()?;
            let binding = item.alias.as_ref().unwrap_or(definition);
            (binding.span.start as usize == start && binding.span.end as usize == end).then(|| {
                (
                    definition.name.clone(),
                    path.render().trim_start_matches("::").to_string(),
                    item.alias.is_some(),
                )
            })
        }),
        _ => None,
    }
}
#[test]
fn binding_ranges_and_alias_suffixes_match_original() {
    let sources = [
        "use builtin.std.collections.list::push_back\nfn main() = 1\n",
        "use builtin.std.collections.list::push_back as push\nfn main() = 1\n",
        "use builtin.std.collections.list::{push_back, push_back as push}\nfn main() = 1\n",
        "use owner.path\n",
        "use owner.{child}\n",
        "// 日本😀\nuse builtin.std.collections.list::{push_back, push_back}\n",
    ];
    let mut count = 0;
    for source in sources {
        if let Some(module) = ParserDriver::parse(source).value {
            for declaration in module.uses {
                for start in 0..=source.len() + 1 {
                    for end in [start, start + 1, source.len()] {
                        let (old, a) =
                            measured(|| identity_reference(&declaration.tree, start, end));
                        let (new, b) = measured(|| {
                            leaves::import_binding_identity_at_range(&declaration.tree, start, end)
                        });
                        assert_eq!(new, old);
                        assert_eq!(a, b);
                        count += 1;
                    }
                }
            }
        }
    }
    for name in ["push_back", "日本", "x", "", "x_item"] {
        for limit in 0..=8 {
            let words_owned = (1..=limit)
                .map(|i| {
                    if i == 1 {
                        format!("{name}_item")
                    } else {
                        format!("{name}_item{i}")
                    }
                })
                .collect::<Vec<_>>();
            let words = words_owned
                .iter()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>();
            let mut old = format!("{name}_item");
            let mut new = old.clone();
            let (_, a) = measured(|| {
                let mut suffix = 2usize;
                while words.contains(old.as_str()) {
                    old = format!("{name}_item{suffix}");
                    suffix += 1;
                }
            });
            let (_, b) = measured(|| leaves::choose_unused_import_alias(name, &words, &mut new));
            assert_eq!(new, old);
            assert_eq!(a, b);
            count += 1;
        }
    }
    println!("binding全範囲/alias suffix {count}構成、値/割当同一");
}

#[test]
fn dot_import_conflicts_offer_aliases_in_the_public_code_action() {
    let ensure = reml_api_ids::StdApiId::from_canonical_path("std.errors.ensure").0;
    for (source, path, replacement, id) in [
        ("use std\nuse std\n", "std", "std as std_item", None),
        (
            "use std.errors\nuse std.errors\n",
            "std.errors",
            "errors as errors_item",
            None,
        ),
        (
            "use std.errors.ensure\nuse std.errors.ensure as ensure\n",
            "std.errors.ensure",
            "ensure_item",
            Some(ensure),
        ),
        (
            "use std.{errors.{ensure, ensure}}\n",
            "std.errors.ensure",
            "ensure as ensure_item",
            Some(ensure),
        ),
        (
            "use package(std).errors.{ensure, ensure}\n",
            "std.errors.ensure",
            "ensure as ensure_item",
            None,
        ),
    ] {
        let state = state(source);
        let document = state.documents.get("file:///workspace/hover.reml").unwrap();
        let diagnostic = diagnostics::collect_parser_diagnostics_json(document)
            .into_iter()
            .find(|diagnostic| diagnostic["code"] == "language.use.name_conflict")
            .unwrap_or_else(|| panic!("no name conflict: {source}"));
        let actions = code_actions::build_use_conflict_alias_code_actions(document, &diagnostic);
        assert_eq!(actions.len(), 1, "{source}");
        assert_eq!(actions[0]["data"]["definitionPath"], path);
        assert_eq!(actions[0]["data"]["stdApiId"], json!(id));
        assert_eq!(
            actions[0]["edit"]["documentChanges"][0]["edits"][0]["newText"],
            replacement,
        );
    }
}
#[test]
fn alias_actions_diagnostics_bytes_allocations_and_versions_match_original() {
    let sources=["use builtin.std.collections.list::{push_back, push_back}\nfn main() = 1\n", "use builtin.std.collections.list::{push_back, push_back as push_back}\nlet push_back_item = 1\nlet push_back_item2 = 2\n", "// 日本😀\nuse builtin.std.collections.list::{push_back, push_back}\nfn main() = 1\n", "use owner.path\n", "fn main() = 1\n"];
    let mut count = 0;
    for source in sources {
        let state = state(source);
        let document = state.documents.get("file:///workspace/hover.reml").unwrap();
        let mut inputs = diagnostics::collect_parser_diagnostics_json(document);
        inputs.extend([Value::Null,json!({}),json!({"code":"other"}),json!({"code":"language.use.name_conflict","primary":{"start_line":u64::MAX,"start_col":u64::MAX,"end_line":0,"end_col":0}})]);
        for diagnostic in inputs {
            for _ in 0..2 {
                assert_eq!(
                    original::build_use_conflict_alias_code_actions(document, &diagnostic),
                    code_actions::build_use_conflict_alias_code_actions(document, &diagnostic)
                );
            }
            for _ in 0..5 {
                let (old, a) = measured(|| {
                    original::build_use_conflict_alias_code_actions(document, &diagnostic)
                });
                let (new, b) = measured(|| {
                    code_actions::build_use_conflict_alias_code_actions(document, &diagnostic)
                });
                assert_eq!(new, old);
                assert!(
                    b.0 <= a.0 && b.1 <= a.1,
                    "割当が増えました: 以前 {a:?} 現在 {b:?}"
                );
                assert_eq!(
                    serde_json::to_vec(&new).unwrap(),
                    serde_json::to_vec(&old).unwrap()
                );
                count += 1;
            }
        }
    }
    println!("alias診断/拒否/Unicode/版/Valuebytesalloc {count}反復");
}
#[test]
fn diagnostic_endpoint_unicode_and_invalid_numbers_match_original() {
    let source = "日本😀\r\nuse owner.path\n";
    let state = state(source);
    let document = state.documents.get("file:///workspace/hover.reml").unwrap();
    let positions = [
        Value::Null,
        json!({}),
        json!({"line":0,"character":0}),
        json!({"line":0,"character":3}),
        json!({"line":1,"character":15}),
        json!({"line":u64::MAX,"character":0}),
        json!({"line":0,"character":u64::MAX}),
        json!({"line":-1,"character":0}),
    ];
    for position in positions {
        let range = json!({"start":position});
        for endpoint in ["start", "end"] {
            let reference = (|| {
                let position = range.get(endpoint)?;
                positions::lsp_position_to_byte_offset(
                    &document.text,
                    u32::try_from(position.get("line")?.as_u64()?).ok()?,
                    u32::try_from(position.get("character")?.as_u64()?).ok()?,
                )
            })();
            assert_eq!(
                leaves::diagnostic_endpoint_offset(document, &range, endpoint),
                reference
            );
        }
    }
}
