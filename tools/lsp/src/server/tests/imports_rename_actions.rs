//! Regression tests for imports, rename, and code actions.
use super::*;

#[test]
fn retired_path_quick_fix_uses_the_exact_spelling() {
    for (source, expected) in [
        ("pub use builtin.std.collections.list as List", Some("std")),
        ("use root.日本 as Local", Some("package")),
        ("use ::std.collections.list as List", None),
        ("use root.std.local as Local", None),
        ("use builtin /* keep */ .std.text", None),
        ("fn bytes() = type(MemoryLayout<int>)::size", Some(".")),
        ("module :: /* keep */ Workspace.Sample", Some("")),
        ("use Workspace.Sample as Sample", None),
    ] {
        let document = OpenDocument {
            uri: "file:///workspace/main.reml".into(),
            language_id: Some("reml".into()),
            version: 7,
            text: format!("{source}\nfn main() = 0\n"),
            last_saved_version: None,
            syntax_limits: Default::default(),
        };
        let diagnostic = collect_parser_diagnostics_json(&document)
            .into_iter()
            .find(|diagnostic| {
                matches!(
                    diagnostic["code"].as_str(),
                    Some(
                        "language.path.legacy_anchor"
                            | "language.path.legacy_type_owner_separator"
                            | "language.path.legacy_module_anchor"
                            | "language.path.explicit_origin_required"
                    )
                )
            })
            .expect("旧パス表記の診断");
        let actions = build_canonical_compatibility_code_actions(&document, &diagnostic);
        assert_eq!(actions.len(), usize::from(expected.is_some()), "{source}");
        if let Some(expected) = expected {
            assert!(actions[0]
                .to_string()
                .contains(&format!("\"newText\":\"{expected}\"")));
        }
    }
}

#[test]
fn grouped_static_import_completion_is_owner_scoped_and_identity_backed() {
    let source = "use std.collections.list.{pu";
    let context = static_item_completion_context(source, 0, source.len() as u32)
        .expect("grouped static import context");
    assert_eq!(context.owner, "std.collections.list");
    assert_eq!(context.prefix, "pu");
    let items = build_static_item_completion_items(&context);
    let push_back = items
        .iter()
        .find(|item| item.get("label") == Some(&json!("push_back")))
        .expect("push_back completion");
    assert_eq!(
        push_back.pointer("/data/canonicalPath"),
        Some(&json!("std.collections.list.push_back"))
    );
    assert_eq!(
        push_back.pointer("/data/importKind"),
        Some(&json!("static_item"))
    );
    assert!(push_back.pointer("/data/stdApiId").is_some());

    let duplicate = "pub use std.collections.list.{push_back, pu";
    let context = static_item_completion_context(duplicate, 0, duplicate.len() as u32)
        .expect("duplicate context");
    let items = build_static_item_completion_items(&context);
    let push_back = items
        .iter()
        .find(|item| item.get("label") == Some(&json!("push_back")))
        .expect("aliased push_back completion");
    assert_eq!(
        push_back.get("insertText"),
        Some(&json!("push_back as push_back_item"))
    );
}

