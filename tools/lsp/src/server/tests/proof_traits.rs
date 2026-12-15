//! トレイトの表示と、証明用の旧プロトコルの拒否を確認する。
use super::*;

#[test]
fn stdio_server_returns_trait_implementation_locations() {
    let trait_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///workspace/trait.reml",
            "languageId": "reml",
            "version": 1,
            "text": "trait Show<T> { fn show(value: T) -> i64; }\n"
        }}
    });
    let impl_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///workspace/implementation.reml",
            "languageId": "reml",
            "version": 1,
            "text": "impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n"
        }}
    });
    let implementation = json!({
        "jsonrpc": "2.0",
        "id": 31,
        "method": "textDocument/implementation",
        "params": {
            "textDocument": {"uri": "file:///workspace/trait.reml"},
            "position": {"line": 0, "character": 7}
        }
    });
    let exit = json!({"jsonrpc":"2.0", "method":"exit", "params":{}});
    let mut input = Vec::new();
    write_lsp_frame(&mut input, trait_open.to_string().as_bytes()).expect("trait didOpen");
    write_lsp_frame(&mut input, impl_open.to_string().as_bytes()).expect("impl didOpen");
    write_lsp_frame(&mut input, implementation.to_string().as_bytes()).expect("implementation");
    write_lsp_frame(&mut input, exit.to_string().as_bytes()).expect("exit");

    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).expect("LSP run");
    let mut reader = Cursor::new(output);
    let _trait_publish = read_lsp_frame(&mut reader).expect("trait publish read");
    let _impl_publish = read_lsp_frame(&mut reader).expect("impl publish read");
    let response = read_lsp_frame(&mut reader)
        .expect("implementation read")
        .expect("implementation response");
    let response: Value = serde_json::from_slice(&response).expect("implementation JSON");
    let locations = response["result"].as_array().expect("location array");
    assert_eq!(locations.len(), 1);
    assert_eq!(
        locations[0]["uri"],
        json!("file:///workspace/implementation.reml")
    );
    assert_eq!(locations[0]["range"]["start"]["line"], json!(0));
}

#[test]
fn stdio_server_reports_unavailable_dependency_implementation_source_without_location() {
    let dependency_source = "pub trait Show<T> { fn show(value: T) -> Int64; }\nimpl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\n";
    let module = super::super::parse_lsp_module(dependency_source).expect("dependency parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.is_success(),
        "dependency typecheck: {:?}",
        report.violations
    );
    let artifact = export_trait_environment(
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
    .expect("dependency artifact export");
    let artifact_file = tempfile::NamedTempFile::new().expect("artifact temp file");
    fs::write(
        artifact_file.path(),
        artifact.to_canonical_json().expect("artifact JSON"),
    )
    .expect("artifact write");

    let initialize = json!({
        "jsonrpc": "2.0",
        "id": 40,
        "method": "initialize",
        "params": {
            "processId": null,
            "initializationOptions": { "reml": { "traitArtifacts": [{
                "alias": "Dep",
                "path": artifact_file.path().to_string_lossy()
            }]}}
        }
    });
    let source =
        "use package(Dep).dependency.{Show as Display}\nfn main() -> Int64 { Display.show(42) }\n";
    let did_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///workspace/consumer.reml",
            "languageId": "reml",
            "version": 1,
            "text": source
        }}
    });
    let implementation = json!({
        "jsonrpc": "2.0",
        "id": 41,
        "method": "textDocument/implementation",
        "params": {
            "textDocument": {"uri": "file:///workspace/consumer.reml"},
            "position": {"line": 1, "character": "fn main() -> Int64 { Display.".len() + 1}
        }
    });
    let exit = json!({"jsonrpc":"2.0", "method":"exit", "params":{}});
    let mut input = Vec::new();
    write_lsp_frame(&mut input, initialize.to_string().as_bytes()).expect("initialize");
    write_lsp_frame(&mut input, did_open.to_string().as_bytes()).expect("didOpen");
    write_lsp_frame(&mut input, implementation.to_string().as_bytes()).expect("implementation");
    write_lsp_frame(&mut input, exit.to_string().as_bytes()).expect("exit");

    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).expect("LSP run");
    let mut reader = Cursor::new(output);
    let initialize_response = read_lsp_frame(&mut reader)
        .expect("initialize response read")
        .expect("initialize response");
    let initialize_response: Value =
        serde_json::from_slice(&initialize_response).expect("initialize JSON");
    assert!(initialize_response.get("result").is_some());
    let _diagnostics = read_lsp_frame(&mut reader).expect("diagnostics read");
    let response = read_lsp_frame(&mut reader)
        .expect("implementation response read")
        .expect("implementation response");
    let response: Value = serde_json::from_slice(&response).expect("implementation JSON");
    assert_eq!(response.pointer("/error/code"), Some(&json!(-32004)));
    assert_eq!(
        response.pointer("/error/data/code"),
        Some(&json!("typeclass.lsp.source_unavailable"))
    );
    assert_eq!(
        response.pointer("/error/data/reason"),
        Some(&json!("dependency_source_not_attached"))
    );
    assert_eq!(response.pointer("/error/data/alias"), Some(&json!("Dep")));
    assert!(response.pointer("/error/data/traitIdentity").is_some());
    assert!(response.pointer("/error/data/implIdentities/0").is_some());
    assert!(response.get("result").is_none());
}

