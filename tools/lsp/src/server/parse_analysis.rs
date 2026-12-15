//! Decodes parse analysis requests and turns analysis results into diagnostics and actions.
use super::JSONRPC_INVALID_PARAMS;
use crate::lsp::protocol::{JsonRpcError, JsonRpcResponse};
use reml_parse_plan::{
    analysis::{analyze_grammar, AnalysisFinding, AnalysisLimits, GrammarAnalysisReport},
    ParserPlan,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ParseAnalyzeParams {
    plan: ParserPlan,
    #[serde(default)]
    limits: AnalysisLimits,
}

pub(super) fn build_parse_analyze_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return grammar_analysis_error(id, "parse.analysis.lsp.params_required");
    };
    let Ok(params) = serde_json::from_value::<ParseAnalyzeParams>(params) else {
        return grammar_analysis_error(id, "parse.analysis.lsp.params_invalid");
    };
    match analyze_grammar(&params.plan, params.limits) {
        Ok(report) => JsonRpcResponse::success(id, grammar_analysis_lsp_projection(&report)),
        Err(error) => grammar_analysis_error(id, error.code),
    }
}

fn grammar_analysis_error(
    id: crate::lsp::protocol::JsonRpcId,
    analysis_code: &str,
) -> JsonRpcResponse {
    JsonRpcResponse::failure(
        id,
        JsonRpcError::new(
            JSONRPC_INVALID_PARAMS,
            "Grammar analysis failed",
            Some(json!({ "analysisCode": analysis_code })),
        ),
    )
}

pub(super) fn grammar_analysis_lsp_projection(report: &GrammarAnalysisReport) -> Value {
    let diagnostics = report
        .findings
        .iter()
        .map(grammar_finding_diagnostic)
        .collect::<Vec<_>>();
    let code_actions = report
        .findings
        .iter()
        .filter_map(grammar_finding_code_action)
        .collect::<Vec<_>>();
    json!({
        "report": report,
        "diagnostics": diagnostics,
        "codeActions": code_actions,
    })
}

fn grammar_finding_diagnostic(finding: &AnalysisFinding) -> Value {
    json!({
        "code": finding.code,
        "severity": finding.severity,
        "ruleId": finding.rule_id,
        "nodeId": finding.node_id.0,
        "source": finding.source,
        "relatedRuleIds": finding.related_rule_ids,
        "detail": finding.detail,
    })
}

fn grammar_finding_code_action(finding: &AnalysisFinding) -> Option<Value> {
    let title = match finding.code.as_str() {
        "parse.analysis.nullable_repeat" => "Make the repeated parser consume input",
        "parse.analysis.invalid_cycle" => "Break the parser rule cycle",
        "parse.analysis.duplicate_alternative" => "Remove the duplicate alternative",
        "parse.analysis.first_overlap" => "Disambiguate ordered alternatives",
        "parse.analysis.common_prefix" => "Factor the common prefix or insert cut",
        "parse.analysis.attempt_hotspot" => "Narrow the attempt scope or insert cut",
        _ => return None,
    };
    Some(json!({
        "title": title,
        "kind": "quickfix.reml.parse.analysis",
        "data": {
            "code": finding.code,
            "ruleId": finding.rule_id,
            "nodeId": finding.node_id.0,
            "source": finding.source,
        }
    }))
}