#[test]
fn every_library_layer_offers_its_items() {
    let source = "use base.intrinsics.{ho";
    let context = static_item_completion_context(source, 0, source.len() as u32).unwrap();
    assert_eq!(context.owner, "base.intrinsics");
    let items = build_static_item_completion_items(&context);
    let hold = items
        .iter()
        .find(|item| item.get("label") == Some(&json!("hold")))
        .expect("hold completion");
    assert_eq!(
        hold.pointer("/data/canonicalPath"),
        Some(&json!("base.intrinsics.hold"))
    );

    let source = "use base.intrinsics as C\nfn f() = C.null()\n";
    let hover = build_standard_import_hover(source, 0, 23).expect("名前空間の情報");
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("base.intrinsics"));
    let edit = rename_import(source, "C\n", "Raw").expect("名前空間の名前変更");
    assert_eq!(
        edit["changes"]["file:///workspace/main.reml"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn imported_static_alias_hover_reports_definition_identity() {
    let source = concat!(
        "use std.collections.{list.{push_back as append}}\n",
        "fn f(xs: List<int>) = append(xs, 1)\n",
        "fn field(value: {append: int}) = value.append\n",
        "fn shadow(append: int) = append\n",
    );
    let hover = build_standard_import_hover(source, 1, 24).expect("導入名の情報");
    let value = hover
        .pointer("/contents/value")
        .and_then(Value::as_str)
        .unwrap();
    assert!(value.contains("ローカル名 `append`"));
    assert!(value.contains("定義 `std.collections.list.push_back`"));
    assert!(value.contains("パッケージ `builtin`"));
    assert!(value.contains("API ID"));
    assert!(build_standard_import_hover(source, 2, 41).is_none());
    assert!(build_standard_import_hover(source, 3, 27).is_none());
}

#[test]
fn imported_static_rename_adds_or_updates_alias_without_renaming_definition() {
    let source = "use std.collections.list.push_back\nfn f(xs: List<int>) = push_back(xs, 1)\n";
    let edit = rename_import(source, "push_back", "append").expect("別名を追加する編集");
    let edits = edit
        .pointer("/changes/file:~1~1~1workspace~1main.reml")
        .and_then(Value::as_array)
        .expect("document edits");
    assert_eq!(edits.len(), 2);
    assert!(edits
        .iter()
        .any(|edit| { edit.get("newText") == Some(&json!("push_back as append")) }));
    assert!(edits
        .iter()
        .any(|edit| edit.get("newText") == Some(&json!("append"))));

    let aliased =
        "use std.collections.list.{push_back as append}\nfn f(xs: List<int>) = append(xs, 1)\n";
    let edit = rename_import(aliased, "append", "add_last").expect("別名を変更する編集");
    let encoded = serde_json::to_string(&edit).unwrap();
    assert!(!encoded.contains("push_back as add_last"));
    assert!(encoded.contains("add_last"));
}

fn rename_import(source: &str, spelling: &str, new_name: &str) -> Option<Value> {
    let parsed = crate::parser::ParserDriver::parse(source);
    let offset = source.find(spelling)?;
    let token = super::super::imports::identifier_at(&parsed.tokens, offset)?;
    build_standard_import_rename_edit(
        "file:///workspace/main.reml",
        source,
        &parsed,
        token,
        new_name,
    )
}

#[test]
fn imported_rename_preserves_other_bindings_and_utf16_ranges() {
    let source = concat!(
        "use std.collections.list.{push_back as 追加, push_back as another}\n",
        "fn f(xs: List<int>) = { let _ = \"🍎\"; 追加(xs, 1) }\n",
        "fn field(x: {追加: int}) = x.追加\n",
        "fn shadow(追加: int) = 追加\n",
        "fn same_api(xs: List<int>) = another(xs, 1)\n",
        "fn text() = \"追加\"\n",
    );
    let edit = rename_import(source, "追加", "末尾追加").expect("UTF-16の名前変更");
    let edits = edit["changes"]["file:///workspace/main.reml"]
        .as_array()
        .unwrap();
    assert_eq!(edits.len(), 2, "{edits:?}");
    let call = source.lines().nth(1).unwrap();
    let start = call.split("追加").next().unwrap().encode_utf16().count();
    assert_eq!(
        edits[1]["range"]["start"],
        json!({ "line": 1, "character": start })
    );
    assert_eq!(
        edits[1]["range"]["end"],
        json!({ "line": 1, "character": start + 2 })
    );
    assert!(rename_import(source, "追加", "another").is_none());
}

#[test]
fn imported_rename_edits_interpolations_and_preserves_literal_text_and_shadowing() {
    let source = concat!(
        "use std.collections.list.{len as count}\n",
        r#"fn text(xs: List<int>) = "🍎 \u{7B} count size { count(xs) } { \"nested {count(xs)}\" }""#,
        "\n",
        r#"fn shadow(count: int) = "count {count}""#,
        "\n",
    );
    let parsed = crate::parser::ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let tokens = super::super::imports::reference_tokens(&parsed);
    let offset = source.find("count(xs)").unwrap();
    let token = super::super::imports::identifier_at(&tokens, offset).unwrap();
    let edit = build_standard_import_rename_edit(
        "file:///workspace/main.reml",
        source,
        &parsed,
        token,
        "size",
    )
    .expect("補間式からの名前変更");
    let edits = edit["changes"]["file:///workspace/main.reml"]
        .as_array()
        .unwrap();
    assert_eq!(edits.len(), 3, "{edits:?}");
    let line = source.lines().nth(1).unwrap();
    for (edit, (offset, _)) in edits[1..].iter().zip(line.match_indices("count(xs)")) {
        let start = line[..offset].encode_utf16().count() as u32;
        assert_eq!(
            edit["range"],
            json!({
                "start": { "line": 1, "character": start },
                "end": { "line": 1, "character": start + 5 }
            })
        );
        let hover = build_standard_import_hover(source, 1, start).expect("補間式のホバー");
        assert!(hover["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("std.collections.list.len"));
    }
    let literal_offset = source.find("count size").unwrap();
    assert!(super::super::imports::identifier_at(&tokens, literal_offset).is_none());
    let shadow_offset = source.rfind("{count}").unwrap() + 1;
    let shadow = super::super::imports::identifier_at(&tokens, shadow_offset).unwrap();
    assert!(build_standard_import_rename_edit(
        "file:///workspace/main.reml",
        source,
        &parsed,
        shadow,
        "size",
    )
    .is_none());
}

#[test]
fn namespace_alias_rename_follows_resolved_member_accesses() {
    let source = concat!(
        "use std.collections.{list as Seq}\n",
        "fn f(xs: List<int>) = Seq.push_back(xs, 1)\n",
        "fn member_value() = Seq.push_back\n",
    );
    let hover = build_standard_import_hover(source, 1, 24).expect("名前空間の情報");
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("std.collections.list"));
    let edit = rename_import(source, "Seq", "Sequence").expect("名前空間の名前変更");
    let edits = edit["changes"]["file:///workspace/main.reml"]
        .as_array()
        .unwrap();
    assert_eq!(edits.len(), 3, "{edits:?}");
    assert!(edits.iter().all(|edit| edit["newText"] == "Sequence"));
}

#[test]
fn rename_request_keeps_an_import_and_a_same_named_function_separate() {
    use super::super::rename::build_rename_response;
    use crate::lsp::session::DocumentStore;

    let imported = "file:///workspace/imported.reml";
    let local = "file:///workspace/local.reml";
    let mut documents = DocumentStore::new();
    for (uri, text) in [
        (
            imported,
            concat!(
                "use std.collections.list.{push_back as append}\n",
                "fn f(xs: List<int>) = append(xs, 1)\n",
                "fn message() = \"append\"\n",
            ),
        ),
        (local, "fn append(x: int) = x\nfn call() = append(42)\n"),
    ] {
        documents.apply_did_open(
            serde_json::from_value(json!({
                "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": text }
            }))
            .unwrap(),
        );
    }
    let rename = |uri, line, character| {
        build_rename_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "newName": "add_last"
            })),
            &documents,
            &super::super::project::ProjectContext::default(),
        )
        .result
        .unwrap()
    };
    for (uri, character) in [(imported, 24), (local, 14)] {
        let result = rename(uri, 1, character);
        let changes = result["changes"].as_object().expect("名前変更の編集");
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!(changes[uri].as_array().unwrap().len(), 2);
    }
    assert!(rename(imported, 2, 18).is_null());
}

