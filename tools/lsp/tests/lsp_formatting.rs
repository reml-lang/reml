//! Compares formatter behavior, cache state, and public standard I/O edits with the reference implementation.
#[path = "lsp_formatting/session_codec.rs"]
mod session_codec;
mod session {
    pub(crate) use super::session_codec::lsp_range_to_byte_range;
    pub use reml_lsp::session::*;
}
use reml_lsp::{
    frame::{read_lsp_frame, write_lsp_frame},
    protocol::{JsonRpcId, JsonRpcResponse},
    server::run_stdio_server,
    session::{
        DidChangeTextDocumentParams, DidOpenTextDocumentParams, DocumentStore, Position, Range,
        TextDocumentContentChangeEvent, TextDocumentItem, VersionedTextDocumentIdentifier,
    },
};
use reml_syntax::{analysis, Span};
use reml_fmt as source_format;
use serde_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    io::Cursor,
};
mod lsp {
    pub(crate) use crate::incremental_probe;
    pub(crate) use crate::session;
    pub use reml_lsp::protocol;
}
mod diagnostic {
    pub use reml_syntax::diagnostic::json;
}
#[path = "../src/incremental_probe.rs"]
mod incremental_probe;
use incremental_probe::IncrementalLspStore;
#[path = "../src/server/formatting.rs"]
mod current;
#[path = "lsp_formatting/original.rs"]
mod original;
#[path = "lsp_positions/boundaries.rs"]
mod position_boundaries;
#[path = "../src/server/positions.rs"]
mod positions;
struct LspServerState {
    documents: DocumentStore,
    incremental: IncrementalLspStore,
}

