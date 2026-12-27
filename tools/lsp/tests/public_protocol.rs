//! Checks editor features through the public standard I/O server.
use reml_analysis::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};
use reml_contracts::trait_environment::{PackageIdentity, TraitEnvironmentArtifact};
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use reml_syntax::parser::{ParserDriver, ParserOptions, RunConfig};
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;

#[test]
fn group_items_have_local_edits_and_hover_only_in_attribute_positions() {
    fn request(marked: &str, method: &str) -> Value {
        let (prefix, suffix) = marked.split_once('§').unwrap();
        let source = format!("{prefix}{suffix}");
        let uri = "file:///workspace/groups.reml";
        let line = prefix.matches('\n').count();
        let character = prefix.rsplit('\n').next().unwrap().encode_utf16().count();
        let mut input = Vec::new();
        for message in [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
            json!({"jsonrpc":"2.0","id":71,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}),
        ] {
            write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut reader = Cursor::new(output);
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let value = serde_json::from_slice::<Value>(&bytes).unwrap();
            if value["id"] == 71 {
                return value["result"].clone();
            }
        }
        panic!("応答がありません");
    }
    let complete = |source: &str| {
        request(source, "textDocument/completion")
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["data"]["canonicalAttribute"] == "inline")
            .cloned()
    };
    let item = complete("@[pure, inl§").unwrap();
    assert_eq!(item["label"], "inline");
    assert_eq!(
        item["textEdit"],
        json!({"newText":"inline","range":{"start":{"line":0,"character":8},"end":{"line":0,"character":11}}})
    );
    let hover = request("@[pure,\n  inl§ine]\nfn f() = 1", "textDocument/hover");
    assert_eq!(
        hover["range"],
        json!({"start":{"line":1,"character":2},"end":{"line":1,"character":8}})
    );
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("@inline"));
    assert!(complete("@[§").is_some());
    assert!(complete("@[tag(\"😀,]\", \"b\"), §").is_some());
    assert!(
        complete("@[dsl_export(requires_capabilities: [\"parse\", \"core.lsp\"]), inl§").is_some()
    );
    for source in [
        "@[tag(\"a\", inl§ine)]",
        "@[tag(\"@[inl§ine]\")]",
        "@[pure, // inl§ine\n]",
        "// @inl§ine",
        "fn f() = \"@inl§ine\"",
    ] {
        assert!(complete(source).is_none(), "{source}");
        let hover = request(source, "textDocument/hover");
        assert!(!hover.to_string().contains("**`@inline`**"), "{source}");
    }
}

