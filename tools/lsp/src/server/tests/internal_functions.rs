//! Tests positions, name conflicts, and hover through the server's internal functions.

use super::super::{hover, positions, project};
use super::*;
use crate::lsp::session::{DidOpenTextDocumentParams, DocumentStore, TextDocumentItem};

const URI: &str = "file:///workspace/hover.reml";

fn documents(source: &str) -> DocumentStore {
    let mut documents = DocumentStore::new();
    documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: URI.into(),
            language_id: "reml".into(),
            version: 7,
            text: source.into(),
        },
    });
    documents
}

#[test]
fn mixed_newlines_round_trip_at_utf16_boundaries() {
    let source = "a\r\nb\rc\n😀";
    for (offset, line, column) in [
        (0, 0, 0),
        (1, 0, 1),
        (3, 1, 0),
        (4, 1, 1),
        (5, 2, 0),
        (6, 2, 1),
        (7, 3, 0),
        (11, 3, 2),
    ] {
        assert_eq!(
            positions::byte_offset_to_lsp_position(source, offset),
            Some((line, column))
        );
        assert_eq!(
            positions::lsp_position_to_byte_offset(source, line, column),
            Some(offset)
        );
        assert_eq!(
            positions::byte_offset_to_lsp_character(source, line, offset),
            Some(column)
        );
    }
    for offset in [2, 8, 9, 10] {
        assert_eq!(positions::byte_offset_to_lsp_position(source, offset), None);
    }
    assert_eq!(positions::lsp_position_to_byte_offset(source, 0, 2), None);
    assert_eq!(positions::lsp_position_to_byte_offset(source, 3, 1), None);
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
        let documents = documents(source);
        let document = documents.get(URI).unwrap();
        let diagnostic = collect_parser_diagnostics_json(document)
            .into_iter()
            .find(|diagnostic| diagnostic["code"] == "language.use.name_conflict")
            .unwrap_or_else(|| panic!("no name conflict: {source}"));
        let actions = build_use_conflict_alias_code_actions(document, &diagnostic);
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
fn primitive_hover_requires_a_resolved_builtin_type_reference() {
    for (source, spelling, expected) in [
        (
            "fn f(x: string) = x\n",
            "string",
            Some("Canonical `string`"),
        ),
        (
            "type alias string = u8\nfn f(x: string) = x\n",
            "string",
            None,
        ),
        ("fn f(string: u8) = string\n", "string", None),
        ("fn f<i32>(x: i32) = x\n", "i32", None),
    ] {
        let (line, row) = source.lines().enumerate().last().unwrap();
        let character = row[..row.rfind(spelling).unwrap()].encode_utf16().count() as u32;
        let documents = documents(source);
        let params =
            json!({"textDocument":{"uri":URI},"position":{"line":line,"character":character}});
        let response = serde_json::to_value(hover::build_hover_response(
            JsonRpcId::Number(17),
            Some(params),
            &documents,
            &project::ProjectContext::default(),
        ))
        .unwrap();
        let actual = response["result"]["contents"]["value"].as_str();
        match expected {
            Some(message) => assert!(
                actual.is_some_and(|text| text.contains(message)),
                "{response}"
            ),
            None => assert!(
                !actual.is_some_and(|text| text.contains("BuiltinTypeName")),
                "{response}"
            ),
        }
    }
}