#[test]
fn braced_match_clears_lsp_diagnostics_after_closing_brace_and_formats_in_place() {
    let uri = "file:///workspace/braced-match.reml";
    let partial = "fn main()->int = match true{\n  // アーム\n  | true->42\n  | false->0\n";
    let complete = format!("{partial}}}\n");
    let messages = [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"reml","version":1,"text":partial}
        }}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":complete}]
        }}),
        json!({"jsonrpc":"2.0","id":22,"method":"textDocument/formatting","params":{
            "textDocument":{"uri":uri},"options":{"tabSize":2,"insertSpaces":true}
        }}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let mut input = Vec::new();
    for message in messages {
        frame(&mut input, message);
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut output = Cursor::new(output);
    let mut next = || -> Value {
        serde_json::from_slice(&read_lsp_frame(&mut output).unwrap().unwrap()).unwrap()
    };
    let open = next();
    let changed = next();
    for published in [&open, &changed] {
        assert_eq!(published["method"], "textDocument/publishDiagnostics");
        assert_eq!(published["params"]["uri"], uri);
    }
    assert!(open["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|diagnostic| diagnostic["code"] == "parser.syntax.expected_tokens"));
    assert_eq!(changed["params"]["diagnostics"], json!([]));
    let formatted = next();
    assert_eq!(formatted["id"], 22);
    let text = formatted["result"][0]["newText"].as_str().unwrap();
    let expected = source_format::format_document(&complete);
    assert!(expected.semantic_preserved);
    assert_eq!(text, expected.formatted);
    assert!(text.contains("match true {\n  // アーム\n  | true -> 42"));
    assert_eq!(source_format::format_document_text(text), text);
}

#[test]
fn recovered_delimiter_edit_uses_the_published_utf16_position() {
    let uri = "file:///workspace/incomplete.reml";
    let lines = ["fn draft() -> string = ((\"🙂\"", "fn after() -> int = 42"];
    let character = lines[0].encode_utf16().count();
    let messages = [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"reml","version":7,"text":lines.join("\n")}
        }}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{
            "textDocument":{"uri":uri},"range":{
                "start":{"line":0,"character":character},"end":{"line":0,"character":character}
            },"context":{"diagnostics":[]}
        }}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let mut input = Vec::new();
    for message in messages {
        frame(&mut input, message);
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut output = Cursor::new(output);
    let mut next = || -> Value {
        serde_json::from_slice(&read_lsp_frame(&mut output).unwrap().unwrap()).unwrap()
    };
    let published = next();
    let range = &published["params"]["diagnostics"][0]["range"];
    assert_eq!(
        published["params"]["diagnostics"].as_array().unwrap().len(),
        2
    );
    assert_eq!(published["params"]["diagnostics"][1]["range"], *range);
    assert_eq!(range["start"], json!({"line": 0, "character": character}));
    assert_eq!(range["end"], range["start"]);
    let actions = next();
    let fixes: Vec<_> = actions["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["kind"] == "quickfix")
        .collect();
    assert_eq!(fixes.len(), 1);
    assert_eq!(
        fixes[0]["edit"]["documentChanges"],
        json!([{
            "textDocument": {"uri":uri,"version":7},
            "edits": [{"range": range,"newText": "))"}],
        }])
    );
}

#[test]
fn syntax_limit_retains_quick_fix_and_applies_to_later_document_versions() {
    let uri = "file:///workspace/limited.reml";
    let lines = [
        "fn first() -> string = (\"🙂\"",
        "fn second() -> int = (2",
        "fn after() -> int = 42",
    ];
    let edited = format!("{})\n{}\n{}\n", lines[0], lines[1], lines[2]);
    let range = json!({"start":{"line":0,"character":0},"end":{"line":3,"character":0}});
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "capabilities":{},"initializationOptions":{"reml":{"syntaxLimits":{"maxRecoveries":1}}}
        }}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"reml","version":7,"text":lines.join("\n")}
        }}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{
            "textDocument":{"uri":uri},"range":range,"context":{"diagnostics":[]}
        }}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":uri,"version":8},"contentChanges":[{"text":edited}]
        }}),
        json!({"jsonrpc":"2.0","id":3,"method":"textDocument/documentSymbol","params":{
            "textDocument":{"uri":uri}
        }}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let mut input = Vec::new();
    for message in messages {
        frame(&mut input, message);
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut output = Cursor::new(output);
    let mut next = || -> Value {
        serde_json::from_slice(&read_lsp_frame(&mut output).unwrap().unwrap()).unwrap()
    };
    assert!(next()["error"].is_null());
    let published = next();
    let diagnostics = published["params"]["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[1]["code"], "parse.resource.recovery_limit");
    let actions = next();
    let fix = actions["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["kind"] == "quickfix")
        .unwrap();
    assert_eq!(
        fix["edit"]["documentChanges"],
        json!([{
            "textDocument":{"uri":uri,"version":7},
            "edits":[{"range":diagnostics[0]["range"],"newText":")"}],
        }])
    );
    let changed = next();
    let diagnostics = changed["params"]["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["range"]["start"]["line"], 1);
    let symbols = next();
    assert_eq!(symbols["result"][2]["name"], "after");
}

thread_local! { static ALLOCATIONS: Cell<Option<(usize, usize)>> = const { Cell::new(None) }; }
struct CountingAllocator;
fn count(size: usize) {
    let _ = ALLOCATIONS.try_with(|counts| {
        if let Some((calls, bytes)) = counts.get() {
            counts.set(Some((calls + 1, bytes + size)));
        }
    });
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc(layout);
        count(layout.size());
        result
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc_zeroed(layout);
        count(layout.size());
        result
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = System.realloc(ptr, layout, size);
        count(size);
        result
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn measured<T>(build: impl FnOnce() -> T) -> (T, (usize, usize)) {
    ALLOCATIONS.with(|counts| counts.set(Some((0, 0))));
    let value = build();
    let counts = ALLOCATIONS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

fn state(source: &str, enabled: bool) -> LspServerState {
    let uri = "file:///workspace/formatting.reml";
    let mut documents = DocumentStore::new();
    documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.into(),
            language_id: "reml".into(),
            version: -10,
            text: source.into(),
        },
    });
    let mut incremental = IncrementalLspStore::default();
    incremental.set_enabled(enabled);
    incremental.open(uri, -10, source);
    LspServerState {
        documents,
        incremental,
    }
}
fn params() -> Option<Value> {
    Some(
        json!({"textDocument":{"uri":"file:///workspace/formatting.reml"},"options":{"tabSize":4,"insertSpaces":true}}),
    )
}
fn changed(state: &mut LspServerState, source: &str, version: i64) {
    let p = DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: "file:///workspace/formatting.reml".into(),
            version,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: source.into(),
        }],
    };
    state.incremental.apply_change(&p);
    state.documents.apply_did_change(p);
}
fn response(state: &mut LspServerState, p: Option<Value>, range: bool, old: bool) -> Value {
    let id = JsonRpcId::Number(95);
    let r = match (range, old) {
        (false, true) => original::build_formatting_response(id, p, state),
        (false, false) => {
            current::build_formatting_response(id, p, &state.documents, &mut state.incremental)
        }
        (true, true) => original::build_range_formatting_response(id, p, state),
        (true, false) => current::build_range_formatting_response(id, p, &state.documents),
    };
    serde_json::to_value(r).unwrap()
}