#[test]
fn stdio_server_returns_selected_trait_proof_hover() {
    let source = "trait Show<T> { fn show(value: T) -> Int64; }\nimpl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\nfn main() -> Int64 { Show::show(42) }\n";
    let did_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///workspace/proof.reml",
            "languageId": "reml",
            "version": 1,
            "text": source
        }}
    });
    let hover = json!({
        "jsonrpc": "2.0",
        "id": 32,
        "method": "textDocument/hover",
        "params": {
            "textDocument": {"uri": "file:///workspace/proof.reml"},
            "position": {"line": 2, "character": 24}
        }
    });
    let exit = json!({"jsonrpc":"2.0", "method":"exit", "params":{}});
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open.to_string().as_bytes()).expect("didOpen");
    write_lsp_frame(&mut input, hover.to_string().as_bytes()).expect("hover");
    write_lsp_frame(&mut input, exit.to_string().as_bytes()).expect("exit");

    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).expect("LSP run");
    let mut reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut reader).expect("publish read");
    let response = read_lsp_frame(&mut reader)
        .expect("hover read")
        .expect("hover response");
    let response: Value = serde_json::from_slice(&response).expect("hover JSON");
    let contents = response["result"]["contents"]["value"]
        .as_str()
        .expect("proof hover contents");
    assert!(contents.contains("Trait proof"), "{contents}");
    assert!(contents.contains("Show::Int64"), "{contents}");
}

#[test]
fn stdio_server_offers_missing_trait_method_action() {
    let source = "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {\n}\n";
    let did_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///workspace/missing-item.reml",
            "languageId": "reml",
            "version": 1,
            "text": source
        }}
    });
    let action = json!({
        "jsonrpc": "2.0",
        "id": 33,
        "method": "textDocument/codeAction",
        "params": {
            "textDocument": {"uri": "file:///workspace/missing-item.reml"},
            "range": {
                "start": {"line": 1, "character": 0},
                "end": {"line": 2, "character": 1}
            },
            "context": {"diagnostics": []}
        }
    });
    let exit = json!({"jsonrpc":"2.0", "method":"exit", "params":{}});
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open.to_string().as_bytes()).expect("didOpen");
    write_lsp_frame(&mut input, action.to_string().as_bytes()).expect("codeAction");
    write_lsp_frame(&mut input, exit.to_string().as_bytes()).expect("exit");

    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).expect("LSP run");
    let mut reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut reader).expect("publish read");
    let response = read_lsp_frame(&mut reader)
        .expect("codeAction read")
        .expect("codeAction response");
    let response: Value = serde_json::from_slice(&response).expect("codeAction JSON");
    let actions = response["result"].as_array().expect("action array");
    let action = actions
        .iter()
        .find(|action| action["kind"] == json!("quickfix.reml.trait.missingItem"))
        .expect("missing trait method action");
    let edit = action["edit"]["changes"]["file:///workspace/missing-item.reml"][0]["newText"]
        .as_str()
        .expect("new text");
    assert!(edit.contains("fn show(value: i64) -> i64"), "{edit}");
    assert!(edit.contains("TODO: implement Show::show"), "{edit}");
}

#[test]
fn stdio_rejects_proof_status_and_keeps_test_lenses() {
    let directory = tempfile::tempdir().unwrap();
    let absent_manifest = directory.path().join("absent-proof-manifest.json");
    let uri = "file:///workspace/main.reml";
    let messages = [
        json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize",
            "params":{"initializationOptions":{"reml":{"guaranteeManifests":[absent_manifest]}}}
        }),
        json!({
            "jsonrpc":"2.0", "method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,
                "text":"test works { expect true }"}}
        }),
        json!({
            "jsonrpc":"2.0", "id":2, "method":"reml/proofStatus",
            "params":{"textDocument":{"uri":uri}}
        }),
        json!({
            "jsonrpc":"2.0", "id":3, "method":"textDocument/codeLens",
            "params":{"textDocument":{"uri":uri}}
        }),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, message.to_string().as_bytes()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut responses = Cursor::new(output);
    let mut next = || -> Value {
        serde_json::from_slice(&read_lsp_frame(&mut responses).unwrap().unwrap()).unwrap()
    };

    let initialize = next();
    let capabilities = &initialize["result"]["capabilities"];
    assert_eq!(capabilities["codeLensProvider"]["resolveProvider"], false);
    assert!(capabilities
        .pointer("/experimental/reml/proofStatusProvider")
        .is_none());
    assert_eq!(
        capabilities["executeCommandProvider"]["commands"],
        json!([
            COMMAND_FORMAT_DOCUMENT,
            COMMAND_REFRESH_DIAGNOSTICS,
            COMMAND_RUN_TEST,
            COMMAND_DEBUG_TEST
        ]),
    );
    let diagnostic = next();
    assert_eq!(diagnostic["method"], "textDocument/publishDiagnostics");
    let status = next();
    assert_eq!(status["id"], 2);
    assert_eq!(status["error"]["code"], -32601);
    let lenses = next();
    assert_eq!(lenses["id"], 3);
    assert_eq!(lenses["result"].as_array().unwrap().len(), 2);
    assert_eq!(lenses["result"][0]["command"]["command"], COMMAND_RUN_TEST);
    assert_eq!(
        lenses["result"][1]["command"]["command"],
        COMMAND_DEBUG_TEST
    );
}
