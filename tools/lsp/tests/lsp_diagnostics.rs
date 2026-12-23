//! Compares the original and current diagnostics with a fixed clock and checks the public standard I/O projection.
use reml_syntax::diagnostic::{
    DiagnosticDomain, DiagnosticFixIt, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic,
};
use reml_syntax::error::Recoverability;
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use reml_lsp::session::OpenDocument;
use reml_syntax::Span;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Cursor;
use std::path::Path;

mod diagnostic {
    pub use reml_syntax::diagnostic::{json, DiagnosticDomain, FrontendDiagnostic};
    pub mod formatter {
        // Fix the external clock for the comparison while retaining production clock calls.
        pub fn current_timestamp() -> String {
            "2026-10-03T22:31:17+09:00".into()
        }
    }
}
mod error {
    pub use reml_syntax::error::Recoverability;
}
mod lsp {
    pub use reml_lsp::session;
}
use reml_lsp::publish;
mod output {
    pub use reml_lsp::publish as cli;
}
mod parser {
    pub use reml_syntax::parser::ast;
    pub use reml_syntax::parser::{ParserDriver, ParserOptions, RunConfig};
}
const LSP_SCHEMA_VERSION: &str = "4.0.0";
#[path = "../src/server/diagnostics.rs"]
mod current;
#[path = "lsp_diagnostics/original.rs"]
mod original;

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
fn measured(build: impl FnOnce() -> Value) -> (Value, (usize, usize)) {
    ALLOCATIONS.with(|counts| counts.set(Some((0, 0))));
    let value = build();
    let counts = ALLOCATIONS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

#[test]
fn diagnostic_domains_spans_extensions_expected_and_allocations_match_original() {
    let warm = FrontendDiagnostic::new("warmup");
    let index = diagnostic::json::LineIndex::new("");
    original::frontend_diagnostic_to_json(warm.clone(), &index, Path::new("warmup"), "", None);
    current::frontend_diagnostic_to_json(warm, &index, Path::new("warmup"), "", None);
    let domains = [
        None,
        Some(DiagnosticDomain::Parser),
        Some(DiagnosticDomain::Type),
        Some(DiagnosticDomain::Other("独自".into())),
    ];
    let sources = ["日本😀\r\nfn value() = 3\n", "fn value() = 3\n"];
    let mut compared = 0;
    for domain in domains {
        for recoverability in [Recoverability::Fatal, Recoverability::Recoverable] {
            for span in [
                None,
                Some(Span::new(0, 0)),
                Some(Span::new(3, 10)),
                Some(Span::new(1000, 1001)),
            ] {
                for extension in 0..3 {
                    for expected in 0..3 {
                        for version in [None, Some(-1), Some(42)] {
                            for source in sources {
                                let mut diag =
                                    FrontendDiagnostic::new("診断😀").with_code("parser.fixture");
                                if expected == 1 {
                                    diag.set_id(uuid::Uuid::nil());
                                } else if expected == 2 {
                                    diag.set_id(uuid::Uuid::from_u128(
                                        0x123456789abc4def8abc123456789abc,
                                    ));
                                }
                                diag.domain = domain.clone();
                                diag.recoverability = recoverability;
                                diag.set_severity(if expected == 0 {
                                    DiagnosticSeverity::Warning
                                } else {
                                    DiagnosticSeverity::Error
                                });
                                if let Some(span) = span {
                                    diag.set_span(span);
                                }
                                diag.timestamp = "元のtimestamp".into();
                                diag.fixits
                                    .push(DiagnosticFixIt::insert(Span::new(0, 0), "let "));
                                if extension == 1 {
                                    diag.extensions
                                        .insert("diagnostic.v2".into(), json!({"old":true}));
                                    diag.extensions
                                        .insert("recover".into(), json!({"retain":"既存"}));
                                } else if extension == 2 {
                                    diag.extensions.insert(
                                        "custom".into(),
                                        json!({"array":[1,"日本😀",null]}),
                                    );
                                    diag.extensions.insert("recover".into(), Value::Null);
                                }
                                if expected == 1 {
                                    diag.expected_tokens = vec!["identifier".into(), "日本".into()];
                                    diag.expected_humanized = Some("識別子が必要".into());
                                } else if expected == 2 {
                                    diag.add_note(DiagnosticNote::new(
                                        "recover.expected_tokens",
                                        "復旧候補",
                                    ));
                                }
                                let index = diagnostic::json::LineIndex::new(source);
                                let path = Path::new("file:///workspace/日本.reml");
                                let expected_id = diag.id.map(|id| id.to_string());
                                let before = diag.clone();
                                let after = diag;
                                let (old, old_alloc) = measured(|| {
                                    original::frontend_diagnostic_to_json(
                                        before, &index, path, source, version,
                                    )
                                });
                                let (new, new_alloc) = measured(|| {
                                    current::frontend_diagnostic_to_json(
                                        after, &index, path, source, version,
                                    )
                                });
                                assert_eq!(new, old, "domain/span/recover/versionを維持");
                                assert_eq!(new["id"], serde_json::to_value(expected_id).unwrap());
                                assert_eq!(
                                    serde_json::to_vec(&new).unwrap(),
                                    serde_json::to_vec(&old).unwrap()
                                );
                                assert_eq!(new_alloc, old_alloc, "追加clone/heapを拒否");
                                assert_eq!(
                                    new["extensions"]["diagnostic.v2"]["run_id"],
                                    uuid::Uuid::nil().to_string()
                                );
                                assert_eq!(
                                    new["extensions"]["diagnostic.v2"]["timestamp"],
                                    diagnostic::formatter::current_timestamp()
                                );
                                if extension == 1 {
                                    assert_eq!(new["extensions"]["recover"]["retain"], "既存");
                                }
                                if extension == 2 {
                                    assert!(new["extensions"]["recover"].is_null());
                                }
                                compared += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(compared, 1728);
}

fn normalize_clock(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "timestamp" {
                    *child = json!("wall-clock");
                } else {
                    normalize_clock(child);
                }
            }
        }
        Value::Array(values) => {
            for child in values {
                normalize_clock(child);
            }
        }
        _ => {}
    }
}
fn normalize_parser_id(diagnostic: &mut Value) {
    let id = diagnostic.get_mut("id").expect("parser診断ID fieldを維持");
    // Diagnostics constructed outside the builder serialize their absent ID as null. Preserve that field shape.
    if id.is_null() {
        return;
    }
    let parsed = uuid::Uuid::parse_str(id.as_str().expect("parser IDは文字列")).unwrap();
    assert_eq!(parsed.as_bytes()[6] >> 4, 4, "元builderのUUID v4を維持");
    assert_eq!(parsed.as_bytes()[8] & 0xc0, 0x80, "RFC variantを維持");
    *id = json!("parser-generated-v4");
}
fn normalize_notification_ids(notification: &mut Value) {
    for value in notification["params"]["diagnostics"]
        .as_array_mut()
        .unwrap()
    {
        normalize_parser_id(value.pointer_mut("/data/diagnostic").unwrap());
    }
}
#[test]
fn actual_parser_collection_and_public_notifications_match_original() {
    let sources = [
        "fn value() = 3\n",
        "fn broken( = \"日本😀\"\n",
        "use std.collections.list.push_back\nuse std.collections.list.push_back\n",
        "fn missing() = if true then\n",
    ];
    let mut refusals = 0;
    for source in sources {
        let document = OpenDocument {
            uri: "file:///workspace/日本.reml".into(),
            language_id: Some("reml".into()),
            version: 7,
            text: source.into(),
            last_saved_version: None,
            syntax_limits: Default::default(),
        };
        let mut old = original::collect_parser_diagnostics_json(&document);
        let mut new = current::collect_parser_diagnostics_json(&document);
        // Check that publishing the same diagnostic preserves its exact ID.
        let forwarded =
            reml_lsp::publish::build_lsp_publish_diagnostics(&document.uri, &old, 7);
        for (index, value) in old.iter().enumerate() {
            assert_eq!(
                forwarded["params"]["diagnostics"][index]["data"]["diagnostic"]["id"],
                value["id"]
            );
        }
        for diagnostic in old.iter_mut().chain(new.iter_mut()) {
            normalize_parser_id(diagnostic);
        }
        assert_eq!(new, old);
        if !old.is_empty() {
            refusals += 1;
        }
        let mut expected = original::build_publish_diagnostics_notification(&document, 7);
        let mut published =
            current::build_publish_diagnostics_notification(&document, Vec::new(), |_| Vec::new());
        normalize_notification_ids(&mut published);
        normalize_notification_ids(&mut expected);
        assert_eq!(published, expected);
        let message = json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":document.uri,"languageId":"reml","version":7,"text":source}}});
        let mut input = Vec::new();
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        let mut output = Vec::new();
        let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(state.documents().get(&document.uri).unwrap().text, source);
        let mut reader = Cursor::new(output);
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        assert!(read_lsp_frame(&mut reader).unwrap().is_none());
        let mut actual: Value = serde_json::from_slice(&bytes).unwrap();
        normalize_notification_ids(&mut actual);
        normalize_clock(&mut actual);
        normalize_clock(&mut expected);
        assert_eq!(actual, expected);
        assert_eq!(
            serde_json::to_vec(&actual).unwrap(),
            serde_json::to_vec(&expected).unwrap()
        );
    }
    assert!(refusals >= 2, "parser拒否経路も実際に検証する");
}

#[test]
fn unicode_diagnostic_ranges_follow_the_published_document_version() {
    let uri = "file:///workspace/diagnostic.reml";
    let opened = "fn main() -> int { let label = \"😀e\u{301}\"; let = 0 }\n";
    let changed = "\nfn main() -> int { let label = \"漢😀e\u{301}\"; let = 0 }\n";
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "capabilities":{"general":{"positionEncodings":["utf-8","utf-16"]}}
        }}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"reml","version":7,"text":opened}
        }}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":uri,"version":8},"contentChanges":[{"text":changed}]
        }}),
    ];
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut reader = Cursor::new(output);
    let initialize: Value =
        serde_json::from_slice(&read_lsp_frame(&mut reader).unwrap().unwrap()).unwrap();
    assert_eq!(
        initialize["result"]["capabilities"]["positionEncoding"],
        "utf-16"
    );

    for (version, line, character, byte_column) in [(7, 0, 43, 47), (8, 1, 44, 50)] {
        let message: Value =
            serde_json::from_slice(&read_lsp_frame(&mut reader).unwrap().unwrap()).unwrap();
        assert_eq!(message["params"]["version"], version);
        let diagnostic = &message["params"]["diagnostics"][0];
        assert_eq!(
            diagnostic["range"],
            json!({
                "start":{"line":line,"character":character},
                "end":{"line":line,"character":character+1}
            })
        );
        let diagnostic_data = &diagnostic["data"]["diagnostic"];
        assert_eq!(diagnostic_data["source"]["version"], version);
        assert_eq!(diagnostic_data["primary"]["start_col"], byte_column);
    }
    assert!(read_lsp_frame(&mut reader).unwrap().is_none());
}

