//! JSONL filtering retains typed required fields and all original optional projections.
use serde_json::{json, Value};
use std::fs;

pub(in super::super) fn read_test_assertions(
    path: &std::path::Path,
    audit: &[Value],
) -> Vec<Value> {
    if let Some(events) = audit.iter().find_map(|entry| {
        if entry["event"] == reml_execution::mir_run::MIR_TEST_EVENTS_AUDIT {
            entry.get("events")?.as_array()
        } else {
            None
        }
    }) {
        return events.iter().filter_map(to_assertion).collect();
    }
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter_map(|line| to_assertion(&serde_json::from_str(line).ok()?))
        .collect()
}

fn to_assertion(event: &Value) -> Option<Value> {
    Some(json!({
        "id": event.get("case")?.as_str()?,
        "kind": "test",
        "status": event.get("status")?.as_str()?,
        "engine": event.get("engine").and_then(Value::as_str).unwrap_or("unknown"),
        "diagnostic_code": event["diagnostic_code"],
        "actual": event["actual"],
        "expected": event["expected"],
        "span": event["span"],
        "details": event.get("details").cloned().unwrap_or_else(|| json!({})),
    }))
}
