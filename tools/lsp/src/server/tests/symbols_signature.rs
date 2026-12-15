//! Regression tests for symbols and signature help.
use super::*;

#[test]
fn record_update_shorthand_rename_preserves_field_keys() {
    use super::super::{project::ProjectContext, rename::build_rename_response};
    use crate::lsp::session::DocumentStore;

    let uri = "file:///workspace/update.reml";
    let source = "fn main() -> int { let pan = 3; let a = { pan, gain: 5 }; (a with { pan }).pan }";
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {"uri": uri, "languageId": "reml", "version": 1, "text": source}
        }))
        .unwrap(),
    );
    let parsed = documents.get(uri).unwrap().parse();
    let symbols = ProjectContext::default()
        .inspect_local_symbols(&documents, uri, &parsed, source, "pan")
        .expect("束縛の検査");
    assert_eq!(
        symbols
            .value_references
            .iter()
            .filter(|r| r.shorthand_field)
            .count(),
        2,
        "{:?}",
        symbols.value_references
    );
    for offset in [source.find("pan").unwrap(), source.find("pan }").unwrap()] {
        let edit = build_rename_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": {"uri": uri}, "position": {"line": 0, "character": offset},
                "newName": "position",
            })),
            &documents,
            &ProjectContext::default(),
        )
        .result
        .unwrap();
        let changes = edit["changes"][uri].as_array().expect("ローカル変数の改名");
        assert_eq!(changes.len(), 3, "{offset}: {edit}");
        assert_eq!(changes[0]["newText"], "position");
        assert_eq!(changes[1]["newText"], "pan: position", "{edit}");
        assert_eq!(changes[2]["newText"], "pan: position");
    }
}

#[test]
fn external_argument_labels_have_separate_rename_and_completion() {
    use super::super::{
        completion::build_completion_response, project::ProjectContext,
        rename::build_rename_response, signature_help::build_signature_help_response,
    };
    use crate::lsp::session::DocumentStore;

    let uri = "file:///workspace/argument_labels.reml";
    let declaration = "fn compute(amount n: Int, twice size: Int = n * 2) -> Int = n + size";
    let call = "fn main() -> Int = compute(amount: 14)";
    let source = format!("{declaration}\n{call}\n");
    let mut documents = DocumentStore::new();
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {"uri": uri, "languageId": "reml", "version": 1, "text": source}
        }))
        .unwrap(),
    );
    let project = ProjectContext::default();
    let call_position = call.find("amount").unwrap();
    let rename =
        |line, character, new_name| {
            build_rename_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": {"uri": uri}, "position": {"line": line, "character": character},
                "newName": new_name,
            })),
            &documents,
            &project,
        ).result.unwrap()
        };
    let external = rename(1, call_position, "input");
    let changes = external["changes"][uri].as_array().expect("ラベルの改名");
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0]["range"]["start"]["line"], 0);
    assert_eq!(changes[1]["range"]["start"]["line"], 1);
    let internal = rename(0, declaration.find("n: Int").unwrap(), "count");
    let changes = internal["changes"][uri].as_array().expect("内部名の改名");
    assert_eq!(changes.len(), 3);
    assert!(changes
        .iter()
        .all(|edit| edit["range"]["start"]["line"] == 0));

    let params = Some(json!({
        "textDocument":{"uri": uri},
        "position":{"line":1, "character":call_position},
    }));
    let signature =
        build_signature_help_response(JsonRpcId::Number(2), params.clone(), &documents, &project)
            .result
            .unwrap();
    assert_eq!(
        signature["signatures"][0]["parameters"][0]["label"],
        "amount n: int"
    );
    let completion = build_completion_response(JsonRpcId::Number(3), params, &documents, &project)
        .result
        .unwrap();
    assert!(
        completion
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["insertText"] == "amount: "),
        "{completion}"
    );
    assert!(
        completion
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["insertText"] != "n: "),
        "{completion}"
    );

    let unfinished_uri = "file:///workspace/unfinished_argument_label.reml";
    let unfinished = format!("{declaration}\nfn main() -> Int = compute(am)\n");
    documents.apply_did_open(
        serde_json::from_value(json!({
            "textDocument": {
                "uri": unfinished_uri, "languageId": "reml", "version": 1, "text": unfinished
            }
        }))
        .unwrap(),
    );
    let completion = build_completion_response(
        JsonRpcId::Number(4),
        Some(json!({
            "textDocument":{"uri": unfinished_uri},
            "position":{"line":1, "character":call_position + 2},
        })),
        &documents,
        &project,
    )
    .result
    .unwrap();
    let items = completion.as_array().unwrap();
    assert!(
        items.iter().any(|item| item["insertText"] == "amount: "),
        "{completion}"
    );
    assert!(
        items.iter().all(|item| item["insertText"] != "twice: "),
        "{completion}"
    );
}

