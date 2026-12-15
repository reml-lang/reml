//! PH3 fixture-red probe.
//!
//! Records that v1 lacked sliding reclamation and early completion before v2.
//! A dedicated verifier checks this expected failure without failing the ordinary test suite.
//! The verifier requires `observed_red=true`.

use reml_parse_plan::stream::{StreamOutcome, StreamSession, StreamingConfig};
use reml_parse_plan::{
    ExecutionLimits, NodeId, ParserPlan, PlanNode, RejectCallbacks, VerifyLimits,
    PLAN_FORMAT_VERSION,
};
use std::collections::BTreeMap;

fn literal_plan(text: &str) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: vec![PlanNode::Literal { text: text.into() }],
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}

fn main() {
    let plan = literal_plan("ok");
    let verify = VerifyLimits::default();
    let limits = ExecutionLimits::default();
    let config = StreamingConfig {
        max_retained_bytes: 8 * 1024,
        max_chunk_bytes: 1024,
        max_backtrack_bytes: 8 * 1024,
        max_token_bytes: 8 * 1024,
        max_diagnostics: 16,
    };

    let mut bounded = StreamSession::new(&plan, &verify, &limits, config).expect("valid v1 config");
    let chunk = [b'x'; 1024];
    let mut failed_after = None;
    for feed_index in 1..=9 {
        if matches!(
            bounded.feed(&chunk).expect("open v1 feed"),
            StreamOutcome::Failed { .. }
        ) {
            failed_after = Some(feed_index * chunk.len());
            break;
        }
    }

    let mut early = StreamSession::new(&plan, &verify, &limits, config).expect("valid v1 config");
    let early_outcome = early.feed(b"okREST").expect("open v1 feed");
    let early_returns_need_more = matches!(early_outcome, StreamOutcome::NeedMore { .. });
    let mut host = RejectCallbacks;
    let finish_consumes_suffix_as_input = match early.finish(&mut host).expect("finish v1") {
        StreamOutcome::Complete { result, .. } => result.offset < b"okREST".len(),
        _ => false,
    };

    let observed_red = failed_after == Some(9 * 1024)
        && early_returns_need_more
        && finish_consumes_suffix_as_input;
    println!(
        "{{\"schema\":\"reml.std.parse.ph3-stream-v2-red/1\",\"v1_failed_after_bytes\":{},\"v1_early_returns_need_more\":{},\"v1_finish_has_no_rest_outcome\":{},\"feeder_error_api\":false,\"reclaim_metrics\":false,\"observed_red\":{}}}",
        failed_after.unwrap_or_default(),
        early_returns_need_more,
        finish_consumes_suffix_as_input,
        observed_red
    );

    if !observed_red {
        std::process::exit(1);
    }
}