#[test]
fn project_import_rename_uses_open_sources_inside_the_package() {
    use super::super::{
        hover::build_hover_response, project::ProjectContext, rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;

    let root = json!({ "rootUri": "file:///workspace" });
    let project = ProjectContext::initialize(Some(&root), &[]).unwrap();
    let main = "file:///workspace/src/main.reml";
    let definition = "file:///workspace/lib/tools.reml";
    let mut documents = DocumentStore::new();
    for (uri, text) in [
        (
            main,
            concat!(
                "module Workspace.Main\n",
                "use package.Workspace.Tools.{twice as double}\n",
                "use std.collections.list.{push_back as append}\n",
                "fn calculate(xs: List<int>) = append(xs, double(21))\n",
                "fn shadow(double: int) = double\n",
            ),
        ),
        (
            definition,
            "module Workspace.Tools\npub fn twice(value: int) -> int = value * 2\n",
        ),
        (
            "file:///other/tools.reml",
            "module Workspace.Tools\npub fn twice(value: String) = value\n",
        ),
    ] {
        documents.apply_did_open(
            serde_json::from_value(json!({
                "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": text }
            }))
            .unwrap(),
        );
    }
    let position = |line, character| {
        json!({
            "textDocument": { "uri": main },
            "position": { "line": line, "character": character },
            "newName": "renamed"
        })
    };
    let rename = |documents: &DocumentStore, params| {
        build_rename_response(JsonRpcId::Number(1), Some(params), documents, &project)
            .result
            .unwrap()
    };
    for (character, expected) in [
        (43, "Workspace.Tools.twice"),
        (33, "std.collections.list.push_back"),
    ] {
        let params = position(3, character);
        let hover = build_hover_response(
            JsonRpcId::Number(1),
            Some(params.clone()),
            &documents,
            &project,
        )
        .result
        .unwrap();
        assert!(
            hover["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{hover:?}",
        );
        let edit = rename(&documents, params);
        let changes = edit["changes"].as_object().expect("名前変更の編集");
        assert_eq!(changes.len(), 1);
        let edits = changes[main].as_array().unwrap();
        assert_eq!(edits.len(), 2, "{edits:?}");
        assert_eq!(edits[1]["range"]["start"]["line"], 3);
    }
    assert!(rename(&documents, position(4, 26)).is_null());
    documents.close(definition);
    assert!(rename(&documents, position(3, 43)).is_null());
}

#[test]
fn manifest_imports_use_disk_sources_with_open_document_overlays() {
    use super::super::project::ProjectContext;
    use crate::{lsp::session::DocumentStore, parser::ParserDriver};
    use std::fs;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir_all(root.join("code/bin")).unwrap();
    fs::create_dir_all(root.join("code/nested")).unwrap();
    fs::create_dir_all(root.join("code/target")).unwrap();
    fs::write(
        root.join("reml.toml"),
        "[build]\nentry = 'code/bin/main.reml'\nsource_root = 'code'\n",
    )
    .unwrap();
    let main = root.join("code/bin/main.reml");
    let tools = root.join("code/nested/tools.reml");
    let consumer = concat!(
        "module Workspace.Main\n",
        "use package.Workspace.Tools.twice as compute\n",
        "fn main() -> int = compute(21)\n",
    );
    let original = "module Workspace.Tools\npub fn twice(value: int) -> int = value * 2\n";
    let missing = "module Workspace.Tools\npub fn other(value: int) -> int = value\n";
    fs::write(&main, consumer).unwrap();
    fs::write(&tools, original).unwrap();
    fs::write(root.join("outside.reml"), missing).unwrap();
    let ignored = root.join("code/target/ignored.reml");
    fs::write(&ignored, missing).unwrap();

    let file_uri = |path: &std::path::Path| {
        let path = path
            .to_str()
            .unwrap()
            .replace('\\', "/")
            .replace('%', "%25")
            .replace('#', "%23")
            .replace('?', "%3F")
            .replace(' ', "%20");
        let prefix = if path.starts_with('/') {
            "file://"
        } else {
            "file:///"
        };
        format!("{prefix}{path}")
    };
    let root_uri = file_uri(root);
    let main_uri = file_uri(&main);
    let tools_uri = file_uri(&tools);
    let project = ProjectContext::initialize(Some(&json!({"rootUri": root_uri})), &[]).unwrap();
    let parsed = ParserDriver::parse(consumer);
    let mut documents = DocumentStore::new();
    let open = |documents: &mut DocumentStore, uri: &str, text: &str| {
        documents.apply_did_open(
            serde_json::from_value(json!({
                "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": text }
            }))
            .unwrap(),
        );
    };
    let resolved = |documents: &DocumentStore| {
        project
            .inspect_import(documents, &main_uri, &parsed, "compute")
            .is_some_and(|target| target.can_rename && target.definition == "Workspace.Tools.twice")
    };

    open(&mut documents, &main_uri, consumer);
    assert!(resolved(&documents));
    fs::write(&tools, missing).unwrap();
    assert!(!resolved(&documents));
    open(&mut documents, &tools_uri, original);
    assert!(resolved(&documents));
    documents.close(&tools_uri);
    assert!(!resolved(&documents));
    fs::write(&tools, original).unwrap();
    assert!(resolved(&documents));
    fs::remove_file(&tools).unwrap();
    assert!(!resolved(&documents));
    for excluded in [root.join("outside.reml"), ignored] {
        let uri = file_uri(&excluded);
        open(&mut documents, &uri, original);
        assert!(!resolved(&documents));
        documents.close(&uri);
    }
    let moved = root.join("code/nested/moved.reml");
    let moved_uri = file_uri(&moved);
    open(&mut documents, &moved_uri, original);
    assert!(resolved(&documents));
    documents.close(&moved_uri);
    assert!(!resolved(&documents));
    fs::write(moved, original).unwrap();
    assert!(resolved(&documents));
}