#[test]
fn formatting_preserves_postfix_array_types() {
    let source = "fn grid(rows: u16 [ 3 ] [ 4 ]) -> [[u16;4];3] = rows\n";
    let expected = "fn grid(rows: u16[3][4]) -> [[u16; 4]; 3] = rows\n";
    let mut state = state(source, true);
    let formatted = response(&mut state, params(), false, false);
    assert_eq!(formatted["result"][0]["newText"], expected);
    changed(&mut state, expected, -9);
    assert_eq!(
        response(&mut state, params(), false, false)["result"],
        json!([])
    );
}

#[test]
fn collection_inlay_hints_display_the_inferred_types() {
    let uri = "file:///workspace/collections.reml";
    let text = "fn main() -> int {\n  let fixed = [3, 1, 2];\n  let work = [3, 1, 2, *];\n  fixed[0] + work.len()\n}\n";
    let mut input = Vec::new();
    frame(&mut input, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    frame(&mut input, json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    frame(&mut input, json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
        "textDocument":{"uri":uri,"languageId":"reml","version":1,"text":text}
    }}));
    frame(&mut input, json!({"jsonrpc":"2.0","id":2,"method":"textDocument/inlayHint","params":{
        "textDocument":{"uri":uri},
        "range":{"start":{"line":0,"character":0},"end":{"line":5,"character":0}}
    }}));
    frame(&mut input, json!({"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}));
    frame(&mut input, json!({"jsonrpc":"2.0","method":"exit","params":null}));
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut output = Cursor::new(output);
    while let Some(message) = read_lsp_frame(&mut output).unwrap() {
        let response: Value = serde_json::from_slice(&message).unwrap();
        if response["id"] == 2 {
            assert_eq!(response["result"][0]["label"], ": int[3]");
            assert_eq!(response["result"][1]["label"], ": Buffer<int>");
            return;
        }
    }
    panic!("inlayHint の応答がありません");
}

fn equal<T: std::fmt::Debug + PartialEq + serde::Serialize>(
    old: impl Fn() -> T,
    new: impl Fn() -> T,
) {
    for _ in 0..2 {
        assert_eq!(old(), new());
    }
    for _ in 0..5 {
        let (before, a) = measured(&old);
        let (after, b) = measured(&new);
        assert_eq!(after, before);
        assert_eq!(a, b);
        assert_eq!(
            serde_json::to_vec(&after).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
    }
}
#[test]
fn formatting_text_range_utf16_edits_bytes_and_allocations_match_original() {
    let sources = [
        "",
        "fn f()=1",
        "fn f() = 1\n",
        "fn f()=1\r\nfn g()=2\r\n",
        "日本😀\r\n終\n",
        "a\rb\r",
        "// 日本😀\nfn f()=1\n",
        "\n\n",
    ];
    let mut cases = 0;
    for source in sources {
        equal(
            || original::format_document_text(source),
            || current::format_document_text(source),
        );
        equal(
            || original::full_document_range(source),
            || current::full_document_range(source),
        );
        cases += 2;
        let endpoints = [
            Position {
                line: 0,
                character: 0,
            },
            Position {
                line: 0,
                character: 1,
            },
            Position {
                line: 0,
                character: 2,
            },
            Position {
                line: 0,
                character: 3,
            },
            Position {
                line: 0,
                character: 4,
            },
            Position {
                line: 1,
                character: 0,
            },
            Position {
                line: 1,
                character: 1,
            },
            Position {
                line: 2,
                character: 0,
            },
            Position {
                line: u32::MAX,
                character: u32::MAX,
            },
        ];
        for start in endpoints {
            for end in endpoints {
                let range = Range { start, end };
                equal(
                    || original::text_for_range(source, range),
                    || current::text_for_range(source, range),
                );
                equal(
                    || original::format_document_range(source, range),
                    || current::format_document_range(source, range),
                );
                equal(
                    || original::lsp_range_to_value(range),
                    || current::lsp_range_to_value(range),
                );
                cases += 3;
            }
        }
    }
    assert_eq!(
        current::full_document_range("日本😀\r\n終\n"),
        json!({"start":{"line":0,"character":0},"end":{"line":2,"character":0}})
    );
    assert_eq!(
        current::text_for_range(
            "😀",
            Range {
                start: Position {
                    line: 0,
                    character: 1
                },
                end: Position {
                    line: 0,
                    character: 2
                }
            }
        ),
        None
    );
    println!("formatting/range/UTF16 {cases} 構成、各5回割当一致");
}
#[test]
fn formatting_cache_generation_early_returns_and_allocations_match_original() {
    let uri = "file:///workspace/formatting.reml";
    let source = "fn f()=1\n";
    let updated = "fn g()=2\n";
    let mut cases = 0;
    for enabled in [false, true] {
        for missing_document in [false, true] {
            for cached in [None, Some(json!([])), Some(json!([{"cached":true}]))] {
                let mut old = state(source, enabled);
                let mut new = state(source, enabled);
                if let Some(value) = cached {
                    old.incremental.store_formatter_result(uri, value.clone());
                    new.incremental.store_formatter_result(uri, value);
                }
                if missing_document {
                    old.documents = DocumentStore::new();
                    new.documents = DocumentStore::new();
                }
                for p in [
                    None,
                    Some(Value::Null),
                    Some(json!({})),
                    Some(json!(false)),
                    Some(json!({"textDocument":{"uri":"missing"}})),
                    params(),
                ] {
                    for _ in 0..5 {
                        let input = p.clone();
                        let input2 = p.clone();
                        let (before, a) = measured(|| response(&mut old, input, false, true));
                        let (after, b) = measured(|| response(&mut new, input2, false, false));
                        assert_eq!(after, before);
                        assert_eq!(a, b);
                        assert_eq!(
                            serde_json::to_vec(&after).unwrap(),
                            serde_json::to_vec(&before).unwrap()
                        );
                        assert_eq!(old.documents, new.documents);
                        assert_eq!(
                            old.incremental.formatter_result(uri),
                            new.incremental.formatter_result(uri)
                        );
                        assert_eq!(
                            old.incremental.last_report(uri),
                            new.incremental.last_report(uri)
                        );
                        cases += 1;
                    }
                }
                changed(&mut old, updated, 42);
                changed(&mut new, updated, 42);
                assert_eq!(old.incremental.formatter_result(uri), None);
                assert_eq!(new.incremental.formatter_result(uri), None);
                assert_eq!(
                    response(&mut old, params(), false, true),
                    response(&mut new, params(), false, false)
                );
                assert_eq!(old.documents, new.documents);
                assert_eq!(new.documents.get(uri).unwrap().version, 42);
                if enabled {
                    assert_eq!(new.incremental.last_report(uri).unwrap().generation, 2);
                    assert!(new.incremental.formatter_result(uri).is_some());
                }
            }
        }
    }
    // Range formatting bypasses the formatter cache for reads and writes.
    let mut old = state("fn f()=1\n", true);
    let mut new = state("fn f()=1\n", true);
    old.incremental
        .store_formatter_result(uri, json!([{"keep":true}]));
    new.incremental
        .store_formatter_result(uri, json!([{"keep":true}]));
    let mut p = params().unwrap();
    p["range"] = json!({"start":{"line":0,"character":0},"end":{"line":0,"character":8}});
    assert_eq!(
        response(&mut old, Some(p.clone()), true, true),
        response(&mut new, Some(p), true, false)
    );
    assert_eq!(
        new.incremental.formatter_result(uri),
        Some(json!([{"keep":true}]))
    );
    println!("cache/拒否/世代 {cases} 構成");
}
fn frame(out: &mut Vec<u8>, value: Value) {
    write_lsp_frame(out, &serde_json::to_vec(&value).unwrap()).unwrap();
}
#[test]
fn formatting_and_range_public_stdio_match_original_after_change() {
    let uri = "file:///workspace/formatting.reml";
    let mut cases = 0;
    for enabled in [false, true] {
        for source in ["", "fn f()=1\n", "// 日本😀\r\nfn f()=1\r\n"] {
            let mut old = state(source, enabled);
            let mut input = vec![];
            frame(
                &mut input,
                json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"initializationOptions":{"reml":{"incrementalCst":enabled}}}}),
            );
            frame(
                &mut input,
                json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-10,"text":source}}}),
            );
            let mut expected = vec![];
            for phase in 0..2 {
                if phase == 1 {
                    let updated = "// 😀\nfn updated()=2\n";
                    changed(&mut old, updated, 42);
                    frame(
                        &mut input,
                        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":42},"contentChanges":[{"text":updated}]}}),
                    );
                }
                let mut inputs = vec![
                    (false, params()),
                    (false, params()),
                    (false, Some(Value::Null)),
                    (false, Some(json!({}))),
                    (false, Some(json!({"textDocument":{"uri":"missing"}}))),
                ];
                for (start, end) in [
                    (
                        Position {
                            line: 0,
                            character: 0,
                        },
                        Position {
                            line: 0,
                            character: 4,
                        },
                    ),
                    (
                        Position {
                            line: 0,
                            character: 1,
                        },
                        Position {
                            line: 0,
                            character: 3,
                        },
                    ),
                    (
                        Position {
                            line: 1,
                            character: 0,
                        },
                        Position {
                            line: 1,
                            character: 14,
                        },
                    ),
                    (
                        Position {
                            line: 1,
                            character: 1,
                        },
                        Position {
                            line: 0,
                            character: 0,
                        },
                    ),
                    (
                        Position {
                            line: u32::MAX,
                            character: 0,
                        },
                        Position {
                            line: u32::MAX,
                            character: u32::MAX,
                        },
                    ),
                ] {
                    let mut p = params().unwrap();
                    p["range"] = original::lsp_range_to_value(Range { start, end });
                    inputs.push((true, Some(p)));
                }
                for (range, p) in inputs {
                    let mut e = response(&mut old, p.clone(), range, true);
                    e["id"] = json!(expected.len() + 100);
                    expected.push(e);
                    frame(
                        &mut input,
                        json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":if range{"textDocument/rangeFormatting"}else{"textDocument/formatting"},"params":p}),
                    );
                    cases += 1;
                }
            }
            frame(&mut input, json!({"jsonrpc":"2.0","method":"exit"}));
            let mut output = vec![];
            let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
            assert_eq!(public.documents(), &old.documents);
            let mut reader = Cursor::new(output);
            let mut actual = vec![];
            while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
                let v: Value = serde_json::from_slice(&bytes).unwrap();
                if v["id"].as_u64().is_some_and(|id| id >= 100) {
                    actual.push(v);
                }
            }
            assert_eq!(actual, expected);
            assert_eq!(
                serde_json::to_vec(&actual).unwrap(),
                serde_json::to_vec(&expected).unwrap()
            );
        }
    }
    let mut s = state("fn f()=1\n", false);
    let r = response(&mut s, params(), false, false);
    assert_eq!(r["result"].as_array().unwrap().len(), 1);
    assert_eq!(
        r["result"][0]["newText"],
        source_format::format_document_text("fn f()=1\n")
    );
    assert_eq!(s.documents.get(uri).unwrap().text, "fn f()=1\n");
    println!("公開formatting/range {cases} 構成");
}

#[path = "lsp_semantic_display/comparisons.rs"]
mod semantic_display_comparisons;
mod parser {
    pub use reml_syntax::parser::path_syntax;
}
#[path = "lsp_semantic_display/shared_symbols.rs"]
mod symbol_lookup;

#[path = "../src/server/source_keywords.rs"]
mod source_keywords;
