//! Compares canonical spelling safety checks, ranges, metadata, and public code action responses.
use super::positions::lsp_position_to_byte_offset;
use super::*;
use reml_syntax::diagnostic::DiagnosticFixIt;
#[path = "leaves.rs"]
mod leaves;
#[path = "original.rs"]
mod original;
fn fixit_reference(
    document: &OpenDocument,
    range: &Value,
    replacement: &str,
) -> Option<DiagnosticFixIt> {
    let position = |endpoint: &str| {
        let position = range.get(endpoint)?;
        let line = u32::try_from(position.get("line")?.as_u64()?).ok()?;
        let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
        lsp_position_to_byte_offset(&document.text, line, character)
    };
    let (start, end) = position("start").zip(position("end"))?;
    let start = u32::try_from(start).ok()?;
    let end = u32::try_from(end).ok()?;
    Some(DiagnosticFixIt::replace(Span::new(start, end), replacement))
}
fn shape(f: Option<&DiagnosticFixIt>) -> Option<(&str, Span, Option<&str>)> {
    f.map(|f| (f.kind(), f.span(), f.text()))
}
#[test]
fn canonical_rejections_metadata_bytes_allocations_and_document_version_match_original() {
    let mut cases = 0;
    for source in [
        "fn main(x: String) = x\n",
        "fn main()=1\n",
        "// 日本😀\r\nfn main(x: String) = x\r\n",
        "",
    ] {
        let state = state(source);
        let doc = state.documents.get("file:///workspace/hover.reml").unwrap();
        let mut inputs = diagnostics::collect_parser_diagnostics_json(doc);
        for safe in [json!(true), json!(false), Value::Null, json!("true")] {
            for replacement in [
                json!("Text"),
                json!(""),
                json!("日本😀"),
                Value::Null,
                json!(12),
            ] {
                for primary in [
                    json!({}),
                    json!({"start_line":1,"start_col":1,"end_line":1,"end_col":1}),
                    json!({"start_line":2,"start_col":1,"end_line":1,"end_col":1}),
                    json!({"start_line":u64::MAX,"start_col":u64::MAX,"end_line":0,"end_col":0}),
                ] {
                    inputs.push(json!({"code":"language.canonical.compatibility_spelling","primary":primary,"extensions":{"canonicalSyntax":{"fixitSafe":safe,"canonicalReplacement":replacement,"spelling":"String","compatibilityEntryId":"old","canonicalEntryId":"new"}}}));
                }
            }
        }
        inputs.extend([Value::Null,json!({}),json!({"code":"other"}),json!({"code":"language.canonical.compatibility_spelling","extensions":{"canonicalSyntax":false}})]);
        for d in inputs {
            let deletion =
                d.pointer("/extensions/canonicalSyntax/canonicalReplacement") == Some(&json!(""));
            let update_deletion_title = |actions: &mut [Value]| {
                if deletion {
                    for action in actions {
                        let spelling = d
                            .pointer("/extensions/canonicalSyntax/spelling")
                            .and_then(Value::as_str)
                            .unwrap_or("compatibility spelling");
                        action["title"] = json!(format!("`{spelling}` を削除"));
                    }
                }
            };
            for _ in 0..2 {
                let mut expected = original::build_canonical_compatibility_code_actions(doc, &d);
                update_deletion_title(&mut expected);
                assert_eq!(
                    expected,
                    code_actions::build_canonical_compatibility_code_actions(doc, &d)
                );
            }
            for _ in 0..5 {
                let (mut a, x) =
                    measured(|| original::build_canonical_compatibility_code_actions(doc, &d));
                let (b, y) =
                    measured(|| code_actions::build_canonical_compatibility_code_actions(doc, &d));
                update_deletion_title(&mut a);
                assert_eq!(b, a);
                if deletion {
                    assert!(y.0 <= x.0 && y.1 <= x.1, "削除候補の割当が増えました");
                } else {
                    assert!(
                        y.0 <= x.0 && y.1 <= x.1,
                        "現行の実装が元の実装より多く割り当てました"
                    );
                }
                assert_eq!(
                    serde_json::to_vec(&b).unwrap(),
                    serde_json::to_vec(&a).unwrap()
                );
            }
            cases += 1;
        }
    }
    println!("canonical安全判定/拒否/metadata/版/Valuebytesalloc {cases}構成・各5回一致");
}
#[test]
fn canonical_fixit_range_and_json_leaves_match_original() {
    let state = state("日本😀\r\nabc\n");
    let doc = state.documents.get("file:///workspace/hover.reml").unwrap();
    let mut positions = vec![
        Value::Null,
        json!({}),
        json!({"line":u64::MAX,"character":0}),
        json!({"line":-1,"character":0}),
    ];
    for line in 0..=3 {
        for character in 0..=8 {
            positions.push(json!({"line":line,"character":character}));
        }
    }
    let mut cases = 0;
    for start in &positions {
        for end in &positions {
            let range = json!({"start":start,"end":end});
            for replacement in ["", "x", "日本😀"] {
                let (a, x) = measured(|| fixit_reference(doc, &range, replacement));
                let (b, y) =
                    measured(|| leaves::compatibility_fixit_from_range(doc, &range, replacement));
                assert_eq!(shape(b.as_ref()), shape(a.as_ref()));
                assert_eq!(x, y);
                cases += 1;
            }
        }
    }
    let profile = crate::lsp::canonical_profile().profile();
    for d in [
        Value::Null,
        json!({}),
        json!({"message":"message","code":"code"}),
    ] {
        for canonical in [
            Value::Null,
            json!({}),
            json!({"compatibilityEntryId":null,"canonicalEntryId":false}),
        ] {
            for edit in [Value::Null, json!({}), json!({"changes":{"file:///a":[]}})] {
                let expected = json!({"title":"Replace `old` with canonical `new`","kind":"quickfix.reml.canonical","isPreferred":true,"diagnostics":[convert_to_lsp_diagnostic_for_action(&d)],"edit":edit,"data":{"profileId":profile.profile_id,"profileVersion":profile.version,"compatibilityEntryId":canonical.get("compatibilityEntryId"),"canonicalEntryId":canonical.get("canonicalEntryId"),"documentVersion":doc.version}});
                assert_eq!(
                    leaves::compatibility_action_value(
                        doc, &d, &canonical, "new", "old", profile, &edit
                    ),
                    expected
                );
            }
        }
    }
    println!("canonical範囲/UTF16/不正数値 {cases}構成・割当同値、JSON27構成");
}
