//! Compares the three reference parse analysis routines with the production handler and public standard I/O.
use super::*;
use reml_parse_plan::{
    analysis::{analyze_grammar, AnalysisLimits, AnalysisSeverity},
    ParserPlan,
};
#[path = "../../src/server/parse_analysis.rs"]
mod current;
#[path = "original.rs"]
mod original;
const PLAN: &str = include_str!("../../../../compiler/frontend/tests/fixtures/parse/ph5-analysis-warning-plan.json");
#[test]
fn findings_report_identity_source_action_order_bytes_and_allocations_match_original() {
    let plan: ParserPlan = serde_json::from_str(PLAN).unwrap();
    let base = analyze_grammar(&plan, AnalysisLimits::default()).unwrap();
    let mut cases = 0;
    for code in [
        "parse.analysis.nullable_repeat",
        "parse.analysis.invalid_cycle",
        "parse.analysis.duplicate_alternative",
        "parse.analysis.first_overlap",
        "parse.analysis.common_prefix",
        "parse.analysis.attempt_hotspot",
        "unknown",
        "",
    ] {
        for severity in [
            AnalysisSeverity::Error,
            AnalysisSeverity::Warning,
            AnalysisSeverity::PerformanceWarning,
            AnalysisSeverity::Information,
        ] {
            for source in [false, true] {
                let mut report = base.clone();
                let mut f = report.findings.first().expect("実finding").clone();
                f.code = code.into();
                f.severity = severity;
                f.rule_id = "日本😀".into();
                f.detail = "detail\r\n".into();
                f.related_rule_ids = vec!["first".into(), "second".into()];
                if !source {
                    f.source = None;
                }
                report.findings = vec![f.clone(), f];
                for _ in 0..5 {
                    let (a, x) = measured(|| original::grammar_analysis_lsp_projection(&report));
                    let (b, y) = measured(|| current::grammar_analysis_lsp_projection(&report));
                    assert_eq!(b, a);
                    assert_eq!(x, y);
                    assert_eq!(
                        serde_json::to_vec(&b).unwrap(),
                        serde_json::to_vec(&a).unwrap()
                    );
                    assert_eq!(b["report"], serde_json::to_value(&report).unwrap());
                    assert_eq!(b["diagnostics"].as_array().unwrap().len(), 2);
                    let expected = usize::from(code.starts_with("parse.analysis.")) * 2;
                    assert_eq!(b["codeActions"].as_array().unwrap().len(), expected);
                }
                cases += 1;
            }
        }
    }
    let mut empty = base;
    empty.findings.clear();
    assert_eq!(
        current::grammar_analysis_lsp_projection(&empty),
        original::grammar_analysis_lsp_projection(&empty)
    );
    println!(
        "finding code/severity/source/順・report identity {cases}構成各5回Valuebytesalloc一致"
    );
}
fn parameters() -> Vec<Option<Value>> {
    let plan: Value = serde_json::from_str(PLAN).unwrap();
    let mut p = vec![
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"plan":null})),
        Some(json!({"plan":plan})),
        Some(json!({"plan":plan,"limits":null})),
        Some(json!({"plan":plan,"limits":{"max_nodes":"wrong"}})),
    ];
    for limits in [
        json!({}),
        json!({"max_nodes":0}),
        json!({"max_edges":0}),
        json!({"max_first_atoms":0}),
        json!({"max_findings":0}),
        json!({"max_cycle_path":0}),
        json!({"max_findings":1}),
        json!({"max_findings":64}),
    ] {
        p.push(Some(json!({"plan":plan,"limits":limits})));
    }
    let mut invalid = plan.clone();
    invalid["schema"] = json!("unknown");
    p.push(Some(json!({"plan":invalid})));
    let mut invalid = plan;
    invalid["nodes"] = json!([]);
    p.push(Some(json!({"plan":invalid})));
    p
}
#[test]
fn analysis_parameters_validation_limits_errors_bytes_and_allocations_match_original() {
    let params = parameters();
    for params in &params {
        for _ in 0..5 {
            let (a, x) = measured(|| {
                original::build_parse_analyze_response(
                    JsonRpcId::String("日本😀".into()),
                    params.clone(),
                )
            });
            let (b, y) = measured(|| {
                current::build_parse_analyze_response(
                    JsonRpcId::String("日本😀".into()),
                    params.clone(),
                )
            });
            assert_eq!(b, a);
            assert_eq!(x, y);
            assert_eq!(
                serde_json::to_vec(&b).unwrap(),
                serde_json::to_vec(&a).unwrap()
            );
        }
    }
    let (a, x) = measured(|| {
        original::grammar_analysis_error(JsonRpcId::Number(3), "parse.analysis.lsp.params_required")
    });
    let (b, y) = measured(|| current::build_parse_analyze_response(JsonRpcId::Number(3), None));
    assert_eq!(a, b);
    assert_eq!(x, y);
    let missing = serde_json::to_value(current::build_parse_analyze_response(
        JsonRpcId::Number(3),
        None,
    ))
    .unwrap();
    assert_eq!(missing["error"]["code"], -32602);
    assert_eq!(
        missing["error"]["data"]["analysisCode"],
        "parse.analysis.lsp.params_required"
    );
    let invalid = serde_json::to_value(current::build_parse_analyze_response(
        JsonRpcId::Number(3),
        Some(Value::Null),
    ))
    .unwrap();
    assert_eq!(
        invalid["error"]["data"]["analysisCode"],
        "parse.analysis.lsp.params_invalid"
    );
    println!(
        "parse analysis入力/limits/shape/拒否 {}構成各5回Valuebytesalloc一致",
        params.len()
    );
}
#[test]
fn public_analysis_matches_original_without_document_state_change() {
    let params = parameters();
    let mut input = vec![];
    let mut expected = vec![];
    for (i, p) in params.iter().enumerate() {
        let mut request = json!({"jsonrpc":"2.0","id":i as i64,"method":"reml/parseAnalyze"});
        if let Some(p) = p {
            request["params"] = p.clone();
        }
        write_lsp_frame(&mut input, &serde_json::to_vec(&request).unwrap()).unwrap();
        expected.push(
            serde_json::to_value(original::build_parse_analyze_response(
                JsonRpcId::Number(i as i64),
                p.clone().filter(|v| !v.is_null()),
            ))
            .unwrap(),
        );
    }
    write_lsp_frame(&mut input, br#"{"jsonrpc":"2.0","method":"exit"}"#).unwrap();
    let mut output = vec![];
    let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    assert_eq!(state.documents(), &DocumentStore::default());
    let mut reader = Cursor::new(output);
    let mut i = 0;
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        let actual: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(actual, expected[i]);
        i += 1;
    }
    assert_eq!(i, params.len());
    assert_eq!(expected[8]["error"]["code"], -32602);
    assert_eq!(
        expected[4]["result"]["report"]["schema"],
        "reml.std-parse-grammar-analysis/1"
    );
    assert!(expected[4]["result"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "parse.analysis.nullable_repeat"));
    println!("公開parse analysis {i}応答/正常report・budget拒否・文書無変更");
}