#[test]
fn public_reexport_rename_keeps_an_unaliased_original_and_edits_closed_consumers() {
    use super::super::{
        project::{file_uri, ProjectContext},
        rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;
    use std::fs;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("reml.toml"), "[build]\nentry = 'src/main.reml'\n").unwrap();
    let owner = root.join("src/facade.reml");
    let consumer = root.join("src/main.reml");
    let source = concat!(
        "module Workspace.Facade\n",
        "pub use package.Workspace.Origin.twice\n",
        "pub fn call(value: int) -> int = twice(value)\n",
    );
    fs::write(&owner, source).unwrap();
    fs::write(
        &consumer,
        concat!(
            "module Workspace.Main\n",
            "use package.Workspace.Facade.twice\n",
            "use package.Workspace.Facade.{twice as retained}\n",
            "use package.Workspace.Origin.{twice as original}\n",
            "fn main() -> int = twice(7) + retained(7) + original(7)\n",
        ),
    )
    .unwrap();
    fs::write(
        root.join("src/origin.reml"),
        "module Workspace.Origin\npub fn twice(value: int) -> int = value * 2\n",
    )
    .unwrap();
    let uri = file_uri(&owner).unwrap();
    let root_uri = file_uri(root).unwrap();
    let project = ProjectContext::initialize(Some(&json!({ "rootUri": root_uri })), &[]).unwrap();
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": source }
        }))
        .unwrap(),
    );
    let rename = build_rename_response(
        JsonRpcId::Number(1),
        Some(json!({
            "textDocument": { "uri": uri },
            "position": { "line": 1, "character": 35 },
            "newName": "compute",
        })),
        &documents,
        &project,
    )
    .result
    .unwrap();
    let changes = rename["changes"].as_object().expect("公開名を変更する編集");
    assert_eq!(changes.len(), 2);
    let owner_edits = changes[&uri].as_array().unwrap();
    assert_eq!(owner_edits.len(), 2);
    assert_eq!(owner_edits[0]["newText"], "twice as compute");
    let consumer = file_uri(&consumer.canonicalize().unwrap()).unwrap();
    let consumer_edits = changes[&consumer].as_array().unwrap();
    assert_eq!(
        consumer_edits
            .iter()
            .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 2, 4],
    );
    assert!(consumer_edits
        .iter()
        .all(|edit| edit["newText"] == "compute"));
}

#[test]
fn public_argument_label_rename_edits_call_sites_in_other_sources() {
    use super::super::{
        project::{file_uri, ProjectContext},
        rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;
    use std::fs;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("reml.toml"), "[build]\nentry = 'src/main.reml'\n").unwrap();
    let owner = root.join("src/owner.reml");
    let consumer = root.join("src/main.reml");
    fs::write(
        &owner,
        concat!(
            "module Workspace.Owner\n",
            "pub fn convert(amount value: int) -> int = value\n",
            "pub trait Adjust { fn adjust(self, by delta: int, extra: int = delta) -> int }\n",
            "impl Adjust for int { fn adjust(self, step: int, extra: int) -> int = self + step + extra }\n",
        ),
    )
    .unwrap();
    let call =
        "fn main() -> int = produce(amount: 21) + Other.convert(amount: 21) + local(amount: 0)";
    let source = format!(
        "module Workspace.Main\nuse package.Workspace.Owner.{{convert as produce, Adjust}}\nuse package.Workspace.Owner as Other\nfn local(amount input: int) -> int = input\n{call}\nfn adjusted(value: int) -> int = value.adjust(by: 10)\n"
    );
    fs::write(&consumer, &source).unwrap();
    let uri = file_uri(&consumer).unwrap();
    let root_uri = file_uri(root).unwrap();
    let project = ProjectContext::initialize(Some(&json!({ "rootUri": root_uri })), &[]).unwrap();
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": source }
        }))
        .unwrap(),
    );
    for (name, replacement, reference_count) in [("amount", "input", 2), ("by", "increment", 1)] {
        let (line, character) = source
            .lines()
            .enumerate()
            .filter(|(index, _)| *index >= 4)
            .find_map(|(line, text)| text.find(&format!("{name}:")).map(|column| (line, column)))
            .unwrap();
        let result = build_rename_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "newName": replacement,
            })),
            &documents,
            &project,
        )
        .result
        .unwrap();
        let changes = result["changes"]
            .as_object()
            .unwrap_or_else(|| panic!("{name} の改名結果: {result:?}"));
        assert_eq!(changes.len(), 2);
        assert_eq!(
            changes[&file_uri(&owner.canonicalize().unwrap()).unwrap()]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(changes[&uri].as_array().unwrap().len(), reference_count);
    }
}

