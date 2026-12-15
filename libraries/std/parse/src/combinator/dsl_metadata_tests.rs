//! Compares DSL metadata projection against the original implementation when metrics are disabled.
use super::super::{DiagnosticNote, DiagnosticSeverity};
use super::*;

/// Attaches DSL metadata to a diagnostic when metrics are disabled.
fn before_apply_dsl_metadata(
    diagnostic: &mut GuardDiagnostic,
    dsl_id: &str,
    parent_id: Option<&str>,
    graph: &EmbeddedDslGraph,
    span: Span,
) {
    let mut span_obj = Map::new();
    let mut start_obj = Map::new();
    start_obj.insert("byte".into(), Value::from(span.start.byte as u64));
    start_obj.insert("line".into(), Value::from(span.start.line as u64));
    start_obj.insert("column".into(), Value::from(span.start.column as u64));
    let mut end_obj = Map::new();
    end_obj.insert("byte".into(), Value::from(span.end.byte as u64));
    end_obj.insert("line".into(), Value::from(span.end.line as u64));
    end_obj.insert("column".into(), Value::from(span.end.column as u64));
    span_obj.insert("start".into(), Value::Object(start_obj));
    span_obj.insert("end".into(), Value::Object(end_obj));
    let span_payload = Value::Object(span_obj);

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
                    json!({
                        "parent_id": edge.parent_id,
                        "child_id": edge.child_id,
                    })
                })
                .collect(),
        ),
    );
    diagnostic
        .audit_metadata
        .insert("dsl.embedding.span".into(), span_payload);
}

#[test]
fn dsl_metadata_matches_legacy_graph_span_and_extension_overwrite_rules() {
    let mut cases = 0;
    for path in [
        vec![],
        vec!["parent".into()],
        vec!["root".into(), "parent".into()],
    ] {
        let graph = EmbeddedDslGraph::from_parent_path(&path, "child");
        for parent in [None, Some("parent")] {
            for existing in 0..3 {
                for nonempty in [false, true] {
                    let start = InputPosition {
                        byte: 7,
                        line: 2,
                        column: 3,
                    };
                    let end = if nonempty {
                        InputPosition {
                            byte: 12,
                            line: 3,
                            column: 1,
                        }
                    } else {
                        start
                    };
                    let span = Span::new(start, end);
                    let mut diagnostic = GuardDiagnostic {
                        code: "fixture.code",
                        domain: "fixture.domain",
                        severity: DiagnosticSeverity::Error,
                        message: "保持message".into(),
                        notes: vec![DiagnosticNote::plain("保持note")],
                        extensions: Map::new(),
                        audit_metadata: Map::new(),
                    };
                    diagnostic
                        .extensions
                        .insert("fixture.keep".into(), json!(17));
                    diagnostic
                        .audit_metadata
                        .insert("fixture.keep".into(), json!(18));
                    for key in [
                        "dsl.id",
                        "dsl.parent_id",
                        "dsl.graph.root_id",
                        "dsl.graph.path",
                        "dsl.graph.depth",
                        "dsl.graph.edges",
                        "dsl.embedding.span",
                    ] {
                        diagnostic
                            .audit_metadata
                            .insert(key.into(), json!("collision"));
                    }
                    if existing == 1 {
                        diagnostic.extensions.insert("dsl".into(), json!("scalar"));
                    }
                    if existing == 2 {
                        diagnostic
                            .extensions
                            .insert("dsl".into(), json!({"custom":"discard", "id":"collision"}));
                    }
                    let mut old = diagnostic.clone();
                    before_apply_dsl_metadata(&mut old, "child", parent, &graph, span.clone());
                    apply_dsl_metadata(&mut diagnostic, "child", parent, &graph, span);
                    assert_eq!(diagnostic.code, old.code);
                    assert_eq!(diagnostic.domain, old.domain);
                    assert_eq!(diagnostic.message, old.message);
                    assert_eq!(
                        diagnostic
                            .notes
                            .iter()
                            .map(|n| &n.message)
                            .collect::<Vec<_>>(),
                        old.notes.iter().map(|n| &n.message).collect::<Vec<_>>()
                    );
                    assert_eq!(diagnostic.extensions, old.extensions);
                    assert_eq!(diagnostic.audit_metadata, old.audit_metadata);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 36);
}