#[test]
fn stdio_server_returns_definition_location() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/definition.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn foo() = 1\nfn bar() = foo()"
                }
            }
        }"#;
    let definition = br#"{
            "jsonrpc":"2.0",
            "id":13,
            "method":"textDocument/definition",
            "params":{
                "textDocument":{"uri":"file:///workspace/definition.reml"},
                "position":{"line":1,"character":11}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, definition).expect("definition frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let definition_response = read_lsp_frame(&mut out_reader)
        .expect("definition response should be readable")
        .expect("definition response should exist");
    let payload: Value =
        serde_json::from_slice(&definition_response).expect("definition response must be json");
    assert_eq!(payload.get("id"), Some(&json!(13)));
    let locations = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("definition result must be array");
    assert!(
        !locations.is_empty(),
        "definition must resolve at least one location"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_document_symbols() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/symbols.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module samples.symbols\n\ntype Expr = Number | Symbol\n\nstruct Point { x: I32, y: I32 }\n\nfn eval() = 1\n\ntest works { expect true }\n"
                }
            }
        }"#;
    let document_symbol = br#"{
            "jsonrpc":"2.0",
            "id":17,
            "method":"textDocument/documentSymbol",
            "params":{
                "textDocument":{"uri":"file:///workspace/symbols.reml"}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, document_symbol).expect("documentSymbol frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("documentSymbol response should be readable")
        .expect("documentSymbol response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("documentSymbol response must be json");
    assert_eq!(payload.get("id"), Some(&json!(17)));
    let symbols = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("documentSymbol result must be array");
    let names = symbols
        .iter()
        .filter_map(|symbol| symbol.get("name").and_then(Value::as_str))
        .collect::<Vec<_>>();
    assert!(names.contains(&"samples.symbols"));
    assert!(names.contains(&"Expr"));
    assert!(names.contains(&"Point"));
    assert!(names.contains(&"eval"));
    assert!(names.contains(&"works"));
    let expr = symbols
        .iter()
        .find(|symbol| symbol.get("name") == Some(&json!("Expr")))
        .expect("Expr symbol should exist");
    let expr_children = expr
        .get("children")
        .and_then(Value::as_array)
        .expect("Expr symbol must include children array");
    assert!(
        expr_children
            .iter()
            .any(|child| child.get("name") == Some(&json!("Number"))),
        "sum type variants should be nested under the type symbol"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_workspace_symbols_from_open_documents() {
    let first_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/alpha.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.alpha\n\nfn alphaMain() = 1\n"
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
                    "text":"module workspace.beta\n\ntype BetaValue = CaseA | CaseB\n\nfn betaMain() = 2\n"
                }
            }
        }"#;
    let workspace_symbol = br#"{
            "jsonrpc":"2.0",
            "id":18,
            "method":"workspace/symbol",
            "params":{
                "query":"Beta"
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, first_open).expect("first didOpen frame should be writable");
    write_lsp_frame(&mut input, second_open).expect("second didOpen frame should be writable");
    write_lsp_frame(&mut input, workspace_symbol)
        .expect("workspace/symbol frame should be writable");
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
        .expect("workspace/symbol response should be readable")
        .expect("workspace/symbol response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("workspace/symbol response must be json");
    assert_eq!(payload.get("id"), Some(&json!(18)));
    let symbols = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("workspace/symbol result must be array");
    assert!(
        symbols
            .iter()
            .any(|symbol| symbol.get("name") == Some(&json!("BetaValue"))),
        "workspace/symbol should include matching type symbol"
    );
    assert!(
        symbols.iter().all(|symbol| {
            symbol
                .get("location")
                .and_then(|location| location.get("uri"))
                .and_then(Value::as_str)
                .is_some()
        }),
        "workspace/symbol items must include locations"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_signature_help() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/signature.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn add(left: I32, right: I32) -> I32 = left\nfn main() = add(1, 2)\n"
                }
            }
        }"#;
    let signature_help = br#"{
            "jsonrpc":"2.0",
            "id":24,
            "method":"textDocument/signatureHelp",
            "params":{
                "textDocument":{"uri":"file:///workspace/signature.reml"},
                "position":{"line":1,"character":19}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, signature_help).expect("signatureHelp frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("signatureHelp response should be readable")
        .expect("signatureHelp response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("signatureHelp response must be json");
    assert_eq!(payload.get("id"), Some(&json!(24)));
    let result = payload
        .get("result")
        .and_then(Value::as_object)
        .expect("signatureHelp result must be object");
    assert_eq!(result.get("activeParameter"), Some(&json!(1)));
    let signatures = result
        .get("signatures")
        .and_then(Value::as_array)
        .expect("signatureHelp result must include signatures");
    assert!(
        signatures.iter().any(|signature| signature.get("label")
            == Some(&json!("fn add(left: I32, right: I32) -> I32"))),
        "signatureHelp should include matching function signature"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}