#[test]
fn public_type_rename_preserves_aliases_and_updates_closed_consumers() {
    use super::super::{
        project::{file_uri, ProjectContext},
        rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;
    use std::fs;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("reml.toml"), "[build]\nentry = 'src/main.reml'\n").unwrap();
    let owner = root.join("src/model.reml");
    let facade = root.join("src/facade.reml");
    let consumer = root.join("src/main.reml");
    let direct = root.join("src/direct.reml");
    let model = concat!(
        "module model\n",
        "pub enum Ticket = Issued(i64) | Empty\n",
        "pub type Existing = i64\n",
        "pub fn read(value: Ticket) -> i64 {\n",
        "  match value with | Ticket.Issued(number) -> number | Ticket.Empty -> 0\n",
        "}\n",
        "impl Ticket { fn amount(value: i64) -> i64 = value }\n",
        "pub fn count(value: i64) -> i64 = type(Ticket).amount(value)\n",
    );
    fs::write(&owner, model).unwrap();
    fs::write(&facade, "module facade\npub use package.model.Ticket\n").unwrap();
    fs::write(
        &direct,
        "module direct\nuse package.facade.Ticket\nfn keep(value: Ticket) -> Ticket = value\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        concat!(
            "module app\n",
            "use package.model as Model\n",
            "use package.facade as Facade\n",
            "use package.facade.{Ticket as Retained}\n",
            "fn generic<Ticket>(value: Ticket) -> Ticket = value\n",
            "fn echo(_ as Ticket: i64) -> i64 = Ticket\n",
            "fn main() -> i64 {\n",
            "  let item: Facade.Ticket = Model.Ticket.Issued(40)\n",
            "  let retained: Retained = item\n",
            "  let direct: package.model.Ticket = retained\n",
            "  let counted = match direct with | Model.Ticket.Issued(value) -> value | Model.Ticket.Empty -> 0\n",
            "  counted + Model.count(2)\n",
            "}\n",
        ),
    )
    .unwrap();

    let uri = file_uri(&owner.canonicalize().unwrap()).unwrap();
    let project = ProjectContext::initialize(
        Some(&json!({"rootUri": file_uri(&root.canonicalize().unwrap()).unwrap()})),
        &[],
    )
    .unwrap();
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {"uri": uri, "languageId": "reml", "version": 1, "text": model}
        }))
        .unwrap(),
    );
    let rename = |line, new_name| {
        let character = model.lines().nth(line).unwrap().find("Ticket").unwrap();
        build_rename_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "newName": new_name,
            })),
            &documents,
            &project,
        )
        .result
        .unwrap()
    };
    let result = rename(1, "Receipt");
    assert_eq!(result, rename(7, "Receipt"));
    assert!(rename(1, "Existing").is_null());
    let changes = result["changes"].as_object().expect("公開型の変更");
    let lines = |file: &std::path::Path| {
        let uri = file_uri(&file.canonicalize().unwrap()).unwrap();
        changes[&uri]
            .as_array()
            .unwrap()
            .iter()
            .map(|edit| {
                assert_eq!(edit["newText"], "Receipt");
                edit["range"]["start"]["line"].as_u64().unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(changes.len(), 4);
    assert_eq!(lines(&owner), [1, 3, 4, 4, 6, 7]);
    assert_eq!(lines(&facade), [1]);
    assert_eq!(lines(&consumer), [3, 7, 7, 9, 10, 10]);
    assert_eq!(lines(&direct), [1, 2, 2]);
}

/// 標準の `base.intrinsics.Held<T>` と同じ全パスの型だけを変え、標準の型は変えない。
#[test]
fn type_rename_keeps_the_standard_type_with_the_same_path() {
    use super::super::{
        hover::build_hover_response,
        project::{file_uri, ProjectContext},
        rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;
    use std::fs;

    for layer in ["base", "layer"] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("reml.toml"), "[build]\nentry = 'src/main.reml'\n").unwrap();
        let owner = root.join("src/own.reml");
        let consumer = root.join("src/main.reml");
        let own = format!(
            "module {layer}.intrinsics\npub struct Held {{ item: int }}\npub fn read(held: Held) -> int = held.item\n"
        );
        let main = format!(
            concat!(
                "module app\n",
                "use package.{0}.intrinsics as Mine\n",
                "use package.{0}.intrinsics.{{Held as Kept}}\n",
                "use base.intrinsics as C\n",
                "fn standard(value: Option<CPtr<C.Held<int>>>) -> bool = value == None\n",
                "fn full(value: Mine.Held) -> int = Mine.read(value)\n",
                "fn main() -> int = full(Kept {{ item: 1 }})\n",
            ),
            layer
        );
        fs::write(&owner, &own).unwrap();
        fs::write(&consumer, &main).unwrap();
        let project =
            ProjectContext::initialize(Some(&json!({"rootUri": file_uri(&root).unwrap()})), &[])
                .unwrap();
        let mut documents = DocumentStore::new();
        for (file, text) in [(&owner, &own), (&consumer, &main)] {
            documents.apply_did_open(
                serde_json::from_value(json!({
                    "textDocument": {"uri": file_uri(file).unwrap(), "languageId": "reml", "version": 1, "text": text}
                }))
                .unwrap(),
            );
        }
        let at = |file: &std::path::Path, text: &str, line: usize, spelling: &str| {
            json!({
                "textDocument": {"uri": file_uri(file).unwrap()},
                "position": {"line": line, "character": text.lines().nth(line).unwrap().find(spelling).unwrap()},
                "newName": "Owned",
            })
        };
        let edit = build_rename_response(
            JsonRpcId::Number(1),
            Some(at(&owner, &own, 1, "Held")),
            &documents,
            &project,
        )
        .result
        .unwrap();
        let lines = |file: &std::path::Path| {
            edit["changes"][file_uri(file).unwrap()]
                .as_array()
                .unwrap_or_else(|| panic!("{layer}: {edit}"))
                .iter()
                .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&owner), [1, 2], "{layer}");
        assert_eq!(lines(&consumer), [2, 5], "{layer}");

        let hover = build_hover_response(
            JsonRpcId::Number(2),
            Some(at(&consumer, &main, 6, "Kept")),
            &documents,
            &project,
        )
        .result
        .unwrap();
        assert!(
            hover["contents"]["value"]
                .as_str()
                .is_some_and(|text| text.contains(&format!("{layer}.intrinsics.Held"))),
            "{layer}: {hover}"
        );
    }
}

