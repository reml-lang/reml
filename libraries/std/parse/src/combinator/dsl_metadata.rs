//! Projects existing DSL diagnostic metadata when metrics are disabled.
//! Builds the temporary span separately and borrows the extension and audit maps for their respective updates.
use super::{EmbeddedDslGraph, GuardDiagnostic, InputPosition, Span};
use serde_json::{json, Map, Value};

/// Attaches DSL metadata to a diagnostic when metrics are disabled.
pub(super) fn apply_dsl_metadata(
    diagnostic: &mut GuardDiagnostic,
    dsl_id: &str,
    parent_id: Option<&str>,
    graph: &EmbeddedDslGraph,
    span: Span,
) {
    let span_payload = embedding_span(span);
    append_extensions(
        &mut diagnostic.extensions,
        dsl_id,
        parent_id,
        graph,
        &span_payload,
    );
    append_audit_metadata(
        &mut diagnostic.audit_metadata,
        dsl_id,
        parent_id,
        graph,
        span_payload,
    );
}

fn position_value(position: InputPosition) -> Value {
    let mut obj = Map::new();
    obj.insert("byte".into(), Value::from(position.byte as u64));
    obj.insert("line".into(), Value::from(position.line as u64));
    obj.insert("column".into(), Value::from(position.column as u64));
    Value::Object(obj)
}

fn embedding_span(span: Span) -> Value {
    let mut span_obj = Map::new();
    let start_obj = position_value(span.start);
    let end_obj = position_value(span.end);
    span_obj.insert("start".into(), start_obj);
    span_obj.insert("end".into(), end_obj);
    Value::Object(span_obj)
}

fn append_extensions(
    extensions: &mut Map<String, Value>,
    dsl_id: &str,
    parent_id: Option<&str>,
    graph: &EmbeddedDslGraph,
    span_payload: &Value,
) {
    extensions.insert("source_dsl".into(), Value::String(dsl_id.to_string()));
    let mut dsl_extension = Map::new();
    dsl_extension.insert("id".into(), Value::String(dsl_id.to_string()));
    dsl_extension.insert(
        "parent_id".into(),
        parent_id
            .map(|value| Value::String(value.to_string()))
            .unwrap_or(Value::Null),
    );
    dsl_extension.insert(
        "graph".into(),
        json!({
            "root_id": graph.root_id,
            "path": graph.path,
            "depth": graph.depth,
            "edges": graph.edges.iter().map(|edge| json!({
                "parent_id": edge.parent_id,
                "child_id": edge.child_id,
            })).collect::<Vec<_>>(),
        }),
    );
    dsl_extension.insert("embedding_span".into(), span_payload.clone());
    extensions.insert("dsl".into(), Value::Object(dsl_extension));
}

fn append_audit_metadata(
    audit_metadata: &mut Map<String, Value>,
    dsl_id: &str,
    parent_id: Option<&str>,
    graph: &EmbeddedDslGraph,
    span_payload: Value,
) {
    audit_metadata.insert("dsl.id".into(), Value::String(dsl_id.to_string()));
    if let Some(parent_id) = parent_id {
        audit_metadata.insert("dsl.parent_id".into(), Value::String(parent_id.to_string()));
    }
    audit_metadata.insert(
        "dsl.graph.root_id".into(),
        Value::String(graph.root_id.clone()),
    );
    audit_metadata.insert(
        "dsl.graph.path".into(),
        Value::Array(graph.path.iter().cloned().map(Value::String).collect()),
    );
    audit_metadata.insert("dsl.graph.depth".into(), Value::from(graph.depth as u64));
    audit_metadata.insert(
        "dsl.graph.edges".into(),
        Value::Array(
            graph
                .edges
                .iter()
                .map(|edge| {
                    json!({
                        "parent_id": edge.parent_id,
                        "child_id": edge.child_id,
                    })
                })
                .collect(),
        ),
    );
    audit_metadata.insert("dsl.embedding.span".into(), span_payload);
}

#[cfg(test)]
#[path = "dsl_metadata_tests.rs"]
mod tests;