#[test]
fn lsp_architecture_rechecks_open_buffers_and_keeps_confirmed_policy_diagnostics() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path();
    let root = url::Url::from_directory_path(path).unwrap();
    let relative = |name: &str| {
        url::Url::from_file_path(path.join(name))
            .unwrap()
            .to_string()
    };
    let app = relative("app.reml");
    let editing = relative("editing.reml");
    let missing = relative("unsaved.reml");
    let app_text = "module App.Main\nuse package.Domain.Model as Model\nfn main() -> int = 0\n";
    let incomplete = "module App.Editing\nuse package.\nfn main() -> int = 0\n";
    let unresolved =
        "module App.Editing\nuse package.Missing.Target as Missing\nfn main() -> int = 0\n";
    std::fs::write(path.join("app.reml"), app_text).unwrap();
    std::fs::write(path.join("editing.reml"), incomplete).unwrap();
    std::fs::write(
        path.join("domain.reml"),
        "module Domain.Model\nfn answer() -> int = 42\n",
    )
    .unwrap();
    std::fs::write(path.join("policy.json"), json!({
        "schema":"reml.architecture-policy/1","strict_parse":true,"default_action":"allow",
        "rules":[{"id":"block-model","from":{"module":"App.Main"},"to":{"module":"Domain.Model"},"action":"deny"}]
    }).to_string()).unwrap();
    let open = |uri: &str, text: &str| {
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"reml","version":1,"text":text}
        }})
    };
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "rootUri":root.as_str(),"capabilities":{},"initializationOptions":{"reml":{"architecturePolicy":"policy.json"}}
        }}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        open(&app, app_text),
        open(&editing, incomplete),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":editing,"version":2},"contentChanges":[{"text":unresolved}]
        }}),
        open(&missing, "module Missing.Target\nfn answer() -> int = 42\n"),
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":missing}}}),
    ];
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut reader = Cursor::new(output);
    let mut reports = Vec::<Value>::new();
    while let Some(frame) = read_lsp_frame(&mut reader).unwrap() {
        let message: Value = serde_json::from_slice(&frame).unwrap();
        if message["method"] == "textDocument/publishDiagnostics" {
            reports.push(message["params"].clone());
        }
    }
    let app_diagnostic = reports.iter().find(|report| report["uri"] == app).unwrap()["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["code"] == "architecture.dependency.forbidden")
        .unwrap();
    assert_eq!(app_diagnostic["range"]["start"]["line"], 1);
    assert_eq!(
        app_diagnostic["data"]["diagnostic"]["extensions"]["architecture"]["rule_id"],
        "block-model"
    );

    let editing_reports: Vec<_> = reports
        .iter()
        .filter(|report| report["uri"] == editing)
        .collect();
    let pending = editing_reports[0]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["code"] == "architecture.dependency.pending")
        .unwrap();
    assert_eq!(
        pending["range"],
        json!({"start":{"line":1,"character":0},"end":{"line":1,"character":3}})
    );
    let status = |report: &Value| {
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "architecture.module.unknown")
    };
    assert_eq!(
        editing_reports
            .iter()
            .map(|report| status(report))
            .collect::<Vec<_>>(),
        [false, true, false, true]
    );
    assert_eq!(
        std::fs::read_to_string(path.join("editing.reml")).unwrap(),
        incomplete
    );
    assert!(!path.join("unsaved.reml").exists());
}