#[test]
fn imported_type_rename_includes_constructors_and_preserves_local_bindings() {
    use super::super::{
        hover::build_hover_response, project::ProjectContext, rename::build_rename_response,
    };
    use crate::lsp::session::DocumentStore;

    let project = ProjectContext::default();
    let uri = "file:///workspace/main.reml";
    let source = concat!(
        "module Workspace.Main\n",
        "use package.Workspace.Tools.{Token as Ticket, Signal as Choice}\n",
        "fn ticket(value: Ticket) -> Ticket = value\n",
        "fn collection(items: List<Ticket>) = items\n",
        "type alias Card = Ticket\n",
        "fn generic<Ticket>(value: Ticket) -> Ticket = value\n",
        "fn shadow(_ as Ticket: int) = Ticket\n",
        "fn make() -> Ticket = Ticket(21)\n",
        "fn pack(value: int) -> Choice = Choice.Ready(value)\n",
        "fn unpack(value: Choice) -> int = match value with | Choice.Ready(n) -> n | Choice.Empty -> 0\n",
        "fn empty() -> Choice = Choice.Empty\n",
    );
    let mut documents = DocumentStore::new();
    for (uri, text) in [
        (uri, source),
        (
            "file:///workspace/tools.reml",
            "module Workspace.Tools\npub type Token = new int\npub enum Signal = Ready(int) | Empty\n",
        ),
    ] {
        documents.apply_did_open(
            serde_json::from_value(json!({
                "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": text }
            }))
            .unwrap(),
        );
    }
    let at = |line: usize, spelling: &str, replacement: &str| {
        let character = source.lines().nth(line).unwrap().rfind(spelling).unwrap();
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character },
            "newName": replacement
        })
    };
    let hover = build_hover_response(
        JsonRpcId::Number(1),
        Some(at(7, "Ticket", "Voucher")),
        &documents,
        &project,
    )
    .result
    .unwrap();
    assert!(
        hover["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("Workspace.Tools.Token"),
        "{hover:?}",
    );
    let rename = |line, spelling, replacement| {
        build_rename_response(
            JsonRpcId::Number(2),
            Some(at(line, spelling, replacement)),
            &documents,
            &project,
        )
        .result
        .unwrap()
    };
    let edit = rename(7, "Ticket", "Voucher");
    let parsed = crate::parser::ParserDriver::parse(source);
    let checked = project
        .inspect_import(&documents, uri, &parsed, "Ticket")
        .unwrap();
    assert!(checked.can_rename);
    let mut annotated: Vec<_> = checked
        .referenced_types
        .iter()
        .map(|span| source[..span.start as usize].lines().count() - 1)
        .collect();
    annotated.sort_unstable();
    assert_eq!(annotated, [2, 2, 3, 4, 7, 7]);
    let edits = edit["changes"][uri]
        .as_array()
        .expect("型の導入名を変更する編集");
    let lines: Vec<_> = edits
        .iter()
        .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [1, 2, 2, 3, 4, 7, 7], "{edits:?}");
    assert!(edits.iter().all(|edit| edit["newText"] == "Voucher"));
    assert!(rename(5, "Ticket", "Voucher").is_null());
    assert!(rename(6, "Ticket", "Voucher").is_null());

    let hover = build_hover_response(
        JsonRpcId::Number(3),
        Some(at(9, "Ready", "Unused")),
        &documents,
        &project,
    )
    .result
    .unwrap();
    assert!(
        hover["contents"]["value"]
            .as_str()
            .is_some_and(|value| { value.contains("Workspace.Tools.Signal.Ready") }),
        "{hover:?}",
    );
    let edit = rename(9, "Choice", "Selection");
    let edits = edit["changes"][uri]
        .as_array()
        .expect("構築子を含む名前変更");
    let lines: Vec<_> = edits
        .iter()
        .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [1, 8, 8, 9, 9, 9, 10, 10], "{edits:?}");
    assert!(edits.iter().all(|edit| edit["newText"] == "Selection"));
    assert!(rename(9, "Ready", "Unused").is_null());
}

