//! Captures parser result snapshots and writes parse-debug and trace files.
use reml_frontend::{
    parser::{ast::Module, ParseResult, ParserTraceEvent},
    streaming::{RuntimeBridgeSignal, StreamFlowMetrics, StreamMetrics},
};
use serde_json::{json, Value};
use std::{fs, path::Path};
pub(super) struct ParseDebugSnapshot<'a> {
    pub(super) runconfig: &'a Value,
    pub(super) input: &'a Path,
    pub(super) diagnostics: &'a Value,
    pub(super) parse_result: &'a Value,
    pub(super) stream_meta: &'a Value,
}
pub(super) fn parse_result_payload(result: &ParseResult<Module>) -> Value {
    serde_json::json!({
        "packrat_stats": result.packrat_stats,
        "packrat_snapshot": result.packrat_snapshot,
        "span_trace": result.span_trace,
        "packrat_cache": result.packrat_cache,
        "recovered": result.recovered,
        "syntax_accepted": result.syntax_accepted(),
        "syntax_cutoff": result.syntax_cutoff(),
        "inserted_delimiters": result.value.as_ref().map_or(&[][..], |module| &module.inserted_delimiters),
        "farthest_error_offset": result.farthest_error_offset,
        "trace_events": result.trace_events,
    })
}

pub(super) fn stream_meta_payload(
    metrics: &StreamMetrics,
    flow_metrics: &StreamFlowMetrics,
    bridge_signal: Option<&RuntimeBridgeSignal>,
    packrat_enabled: bool,
) -> Value {
    serde_json::json!({
        "packrat": metrics.packrat,
        "span_trace": metrics.span_trace,
        "flow": {
            "checkpoints_closed": flow_metrics.checkpoints_closed,
            "await_count": flow_metrics.await_count,
            "resume_count": flow_metrics.resume_count,
            "backpressure_count": flow_metrics.backpressure_count,
        },
        "bridge": bridge_signal.map(|signal| json!(signal)),
        "last_reason": bridge_signal
            .map(|signal| signal.normalized_reason()),
        "packrat_enabled": packrat_enabled,
    })
}

pub(super) fn write_parse_debug(
    path: &Path,
    snapshot: ParseDebugSnapshot<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let parse_debug = json!({
        "parser_run_config": snapshot.runconfig.clone(),
        "input": snapshot.input,
        "diagnostics": snapshot.diagnostics.clone(),
        "parse_result": snapshot.parse_result,
        "stream_meta": snapshot.stream_meta,
    });
    fs::write(path, serde_json::to_string_pretty(&parse_debug)?)?;
    Ok(())
}

pub(super) fn write_parser_trace_file(
    path: &Path,
    events: &[ParserTraceEvent],
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let buffer = render_parser_trace(events);
    fs::write(path, buffer)?;
    Ok(())
}
fn render_parser_trace(events: &[ParserTraceEvent]) -> String {
    let mut buffer = String::from("# Parser Trace Events\n\n");
    buffer.push_str("| # | kind | trace_id | span | label |\n");
    buffer.push_str("|---|------|----------|------|-------|\n");
    for (index, event) in events.iter().enumerate() {
        append_trace_event(&mut buffer, index, event);
    }
    buffer
}

fn append_trace_event(buffer: &mut String, index: usize, event: &ParserTraceEvent) {
    let label = event.label.as_deref().unwrap_or("-");
    let span_label = format!("{}..{}", event.span.start, event.span.end);
    buffer.push_str(&format!(
        "| {} | {} | {} | {} | {} |\n",
        index + 1,
        event.kind.label(),
        event.trace_id,
        span_label,
        label
    ));
}