#[test]
fn public_storage_api_completion_and_hover_use_the_catalog() {
    let uri = "file:///workspace/storage.reml";
    let source = "fn shared(slot: Slot<int>) -> Slot<int> = std.collections.slot.share(slot)";
    let character = source.find("share(").unwrap();
    let mut input = Vec::new();
    for message in [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
        json!({"jsonrpc":"2.0","id":17,"method":"textDocument/completion","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character}}}),
        json!({"jsonrpc":"2.0","id":18,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character+1}}}),
    ] {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut frames = Cursor::new(output);
    let responses = std::iter::from_fn(|| read_lsp_frame(&mut frames).unwrap())
        .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        .collect::<Vec<_>>();
    let item = responses
        .iter()
        .find(|response| response["id"] == 17)
        .unwrap()["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == reml_contracts::stdlib::v3::SLOT_SHARE)
        .unwrap();
    assert_eq!(item["insertText"], "share");
    assert_eq!(item["detail"], "effect {rc, panic}");
    let hover = responses
        .iter()
        .find(|response| response["id"] == 18)
        .unwrap()["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(hover.contains(reml_contracts::stdlib::v3::SLOT_SHARE));
    assert!(hover.contains("effect {rc, panic}"));
}

#[test]
fn public_api_discovery_proposes_only_callable_members_and_inserts_a_canonical_import() {
    let document = "module Fixture.Main\nuse std.text as Text\nfn main() { Text. }";
    let import = "module Fixture.Normalize\nfn main() { 正規化 }";
    for (source, needle, expected) in [
        (document, "Text.", "std.text.find"),
        (import, "正規化", "std.text.unicode.normalize"),
    ] {
        let uri = "file:///workspace/discovery.reml";
        let cursor = source.find(needle).unwrap() + needle.len();
        let before = &source[..cursor];
        let line = before.matches('\n').count();
        let character = before.rsplit('\n').next().unwrap().encode_utf16().count();
        let mut input = Vec::new();
        for message in [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
            json!({"jsonrpc":"2.0","id":27,"method":"textDocument/completion","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}),
        ] {
            write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut frames = Cursor::new(output);
        let response = std::iter::from_fn(|| read_lsp_frame(&mut frames).unwrap())
            .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
            .find(|message| message["id"] == 27)
            .unwrap();
        let candidates = response["result"].as_array().unwrap();
        let item = candidates
            .iter()
            .find(|candidate| candidate["data"]["canonicalPath"] == expected)
            .unwrap();
        if needle == "Text." {
            assert!(candidates
                .iter()
                .all(|candidate| candidate["data"]["importKind"] == "api_member"));
            assert_eq!(item["textEdit"]["newText"], "Text.find");
            assert!(!candidates
                .iter()
                .any(|candidate| candidate["label"] == "normalize"));
        } else {
            assert_eq!(item["textEdit"]["newText"], "Unicode.normalize");
            assert_eq!(
                item["additionalTextEdits"][0]["newText"],
                "use std.text.unicode as Unicode\n"
            );
            assert_eq!(item["additionalTextEdits"][0]["range"]["start"]["line"], 1);
        }
    }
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

fn frame(out: &mut Vec<u8>, value: Value) {
    write_lsp_frame(out, &serde_json::to_vec(&value).unwrap()).unwrap();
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
    let expected = reml_fmt::format_document(&complete);
    assert!(expected.semantic_preserved);
    assert_eq!(text, expected.formatted);
    assert!(text.contains("match true {\n  // アーム\n  | true -> 42"));
    assert_eq!(reml_fmt::format_document_text(text), text);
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

fn artifact() -> TraitEnvironmentArtifact {
    let source = "pub trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n";
    let config = RunConfig::default();
    let module = ParserDriver::parse_with_options_and_run_config(
        source,
        ParserOptions::from_run_config(&config),
        config,
    )
    .value
    .unwrap();
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    export_trait_environment(
        &module,
        &report.typed_module,
        PackageIdentity {
            name: "dependency".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:test".into(),
            checksum_sha256: "1".repeat(64),
        },
        "dependency",
        TraitArtifactFingerprints {
            compiler: "compiler:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source:test".into(),
        },
    )
    .unwrap()
}

#[test]
fn failed_initialize_keeps_existing_dependency_catalog_for_implementation() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), artifact().to_canonical_json().unwrap()).unwrap();
    let uri = "file:///workspace/consumer.reml";
    let source =
        "use package(Dep).dependency.{Show as Display}\nfn main() -> i64 { Display.show(42) }\n";
    let character = "fn main() -> i64 { Display.".len() + 1;
    let mut messages = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"Dep","path":file.path()}]}}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"Other","path":file.path()},{"alias":"Other","path":file.path()}]}}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"textDocument/implementation","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":character}}}),
    ];
    let namespace_source =
        "use package(Dep).dependency as Api\nfn main() -> i64 { Api.Show.show(42) }\n";
    let wrong_module_source = concat!(
        "use package(Dep).unrelated as Api\n",
        "trait Show<T> { fn show(value: T) -> i64; }\n",
        "impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n",
        "fn main() -> i64 { Api.Show.show(42) }\n",
    );
    let unimported_source = "fn main() -> i64 { Dep.Show.show(42) }\n";
    for (index, text) in [namespace_source, wrong_module_source, unimported_source]
        .into_iter()
        .enumerate()
    {
        let uri = format!("file:///workspace/dependency-{index}.reml");
        let line = text.lines().count() - 1;
        let character = text.lines().last().unwrap().find("show").unwrap() + 1;
        messages.push(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":text}}}));
        messages.push(json!({"jsonrpc":"2.0","id":4 + index,"method":"textDocument/implementation","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}));
    }
    messages.push(json!({"jsonrpc":"2.0","method":"exit"}));
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut reader = Cursor::new(output);
    let mut responses = Vec::new();
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        responses.push(serde_json::from_slice::<Value>(&bytes).unwrap());
    }
    assert_eq!(responses.len(), 10);
    assert!(responses[0].get("result").is_some());
    assert_eq!(
        responses[1]["error"]["data"]["code"],
        "typeclass.lsp.artifact_invalid"
    );
    assert_eq!(
        responses[1]["error"]["data"]["detail"],
        "dependency trait alias must be unique"
    );
    assert_eq!(responses[3]["error"]["code"], -32004);
    assert_eq!(
        responses[3]["error"]["data"]["code"],
        "typeclass.lsp.source_unavailable"
    );
    assert_eq!(responses[3]["error"]["data"]["alias"], "Dep");
    assert_eq!(responses[5]["error"], responses[3]["error"]);
    assert_eq!(responses[7]["result"], json!([]));
    assert_eq!(responses[9]["result"], json!([]));
}

/// 既定のスタックでは型検査が使い切る深さの式を、サーバーの実行ファイルで開く。
#[test]
fn server_survives_deeply_nested_calls() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let depth = 300;
    let source = format!(
        "fn inc(x: int) -> int = x + 1\nfn main() -> int = {}0{}\n",
        "inc(".repeat(depth),
        ")".repeat(depth)
    );
    let uri = "file:///workspace/deep.reml";
    let mut input = Vec::new();
    for message in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":3}}}),
        json!({"jsonrpc":"2.0","method":"exit","params":{}}),
    ] {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut server = Command::new(env!("CARGO_BIN_EXE_reml-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("言語サーバーを起動する");
    let mut stdin = server.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let result = server.wait_with_output().expect("言語サーバーの終了を待つ");
    writer.join().unwrap().expect("要求を送る");
    assert!(result.status.success(), "{result:?}");
    let mut reader = Cursor::new(result.stdout);
    let mut ids = Vec::new();
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        ids.push(serde_json::from_slice::<Value>(&bytes).unwrap()["id"].clone());
    }
    assert!(ids.contains(&json!(2)), "{ids:?}");
}