#[test]
fn duplicate_static_import_quick_fix_adds_identity_preserving_alias() {
    let text = "use builtin.std.collections.list::{push_back, push_back}\nfn main() = 0\n";
    let document = OpenDocument {
        uri: "file:///workspace/main.reml".into(),
        language_id: Some("reml".into()),
        version: 7,
        text: text.into(),
        last_saved_version: None,
        syntax_limits: Default::default(),
    };
    let diagnostic = collect_parser_diagnostics_json(&document)
        .into_iter()
        .find(|diagnostic| diagnostic.get("code") == Some(&json!("language.use.name_conflict")))
        .expect("duplicate import diagnostic");
    let actions = build_use_conflict_alias_code_actions(&document, &diagnostic);
    assert_eq!(actions.len(), 1);
    let action = &actions[0];
    assert_eq!(
        action.get("kind"),
        Some(&json!("quickfix.reml.staticImportAlias"))
    );
    assert_eq!(action.pointer("/data/documentVersion"), Some(&json!(7)));
    assert_eq!(
        action.pointer("/data/profileVersion"),
        Some(&json!(crate::lsp::canonical_profile().profile().version))
    );
    assert_eq!(
        action.pointer("/data/definitionPath"),
        Some(&json!("std.collections.list.push_back"))
    );
    let encoded = serde_json::to_string(action).unwrap();
    assert!(encoded.contains("push_back as push_back_item"));
    assert!(action.pointer("/data/stdApiId").is_some());
}

#[test]
fn rename_keeps_static_and_value_member_namespaces_separate() {
    let source = concat!(
        "module workspace.rename_namespace\n",
        "fn use_both(value: Owner) = { type(Owner).same(value); value.same() }\n",
    );
    let static_offset = source.find(").same").expect("type selection") + 2;
    let value_offset = source.rfind(".same").expect("value member") + 1;

    assert_eq!(
        rename_namespace_at_offset(source, static_offset),
        RenameNamespace::Static
    );
    assert_eq!(
        rename_namespace_at_offset(source, value_offset),
        RenameNamespace::Value
    );
}

