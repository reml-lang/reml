//! Converts DSL diagnostic metadata to JSON.
//!
//! Maps diagnostics from an embedded DSL into the caller's diagnostic extensions
//! and audit metadata.

use crate::parse::{embedded::EmbeddedDslGraph, InputPosition, Span};
use crate::prelude::ensure::GuardDiagnostic;
use serde_json::{Map, Value};

/// Converts an input position to JSON for diagnostic extensions.
fn position_to_json(position: InputPosition) -> Value {
    let mut obj = Map::new();
    obj.insert("byte".into(), Value::from(position.byte as u64));
    obj.insert("line".into(), Value::from(position.line as u64));
    obj.insert("column".into(), Value::from(position.column as u64));
    Value::Object(obj)
}

/// Converts an input range to JSON for diagnostic extensions.
fn span_to_json(span: Span) -> Value {
    let mut obj = Map::new();
    obj.insert("start".into(), position_to_json(span.start));
    obj.insert("end".into(), position_to_json(span.end));
    Value::Object(obj)
}

/// Attaches DSL diagnostic metadata to a [`GuardDiagnostic`].
///
/// Adds `"source_dsl"` and `"dsl"` to the extensions
/// and audit keys such as `"dsl.id"` to the audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::apply_dsl_metadata;
/// use reml_runtime::parse::{InputPosition, Span};
/// use reml_runtime::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
/// use serde_json::Map;
///
/// let mut diagnostic = GuardDiagnostic {
///     code: "diagnostics.sample",
///     domain: "runtime",
///     severity: DiagnosticSeverity::Warning,
///     message: "sample".to_string(),
///     notes: Vec::new(),
///     extensions: Map::new(),
///     audit_metadata: Map::new(),
/// };
/// let span = Span::new(
///     InputPosition {
///         byte: 0,
///         line: 1,
///         column: 1,
///     },
///     InputPosition {
///         byte: 1,
///         line: 1,
///         column: 2,
///     },
/// );
/// let graph = reml_runtime::parse::embedded::EmbeddedDslGraph::from_parent_path(&[], "dsl-core");
/// apply_dsl_metadata(&mut diagnostic, "dsl-core", None, &graph, span);
/// assert!(diagnostic.extensions.contains_key("dsl"));
/// ```
///
/// # Notes
///
/// - Adds metadata through a mutable borrow of `diagnostic`.
/// - Borrows `dsl_id`, `parent_id`, and `span` for the duration of the call.
/// - Calls that update the same [`GuardDiagnostic`] require exclusive access.
///
///
/// See [`Span`] and [`InputPosition`].
fn graph_to_json(graph: &EmbeddedDslGraph) -> Value {
    let mut obj = Map::new();
    obj.insert("root_id".into(), Value::String(graph.root_id.clone()));
    obj.insert(
        "path".into(),
        Value::Array(graph.path.iter().cloned().map(Value::String).collect()),
    );
    obj.insert("depth".into(), Value::from(graph.depth as u64));
    obj.insert(
        "edges".into(),
        Value::Array(
            graph
                .edges
                .iter()
                .map(|edge| {
                    let mut edge_obj = Map::new();
                    edge_obj.insert("parent_id".into(), Value::String(edge.parent_id.clone()));
                    edge_obj.insert("child_id".into(), Value::String(edge.child_id.clone()));
                    Value::Object(edge_obj)
                })
                .collect(),
        ),
    );
    Value::Object(obj)
}

pub fn apply_dsl_metadata(
    diagnostic: &mut GuardDiagnostic,
    dsl_id: &str,
    parent_id: Option<&str>,
    graph: &EmbeddedDslGraph,
    span: Span,
) {
    let span_payload = span_to_json(span);
    diagnostic
        .extensions
        .insert("source_dsl".into(), Value::String(dsl_id.to_string()));
    let mut dsl_extension = Map::new();
    dsl_extension.insert("id".into(), Value::String(dsl_id.to_string()));
    dsl_extension.insert(
        "parent_id".into(),
        parent_id
            .map(|value| Value::String(value.to_string()))
            .unwrap_or(Value::Null),
    );
    dsl_extension.insert("graph".into(), graph_to_json(graph));
    dsl_extension.insert("embedding_span".into(), span_payload.clone());
    diagnostic
        .extensions
        .insert("dsl".into(), Value::Object(dsl_extension));

    diagnostic
        .audit_metadata
        .insert("dsl.id".into(), Value::String(dsl_id.to_string()));
    if let Some(parent_id) = parent_id {
        diagnostic
            .audit_metadata
            .insert("dsl.parent_id".into(), Value::String(parent_id.to_string()));
    }
    diagnostic.audit_metadata.insert(
        "dsl.graph.root_id".into(),
        Value::String(graph.root_id.clone()),
    );
    diagnostic.audit_metadata.insert(
        "dsl.graph.path".into(),
        Value::Array(graph.path.iter().cloned().map(Value::String).collect()),
    );
    diagnostic
        .audit_metadata
        .insert("dsl.graph.depth".into(), Value::from(graph.depth as u64));
    diagnostic.audit_metadata.insert(
        "dsl.graph.edges".into(),
        Value::Array(
            graph
                .edges
                .iter()
                .map(|edge| {
                    let mut edge_obj = Map::new();
                    edge_obj.insert("parent_id".into(), Value::String(edge.parent_id.clone()));
                    edge_obj.insert("child_id".into(), Value::String(edge.child_id.clone()));
                    Value::Object(edge_obj)
                })
                .collect(),
        ),
    );
    diagnostic
        .audit_metadata
        .insert("dsl.embedding.span".into(), span_payload);
}
