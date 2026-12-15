//! Compares FixIt validation for URI, version, and UTF-8 boundaries and the resulting LSP edits.
use super::*;
use reml_lsp::session::{Position, Range};
use reml_syntax::diagnostic::DiagnosticFixIt;
#[path = "original.rs"]
mod original;
fn compare<T: serde::Serialize + std::fmt::Debug + PartialEq>(
    old: impl Fn() -> T,
    new: impl Fn() -> T,
) {
    for _ in 0..5 {
        let (a, x) = measured(&old);
        let (b, y) = measured(&new);
        assert_eq!(b, a);
        assert!(
            y.0 <= x.0 && y.1 <= x.1,
            "現行の実装が元の実装より多く割り当てました"
        );
        assert_eq!(
            serde_json::to_vec(&b).unwrap(),
            serde_json::to_vec(&a).unwrap()
        );
    }
}
/// 旧実装のUTF-8バイト列を、サーバーが宣言するUTF-16の列に換算する。
/// 文字やCRLFの途中を指す編集は除く。
fn original_edit_in_utf16(source: &str, edit: Option<Value>) -> Option<Value> {
    let mut edit = edit?;
    let range = edit.pointer_mut("/documentChanges/0/edits/0/range")?;
    for side in ["start", "end"] {
        let line = range[side]["line"].as_u64()? as usize;
        let column = range[side]["character"].as_u64()? as usize;
        let text = &source[reml_text_core::line_content_ranges(source).nth(line)?];
        if column > text.len() || !text.is_char_boundary(column) {
            return None;
        }
        range[side]["character"] = json!(text[..column].encode_utf16().count());
    }
    Some(edit)
}

#[test]
fn original_byte_columns_are_converted_once() {
    let source = "日本😀\r\nxyz";
    let state = state(source);
    let doc = state.documents.get("file:///workspace/hover.reml").unwrap();
    let fixit = DiagnosticFixIt::replace(Span::new(3, 10), "new");
    let original = original::validated_fixit_workspace_edit(doc, &doc.uri, doc.version, &fixit);
    let range = "/documentChanges/0/edits/0/range";
    assert_eq!(
        original.as_ref().unwrap().pointer(range),
        Some(&json!({"start":{"line":0,"character":3},"end":{"line":0,"character":10}}))
    );
    let converted = original_edit_in_utf16(source, original);
    assert_eq!(
        converted.as_ref().unwrap().pointer(range),
        Some(&json!({"start":{"line":0,"character":1},"end":{"line":0,"character":4}}))
    );
    assert_eq!(
        code_action_edits::validated_fixit_workspace_edit(doc, &doc.uri, doc.version, &fixit),
        converted
    );
    for offset in [1, 7, 11] {
        let invalid = DiagnosticFixIt::insert(Span::new(offset, offset), "x");
        assert!(code_action_edits::validated_fixit_workspace_edit(
            doc,
            &doc.uri,
            doc.version,
            &invalid
        )
        .is_none());
    }
}

#[test]
fn validated_edits_uri_versions_unicode_and_rejections_match_original() {
    let mut cases = 0;
    for source in ["", "abc\n", "日本😀\r\nxyz", "a\rb\n", "line\nlast"] {
        let mut state = state(source);
        let uri = "file:///workspace/hover.reml";
        state.documents.apply_did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.into(),
                language_id: "reml".into(),
                version: -10,
                text: source.into(),
            },
        });
        let doc = state.documents.get(uri).unwrap();
        for start in 0..=source.len() + 1 {
            for end in [0, start, source.len(), source.len() + 1] {
                for fixit in [
                    DiagnosticFixIt::insert(Span::new(start as u32, end as u32), "日本😀"),
                    DiagnosticFixIt::replace(Span::new(start as u32, end as u32), "new"),
                    DiagnosticFixIt::delete(Span::new(start as u32, end as u32)),
                ] {
                    for (producer, version) in [(uri, -10), (uri, 0), ("other", -10)] {
                        if !source.is_ascii() {
                            // Values only: the column conversion changes the allocations.
                            let original = original_edit_in_utf16(
                                source,
                                original::validated_fixit_workspace_edit(
                                    doc, producer, version, &fixit,
                                ),
                            );
                            let current = code_action_edits::validated_fixit_workspace_edit(
                                doc, producer, version, &fixit,
                            );
                            assert_eq!(current, original);
                            cases += 1;
                            continue;
                        }
                        compare(
                            || {
                                original::validated_fixit_workspace_edit(
                                    doc, producer, version, &fixit,
                                )
                            },
                            || {
                                code_action_edits::validated_fixit_workspace_edit(
                                    doc, producer, version, &fixit,
                                )
                            },
                        );
                        cases += 1;
                    }
                }
            }
        }
    }
    println!("FixIt URI/版/byte/Unicode/逆向き/範囲外 {cases}構成、値bytesalloc各5回同一");
}
#[test]
fn diagnostic_ranges_intersections_and_display_defaults_match_original() {
    let values = [
        Value::Null,
        json!(false),
        json!({}),
        json!({"primary":{}}),
        json!({"primary":false}),
        json!({"primary":{"start_line":0,"start_col":0,"end_line":0,"end_col":0}}),
        json!({"primary":{"start_line":u64::MAX,"start_col":u64::MAX,"end_line":u64::MAX,"end_col":u64::MAX}}),
        json!({"primary":{"start_line":-1,"start_col":"x","end_line":null,"end_col":false}}),
        json!({"primary":{"start_line":2,"start_col":3,"end_line":1,"end_col":2},"code":"code","message":"message"}),
    ];
    let mut cases = 0;
    for d in values {
        compare(
            || original::diagnostic_lsp_range(&d),
            || code_action_edits::diagnostic_lsp_range(&d),
        );
        compare(
            || original::convert_to_lsp_diagnostic_for_action(&d),
            || code_action_edits::convert_to_lsp_diagnostic_for_action(&d),
        );
        for endpoint in ["start", "end", "missing"] {
            compare(
                || original::lsp_range_position_tuple(&d, endpoint),
                || code_action_edits::lsp_range_position_tuple(&d, endpoint),
            );
        }
        for start in [(0, 0), (1, 2), (u32::MAX, u32::MAX)] {
            for end in [start, (0, 0), (u32::MAX, u32::MAX)] {
                let range = Range {
                    start: Position {
                        line: start.0,
                        character: start.1,
                    },
                    end: Position {
                        line: end.0,
                        character: end.1,
                    },
                };
                compare(
                    || original::diagnostic_intersects_lsp_range(&d, range),
                    || code_action_edits::diagnostic_intersects_lsp_range(&d, range),
                );
                cases += 1;
            }
        }
    }
    println!("診断範囲/不正値/default/点と範囲 {cases}構成、値bytesalloc各5回同一");
}
#[test]
fn single_document_workspace_edit_shape_and_strings_match_original() {
    for uri in ["", "file:///a", "日本😀"] {
        for text in ["", "new", "日本😀\n"] {
            for range in [
                Value::Null,
                json!({}),
                json!({"start":{"line":0,"character":1},"end":{"line":2,"character":3}}),
            ] {
                compare(
                    || original::build_single_text_workspace_edit(uri, range.clone(), text),
                    || {
                        code_action_edits::build_single_text_workspace_edit(
                            uri,
                            range.clone(),
                            text,
                        )
                    },
                );
            }
        }
    }
}
