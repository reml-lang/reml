//! Compares command arguments and responses with the reference implementation and public standard I/O.
use super::*;
const COMMAND_FORMAT_DOCUMENT: &str = "reml.formatDocument";
const COMMAND_REFRESH_DIAGNOSTICS: &str = "reml.refreshDiagnostics";
const COMMAND_RUN_TEST: &str = "reml.runTest";
const COMMAND_DEBUG_TEST: &str = "reml.debugTest";
const JSONRPC_INVALID_PARAMS: i64 = -32602;
use super::execute_command as current;
#[path = "original.rs"]
mod original;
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
        "reml.verifyGuarantee",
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
fn command_values_bytes_and_allocations_match_original() {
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
            let a = original::build_execute_command_response(
                JsonRpcId::Number(1),
                warm.clone(),
                &state,
            );
            let b = current::build_execute_command_response(
                JsonRpcId::Number(1),
                warm.clone(),
                &state.documents,
            );
            assert_eq!(a, b);
        }
        for params in &params {
            for _ in 0..5 {
                let (a, x) = measured(|| {
                    original::build_execute_command_response(
                        JsonRpcId::String("日本😀".into()),
                        params.clone(),
                        &state,
                    )
                });
                let (b, y) = measured(|| {
                    current::build_execute_command_response(
                        JsonRpcId::String("日本😀".into()),
                        params.clone(),
                        &state.documents,
                    )
                });
                let mut a = serde_json::to_value(a).unwrap();
                let mut b = serde_json::to_value(b).unwrap();
                normalize_response(&mut a);
                normalize_response(&mut b);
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
    println!("command {cases}構成・各5回Valuebytesalloc一致");
}
#[test]
fn command_argument_shapes_preserve_priority_and_empty_values() {
    for arguments in [
        None,
        Some(vec![]),
        Some(vec![Value::Null]),
        Some(vec![json!("")]),
        Some(vec![json!("日本😀")]),
        Some(vec![json!({"textDocument":{"uri":"first"},"uri":"second"})]),
        Some(vec![json!({"textDocument":{"uri":7},"uri":"second"})]),
        Some(vec![json!({"uri":"u","testId":"t"})]),
        Some(vec![json!({"uri":"","testId":"t"})]),
    ] {
        let (a, x) = measured(|| original::execute_command_document_uri(arguments.as_deref()));
        let (b, y) = measured(|| current::execute_command_document_uri(arguments.as_deref()));
        assert_eq!(b, a);
        assert_eq!(x, y);
        // The full response comparison exercises the private production handler for test arguments.
        let (expected, x) =
            measured(|| original::execute_test_command_arguments(arguments.as_deref()));
        let (actual, y) =
            measured(|| current::execute_test_command_arguments(arguments.as_deref()));
        assert_eq!(actual, expected);
        assert_eq!(x, y);
        if let Some((uri, id)) = expected {
            assert!(!uri.is_empty() && !id.is_empty());
        }
    }
    let p = vec![json!({"textDocument":{"uri":"first"},"uri":"second"})];
    assert_eq!(
        current::execute_command_document_uri(Some(&p)),
        Some("first".into())
    );
    let state = state("fn main() = 1\n");
    let response = current::build_execute_command_response(
        JsonRpcId::Number(1),
        Some(
            json!({"command":COMMAND_DEBUG_TEST,"arguments":[{"uri":"file:///missing.reml","testId":"日本😀"}]}),
        ),
        &state.documents,
    );
    let v = serde_json::to_value(response).unwrap();
    assert_eq!(
        v["result"]["arguments"],
        json!([
            "test",
            "--id",
            "日本😀",
            "--report",
            "json",
            "--profile",
            "debug",
            "file:///missing.reml"
        ])
    );
}
#[test]
fn public_commands_match_original_and_preserve_document_versions() {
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
            let mut request =
                json!({"jsonrpc":"2.0","id":i as i64,"method":"workspace/executeCommand"});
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
            let mut actual: Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(i) = actual["id"].as_u64() {
                let expected = original::build_execute_command_response(
                    JsonRpcId::Number(i as i64),
                    params[i as usize].clone().filter(|v| !v.is_null()),
                    &state,
                );
                let mut expected = serde_json::to_value(expected).unwrap();
                normalize_response(&mut actual);
                normalize_response(&mut expected);
                assert_eq!(actual, expected);
                found += 1;
            }
        }
        assert_eq!(found, params.len());
        cases += found;
    }
    println!("公開command {cases}応答・文書/版保持");
}

#[test]
fn allocation_investigation_existing_formatter_controls() {
    let source = "fn main() = 1\n";
    let state = state(source);
    let params = Some(
        json!({"command":COMMAND_FORMAT_DOCUMENT,"arguments":["file:///workspace/hover.reml"]}),
    );
    for label in ["old-old", "new-new", "formatter-formatter"] {
        for iteration in 0..5 {
            let measure = || match label {
                "old-old" => {
                    let (v, c) = measured(|| {
                        original::build_execute_command_response(
                            JsonRpcId::Number(1),
                            params.clone(),
                            &state,
                        )
                    });
                    (serde_json::to_value(v).unwrap(), c)
                }
                "new-new" => {
                    let (v, c) = measured(|| {
                        current::build_execute_command_response(
                            JsonRpcId::Number(1),
                            params.clone(),
                            &state.documents,
                        )
                    });
                    (serde_json::to_value(v).unwrap(), c)
                }
                _ => {
                    let (v, c) = measured(|| source_format::format_document_text(source));
                    (json!(v), c)
                }
            };
            let (a, x) = measure();
            let (b, y) = measure();
            assert_eq!(a, b);
            println!(
                "allocation-control {label} {iteration}: {x:?} {y:?} equal={}",
                x == y
            );
        }
    }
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
fn normalize_response(value: &mut Value) {
    normalize_clock(value);
    if let Some(diagnostics) = value
        .pointer_mut("/result/diagnostics")
        .and_then(Value::as_array_mut)
    {
        for diagnostic in diagnostics {
            normalize_parser_id(diagnostic);
        }
    }
}
