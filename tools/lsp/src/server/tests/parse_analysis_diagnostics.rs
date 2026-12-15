//! Regression tests for parse analysis and diagnostics.
use super::*;

#[test]
fn grammar_analysis_lsp_projection_preserves_report_identity_and_source() {
    let plan: ParserPlan = serde_json::from_str(include_str!(
        "../../../../../compiler/frontend/tests/fixtures/parse/ph5-analysis-warning-plan.json"
    ))
    .unwrap();
    let report = analyze_grammar(&plan, AnalysisLimits::default()).unwrap();
    let projection = grammar_analysis_lsp_projection(&report);
    assert_eq!(projection["report"]["schema"], report.schema);
    let diagnostic = projection["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["code"] == "parse.analysis.nullable_repeat")
        .unwrap();
    let finding = report
        .findings
        .iter()
        .find(|finding| finding.code == "parse.analysis.nullable_repeat")
        .unwrap();
    assert_eq!(diagnostic["ruleId"], finding.rule_id);
    assert_eq!(diagnostic["severity"], json!(finding.severity));
    assert_eq!(diagnostic["source"], json!(finding.source));
    assert!(projection["codeActions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|action| action["data"]["ruleId"] == finding.rule_id));
}

#[test]
fn stdio_parse_analyze_method_returns_the_same_schema() {
    let plan: Value = serde_json::from_str(include_str!(
        "../../../../../compiler/frontend/tests/fixtures/parse/ph5-analysis-warning-plan.json"
    ))
    .unwrap();
    let request = json!({
        "jsonrpc":"2.0",
        "id":51,
        "method":"reml/parseAnalyze",
        "params":{"plan":plan,"limits":{"max_findings":64}}
    });
    let mut input = Vec::new();
    write_lsp_frame(&mut input, request.to_string().as_bytes()).unwrap();
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let frame = read_lsp_frame(&mut Cursor::new(output)).unwrap().unwrap();
    let response: Value = serde_json::from_slice(&frame).unwrap();
    assert_eq!(
        response["result"]["report"]["schema"],
        "reml.std-parse-grammar-analysis/1"
    );
    assert!(response["result"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|diagnostic| diagnostic["code"] == "parse.analysis.nullable_repeat"));
}

#[test]
fn stdio_server_publishes_parser_diagnostics_on_did_open() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/broken.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn broken( ="
                }
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let notification = read_lsp_frame(&mut out_reader)
        .expect("notification should be readable")
        .expect("notification should exist");
    let payload: Value =
        serde_json::from_slice(&notification).expect("notification should be valid json");
    let diagnostics = payload
        .get("params")
        .and_then(|v| v.get("diagnostics"))
        .and_then(Value::as_array)
        .expect("publishDiagnostics must include diagnostics array");
    assert!(!diagnostics.is_empty());
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_hover_from_diagnostics() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/hover.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn broken( ="
                }
            }
        }"#;
    let hover = br#"{
            "jsonrpc":"2.0",
            "id":7,
            "method":"textDocument/hover",
            "params":{
                "textDocument":{"uri":"file:///workspace/hover.reml"},
                "position":{"line":0,"character":0}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, hover).expect("hover frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let hover_response = read_lsp_frame(&mut out_reader)
        .expect("hover response should be readable")
        .expect("hover response should exist");
    let hover_json: Value =
        serde_json::from_slice(&hover_response).expect("hover response must be valid json");
    assert_eq!(hover_json.get("id"), Some(&json!(7)));
    assert!(
        hover_json
            .get("result")
            .and_then(|result| result.get("contents"))
            .is_some(),
        "hover must include contents"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}
