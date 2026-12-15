//! Compares the original and current dry-run implementations and the public standard I/O response.
use super::*;
const COMMAND_FORMAT_DOCUMENT: &str = "reml.formatDocument";
const COMMAND_REFRESH_DIAGNOSTICS: &str = "reml.refreshDiagnostics";
const COMMAND_RUN_TEST: &str = "reml.runTest";
const COMMAND_DEBUG_TEST: &str = "reml.debugTest";
const JSONRPC_INVALID_PARAMS: i64 = -32602;
#[path = "../../src/server/command_dry_run.rs"]
mod current;
use super::execute_command;
#[path = "original.rs"]
mod original;
const COMMAND_DRY_RUN_PROTOCOL: &str = "reml.ide.codeActionCommandDryRun.v1";
const COMMAND_VERIFY_GUARANTEE: &str = "reml.verifyGuarantee";
const COMMAND_REFRESH_PROOF: &str = "reml.refreshProof";
const COMMAND_SHOW_COUNTEREXAMPLE: &str = "reml.showCounterexample";
const COMMAND_SHOW_PROOF_DEPENDENCIES: &str = "reml.showProofDependencies";
fn parameters() -> Vec<Option<Value>> {
    let mut values = vec![
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"command":7})),
        Some(json!({"command":"reml.formatDocument","arguments":{}})),
    ];
    for command in [
        COMMAND_FORMAT_DOCUMENT,
        COMMAND_REFRESH_DIAGNOSTICS,
        COMMAND_RUN_TEST,
        COMMAND_DEBUG_TEST,
        "unknown",
        "",
        COMMAND_VERIFY_GUARANTEE,
        COMMAND_REFRESH_PROOF,
        COMMAND_SHOW_COUNTEREXAMPLE,
        COMMAND_SHOW_PROOF_DEPENDENCIES,
    ] {
        for arguments in [
            Value::Null,
            json!([]),
            json!([null]),
            json!(["file:///workspace/hover.reml"]),
            json!([{"uri":"file:///workspace/hover.reml"}]),
            json!([{"textDocument":{"uri":"file:///workspace/hover.reml"},"uri":"file:///missing.reml"}]),
            json!([{"uri":"file:///workspace/hover.reml","testId":"日本😀"}]),
            json!([{"uri":"","testId":"x"}]),
            json!([{"uri":"file:///missing.reml","testId":"x"}]),
            json!([{"uri":7,"testId":false}]),
            json!([{"uri":"file:///workspace/hover.reml","testId":""}]),
        ] {
            values.push(Some(json!({"command":command,"arguments":arguments})));
        }
    }
    values
}
#[test]
fn dry_run_values_bytes_and_allocations_match_original() {
    let params = parameters();
    let mut cases = 0;
    for source in [
        "fn main() = 1\n",
        "// 日本😀\r\nfn main()=1   \r\n",
        "fn broken( =\n",
    ] {
        let state = state(source);
        // The first invocation allocates four extra objects and 340 extra bytes even for identical implementations. Warm up both sides.
        let warm = Some(
            json!({"command":COMMAND_FORMAT_DOCUMENT,"arguments":["file:///workspace/hover.reml"]}),
        );
        for _ in 0..2 {
            let a = original::build_command_dry_run_response(
                JsonRpcId::Number(1),
                warm.clone(),
                &state,
            );
            let b = current::build_command_dry_run_response(
                JsonRpcId::Number(1),
                warm.clone(),
                &state.documents,
            );
            assert_eq!(a, b);
        }
        for params in &params {
            for _ in 0..5 {
                let (a, x) = measured(|| {
                    original::build_command_dry_run_response(
                        JsonRpcId::String("日本😀".into()),
                        params.clone(),
                        &state,
                    )
                });
                let (b, y) = measured(|| {
                    current::build_command_dry_run_response(
                        JsonRpcId::String("日本😀".into()),
                        params.clone(),
                        &state.documents,
                    )
                });
                let a = serde_json::to_value(a).unwrap();
                let b = serde_json::to_value(b).unwrap();

                assert_eq!(b, a);
                assert_eq!(x, y, "source={source:?} params={params:?}");
                assert_eq!(
                    serde_json::to_vec(&b).unwrap(),
                    serde_json::to_vec(&a).unwrap()
                );
            }
            cases += 1;
        }
    }
    println!("dry-run {cases}構成・各5回Valuebytesalloc一致");
}
#[test]
fn public_dry_run_match_original_and_preserve_document_versions() {
    let params = parameters();
    let mut cases = 0;
    for source in [
        "fn main() = 1\n",
        "// 日本😀\r\nfn main()=1   \r\n",
        "fn broken( =\n",
    ] {
        let state = state(source);
        let mut input = vec![];
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///workspace/hover.reml","languageId":"reml","version":7,"text":source}}})).unwrap()).unwrap();
        for (i, p) in params.iter().enumerate() {
            let mut request = json!({"jsonrpc":"2.0","id":i as i64,"method":"reml/commandDryRun"});
            if let Some(p) = p {
                request["params"] = p.clone();
            }
            write_lsp_frame(&mut input, &serde_json::to_vec(&request).unwrap()).unwrap();
        }
        write_lsp_frame(&mut input, br#"{"jsonrpc":"2.0","method":"exit"}"#).unwrap();
        let mut output = vec![];
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(public.documents(), &state.documents);
        let mut reader = Cursor::new(output);
        let mut found = 0;
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let actual: Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(i) = actual["id"].as_u64() {
                let expected = original::build_command_dry_run_response(
                    JsonRpcId::Number(i as i64),
                    params[i as usize].clone().filter(|v| !v.is_null()),
                    &state,
                );
                let expected = serde_json::to_value(expected).unwrap();

                assert_eq!(actual, expected);
                found += 1;
            }
        }
        assert_eq!(found, params.len());
        cases += found;
    }
    println!("公開dry-run {cases}応答・文書/版保持");
}
#[test]
fn dry_run_accepts_formatting_and_rejects_retired_proof_commands() {
    let state = state("fn main() = 1\n");
    let p = json!({"command":COMMAND_FORMAT_DOCUMENT,"arguments":[{"uri":"file:///missing.reml"}]});
    let v = serde_json::to_value(current::build_command_dry_run_response(
        JsonRpcId::Number(7),
        Some(p),
        &state.documents,
    ))
    .unwrap();
    assert_eq!(
        v["result"],
        json!({"protocol":COMMAND_DRY_RUN_PROTOCOL,"command":COMMAND_FORMAT_DOCUMENT,"affectedFiles":["file:///missing.reml"],"previewEdits":[],"sideEffectClass":"workspace-edit","rollbackable":true,"applyRequiresConfirmation":false})
    );
    for command in [
        COMMAND_VERIFY_GUARANTEE,
        COMMAND_REFRESH_PROOF,
        COMMAND_SHOW_COUNTEREXAMPLE,
        COMMAND_SHOW_PROOF_DEPENDENCIES,
    ] {
        let params = json!({"command":command,"arguments":[{"uri":"file:///missing.reml"}]});
        let response = serde_json::to_value(current::build_command_dry_run_response(
            JsonRpcId::Number(8),
            Some(params),
            &state.documents,
        ))
        .unwrap();
        assert_eq!(response["error"]["code"], JSONRPC_INVALID_PARAMS);
        assert!(response.get("result").is_none());
        assert_eq!(
            response["error"]["data"]["supportedCommands"],
            json!([
                COMMAND_FORMAT_DOCUMENT,
                COMMAND_REFRESH_DIAGNOSTICS,
                COMMAND_RUN_TEST,
                COMMAND_DEBUG_TEST
            ])
        );
    }
}