#[test]
fn rename_explicit_type_owner_separates_same_named_lexical_bindings() {
    use super::super::{project::ProjectContext, rename::build_rename_response};
    use crate::lsp::{protocol::JsonRpcId, session::DocumentStore};

    let uri = "file:///workspace/private_type.reml";
    let source = concat!(
        "type lower = new i64\n",
        "type alias Alias = lower\n",
        "impl lower { fn make(amount: i64) -> i64 = amount }\n",
        "fn other(input: lower) -> i64 { lower.make(0) }\n",
        "fn main() -> i64 {\n",
        "  let original = lower(0)\n",
        "  let { lower } = { lower: 40 }\n",
        "  let nested = { let lower = 2; lower }\n",
        "  type ( lower ).make(lower + nested)\n",
        "}\n",
    );
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {"uri": uri, "languageId": "reml", "version": 1, "text": source}
        }))
        .unwrap(),
    );
    let project = ProjectContext::default();
    let rename =
        |line, character, name| {
            build_rename_response(
            JsonRpcId::Number(1), Some(json!({
                "textDocument": {"uri": uri}, "position": {"line": line, "character": character},
                "newName": name,
            })), &documents, &project,
        ).result.expect("名前変更の応答")
        };
    let edits = |result: &Value| {
        result["changes"][uri]
            .as_array()
            .expect("名前変更の編集を返す")
            .iter()
            .map(|edit| {
                (
                    edit["range"]["start"]["line"].as_u64().unwrap(),
                    edit["newText"].as_str().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        edits(&rename(8, 10, "renamed")),
        [0, 1, 2, 3, 3, 5, 8].map(|line| (line, "renamed".to_owned()))
    );
    assert_eq!(
        edits(&rename(6, 9, "renamed")),
        [(6, "lower: renamed".to_owned()), (8, "renamed".to_owned())]
    );
    assert_eq!(
        edits(&rename(7, 22, "renamed")),
        [(7, "renamed".to_owned()), (7, "renamed".to_owned())]
    );
    assert!(rename(6, 9, "nested").is_null());
}

#[test]
fn stdio_server_returns_references_from_open_documents() {
    let first_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/alpha.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.alpha\n\nfn foo() = 1\nfn bar() = foo()\n"
                }
            }
        }"#;
    let second_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/beta.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.beta\n\nfn baz() = foo()\n"
                }
            }
        }"#;
    let references = br#"{
            "jsonrpc":"2.0",
            "id":19,
            "method":"textDocument/references",
            "params":{
                "textDocument":{"uri":"file:///workspace/alpha.reml"},
                "position":{"line":3,"character":12},
                "context":{"includeDeclaration":true}
            }
        }"#;
    let references_without_declaration = br#"{
            "jsonrpc":"2.0",
            "id":20,
            "method":"textDocument/references",
            "params":{
                "textDocument":{"uri":"file:///workspace/alpha.reml"},
                "position":{"line":3,"character":12},
                "context":{"includeDeclaration":false}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, first_open).expect("first didOpen frame should be writable");
    write_lsp_frame(&mut input, second_open).expect("second didOpen frame should be writable");
    write_lsp_frame(&mut input, references).expect("references frame should be writable");
    write_lsp_frame(&mut input, references_without_declaration)
        .expect("references without declaration frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _first_publish = read_lsp_frame(&mut out_reader)
        .expect("first publishDiagnostics should be readable")
        .expect("first publishDiagnostics should exist");
    let _second_publish = read_lsp_frame(&mut out_reader)
        .expect("second publishDiagnostics should be readable")
        .expect("second publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("references response should be readable")
        .expect("references response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("references response must be json");
    assert_eq!(payload.get("id"), Some(&json!(19)));
    let locations = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("references result must be array");
    assert!(
        locations.len() >= 3,
        "references should include declaration and two call sites"
    );
    assert!(
        locations
            .iter()
            .any(|location| location.get("uri") == Some(&json!("file:///workspace/alpha.reml"))),
        "references should include locations from the request document"
    );
    assert!(
        locations
            .iter()
            .any(|location| location.get("uri") == Some(&json!("file:///workspace/beta.reml"))),
        "references should include locations from another open document"
    );

    let response = read_lsp_frame(&mut out_reader)
        .expect("references without declaration response should be readable")
        .expect("references without declaration response should exist");
    let payload: Value = serde_json::from_slice(&response)
        .expect("references without declaration response must be json");
    assert_eq!(payload.get("id"), Some(&json!(20)));
    let locations = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("references without declaration result must be array");
    assert!(
        locations.iter().all(|location| {
            location.get("uri") != Some(&json!("file:///workspace/alpha.reml"))
                || location
                    .get("range")
                    .and_then(|range| range.get("start"))
                    .and_then(|start| start.get("line"))
                    != Some(&json!(2))
        }),
        "references without declaration should exclude the local definition"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_rename_workspace_edit_from_open_documents() {
    let first_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/alpha.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.alpha\n\nfn foo() = 1\nfn bar() = foo()\n"
                }
            }
        }"#;
    let second_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/beta.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.beta\n\nfn baz() = foo()\n"
                }
            }
        }"#;
    let rename = br#"{
            "jsonrpc":"2.0",
            "id":21,
            "method":"textDocument/rename",
            "params":{
                "textDocument":{"uri":"file:///workspace/alpha.reml"},
                "position":{"line":3,"character":12},
                "newName":"renamedFoo"
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, first_open).expect("first didOpen frame should be writable");
    write_lsp_frame(&mut input, second_open).expect("second didOpen frame should be writable");
    write_lsp_frame(&mut input, rename).expect("rename frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _first_publish = read_lsp_frame(&mut out_reader)
        .expect("first publishDiagnostics should be readable")
        .expect("first publishDiagnostics should exist");
    let _second_publish = read_lsp_frame(&mut out_reader)
        .expect("second publishDiagnostics should be readable")
        .expect("second publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("rename response should be readable")
        .expect("rename response should exist");
    let payload: Value = serde_json::from_slice(&response).expect("rename response must be json");
    assert_eq!(payload.get("id"), Some(&json!(21)));
    let changes = payload
        .get("result")
        .and_then(|result| result.get("changes"))
        .and_then(Value::as_object)
        .expect("rename result must include WorkspaceEdit changes");
    let alpha_edits = changes
        .get("file:///workspace/alpha.reml")
        .and_then(Value::as_array)
        .expect("rename must edit request document");
    let beta_edits = changes
        .get("file:///workspace/beta.reml")
        .and_then(Value::as_array)
        .expect("rename must edit another open document");
    assert_eq!(alpha_edits.len(), 2);
    assert_eq!(beta_edits.len(), 1);
    assert!(alpha_edits
        .iter()
        .chain(beta_edits.iter())
        .all(|edit| edit.get("newText") == Some(&json!("renamedFoo"))));
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_code_actions() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/actions.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.actions   \n\nfn foo() = 1\t"
                }
            }
        }"#;
    let code_action = br#"{
            "jsonrpc":"2.0",
            "id":23,
            "method":"textDocument/codeAction",
            "params":{
                "textDocument":{"uri":"file:///workspace/actions.reml"},
                "range":{
                    "start":{"line":0,"character":0},
                    "end":{"line":0,"character":0}
                },
                "context":{"diagnostics":[]}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, code_action).expect("codeAction frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("codeAction response should be readable")
        .expect("codeAction response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("codeAction response must be json");
    assert_eq!(payload.get("id"), Some(&json!(23)));
    let actions = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("codeAction result must be array");
    let format_action = actions
        .iter()
        .find(|action| action.get("title") == Some(&json!("Format document")))
        .expect("format document action should exist");
    let edits = format_action
        .get("edit")
        .and_then(|edit| edit.get("changes"))
        .and_then(|changes| changes.get("file:///workspace/actions.reml"))
        .and_then(Value::as_array)
        .expect("codeAction edit must include text edits");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].get("newText"),
        Some(&json!("module workspace.actions\n\nfn foo() = 1\n"))
    );
    let command_action = actions
        .iter()
        .find(|action| action.get("title") == Some(&json!("Format document via command")))
        .expect("format document command action should exist");
    assert_eq!(
        command_action
            .get("command")
            .and_then(|command| command.get("command")),
        Some(&json!(COMMAND_FORMAT_DOCUMENT))
    );
    assert_eq!(
        command_action
            .get("command")
            .and_then(|command| command.get("arguments"))
            .and_then(Value::as_array)
            .and_then(|arguments| arguments.first())
            .and_then(|argument| argument.get("textDocument"))
            .and_then(|text_document| text_document.get("uri")),
        Some(&json!("file:///workspace/actions.reml"))
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn validated_fixit_workspace_edit_is_versioned_and_rejects_stale_input() {
    let document = OpenDocument {
        uri: "file:///workspace/fixit.reml".to_string(),
        language_id: Some("reml".to_string()),
        version: 8,
        text: "éx".to_string(),
        last_saved_version: None,
        syntax_limits: Default::default(),
    };
    let fixit = DiagnosticFixIt::replace(Span::new(2, 3), "y");
    let edit = validated_fixit_workspace_edit(&document, &document.uri, 8, &fixit)
        .expect("current fix-it should produce an edit");
    assert_eq!(
        edit.pointer("/documentChanges/0/textDocument/version"),
        Some(&json!(8))
    );
    assert_eq!(
        edit.pointer("/documentChanges/0/edits/0/newText"),
        Some(&json!("y"))
    );
    assert!(validated_fixit_workspace_edit(&document, &document.uri, 7, &fixit).is_none());
}
