use reml_runtime::lsp::LspServer;
use reml_runtime::parse::{
    embedded_dsl, with_embedded, ContextBridge, EmbeddedBoundary, EmbeddedDslSpec, EmbeddedMode,
    ParseError, ParseState, Parser, Reply,
};
use reml_runtime::run_config::RunConfig;

fn tag(expected: &'static str) -> Parser<&'static str> {
    Parser::new(move |state| {
        let input = state.input().clone();
        if input.remaining().starts_with(expected) {
            let rest = input.advance(expected.len());
            Reply::Ok {
                value: expected,
                span: input.span_to(&rest),
                consumed: !expected.is_empty(),
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("tag で不一致", input.position()),
                consumed: false,
                committed: false,
            }
        }
    })
}

fn embedded_spec<T>(parser: Parser<T>) -> EmbeddedDslSpec<T> {
    EmbeddedDslSpec {
        dsl_id: "reml".to_string(),
        boundary: EmbeddedBoundary::new("<", ">"),
        parser,
        lsp: None,
        mode: EmbeddedMode::SequentialOnly,
        context: ContextBridge::Inherit(vec!["scope".to_string(), "type_env".to_string()]),
    }
}

#[test]
fn embedded_dsl_parses_boundary() {
    let parser = embedded_dsl(embedded_spec(tag("abc")));
    let result = reml_runtime::parse::run(&parser, "<abc>", &RunConfig::default());
    let node = result.value.expect("embedded node should be parsed");
    assert_eq!(node.dsl_id, "reml");
    assert_eq!(node.parent_id, None);
    assert_eq!(node.graph.root_id, "reml");
    assert_eq!(node.graph.path, vec!["reml".to_string()]);
    assert_eq!(node.graph.depth, 0);
    assert!(node.graph.edges.is_empty());
    assert!(matches!(node.mode, EmbeddedMode::SequentialOnly));
    assert_eq!(node.boundary.start, "<");
    assert_eq!(node.boundary.end, ">");
    assert_eq!(node.ast, "abc");
    assert!(node.diagnostics.is_empty());
    assert!(!node.has_lsp);
}

#[test]
fn embedded_dsl_missing_end_reports_error() {
    let parser = embedded_dsl(embedded_spec(tag("abc")));
    let result = reml_runtime::parse::run(&parser, "<abc", &RunConfig::default());
    assert!(result.value.is_none());
    let error = result
        .diagnostics
        .first()
        .expect("diagnostic should exist")
        .clone();
    let message = error.message.as_str();
    assert_eq!(message, "埋め込み DSL の終了境界が見つかりません");
    let diagnostic = error.to_guard_diagnostic();
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.id")
            .and_then(serde_json::Value::as_str),
        Some("reml")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.embedding.mode")
            .and_then(serde_json::Value::as_str),
        Some("SequentialOnly")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.embedding.start")
            .and_then(serde_json::Value::as_str),
        Some("<")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.embedding.end")
            .and_then(serde_json::Value::as_str),
        Some(">")
    );
    assert!(
        diagnostic.audit_metadata.contains_key("dsl.embedding.span"),
        "embedded span should be recorded"
    );
    assert!(
        !diagnostic.audit_metadata.contains_key("dsl.parent_id"),
        "direct embedded path should not record dsl.parent_id"
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.graph.root_id")
            .and_then(serde_json::Value::as_str),
        Some("reml")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.graph.depth")
            .and_then(serde_json::Value::as_u64),
        Some(0)
    );
}

#[test]
fn embedded_dsl_sets_source_dsl_for_child_errors() {
    let parser = embedded_dsl(embedded_spec(tag("abc")));
    let result = reml_runtime::parse::run(&parser, "<x>", &RunConfig::default());
    assert!(result.value.is_none());
    let diag = result.diagnostics.first().expect("diagnostic should exist");
    assert_eq!(diag.source_dsl.as_deref(), Some("reml"));
    assert_eq!(diag.position.line, 1);
    assert_eq!(diag.position.column, 2);
}

#[test]
fn embedded_dsl_empty_input_reports_start_boundary_error() {
    let parser = embedded_dsl(embedded_spec(tag("abc")));
    let result = reml_runtime::parse::run(&parser, "", &RunConfig::default());
    assert!(result.value.is_none());
    let message = result
        .diagnostics
        .first()
        .map(|diag| diag.message.as_str())
        .unwrap_or("");
    assert_eq!(message, "埋め込み DSL の開始境界が見つかりません");
}

#[test]
fn with_embedded_records_parent_id_on_success_node() {
    let parser = with_embedded("markdown", embedded_dsl(embedded_spec(tag("abc"))));
    let result = reml_runtime::parse::run(&parser, "<abc>", &RunConfig::default());
    let node = result.value.expect("embedded node should be parsed");
    assert_eq!(node.parent_id.as_deref(), Some("markdown"));
    assert_eq!(node.graph.root_id, "markdown");
    assert_eq!(
        node.graph.path,
        vec!["markdown".to_string(), "reml".to_string()]
    );
    assert_eq!(node.graph.depth, 1);
    assert_eq!(node.graph.edges.len(), 1);
    assert_eq!(node.graph.edges[0].parent_id, "markdown");
    assert_eq!(node.graph.edges[0].child_id, "reml");
}

#[test]
fn with_embedded_records_parent_id_on_failure_metadata() {
    let parser = with_embedded("markdown", embedded_dsl(embedded_spec(tag("abc"))));
    let result = reml_runtime::parse::run(&parser, "<abc", &RunConfig::default());
    assert!(result.value.is_none());
    let error = result
        .diagnostics
        .first()
        .expect("diagnostic should exist")
        .clone();
    let diagnostic = error.to_guard_diagnostic();
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.parent_id")
            .and_then(serde_json::Value::as_str),
        Some("markdown")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("dsl.graph.root_id")
            .and_then(serde_json::Value::as_str),
        Some("markdown")
    );
}

#[test]
fn nested_with_embedded_records_graph_path() {
    let inner_spec = EmbeddedDslSpec {
        dsl_id: "sql".to_string(),
        boundary: EmbeddedBoundary::new("[", "]"),
        parser: tag("abc"),
        lsp: None,
        mode: EmbeddedMode::SequentialOnly,
        context: ContextBridge::Inherit(vec!["scope".to_string()]),
    };
    let parser = with_embedded(
        "markdown",
        embedded_dsl(EmbeddedDslSpec {
            dsl_id: "reml".to_string(),
            boundary: EmbeddedBoundary::new("<", ">"),
            parser: with_embedded("reml", embedded_dsl(inner_spec)),
            lsp: None,
            mode: EmbeddedMode::SequentialOnly,
            context: ContextBridge::Inherit(vec!["scope".to_string()]),
        }),
    );
    let result = reml_runtime::parse::run(&parser, "<[abc]>", &RunConfig::default());
    let outer = result.value.expect("outer embedded node should be parsed");
    let inner = outer.ast;
    assert_eq!(
        inner.graph.path,
        vec![
            "markdown".to_string(),
            "reml".to_string(),
            "sql".to_string()
        ]
    );
    assert_eq!(inner.graph.root_id, "markdown");
    assert_eq!(inner.graph.depth, 2);
    assert_eq!(inner.graph.edges.len(), 2);
}

#[test]
fn embedded_dsl_registers_lsp_routes_with_graph_path() {
    let mut spec = embedded_spec(tag("abc"));
    spec.lsp = Some(LspServer::new());
    let parser = with_embedded("markdown", embedded_dsl(spec));
    let mut state = ParseState::new("<abc>", RunConfig::default());
    let reply = parser.parse(&mut state);
    assert!(matches!(reply, Reply::Ok { .. }), "parser should succeed");
    let registry = state.take_embedded_lsp_registry();
    let route = registry
        .resolve_route(reml_runtime::parse::InputPosition {
            byte: 2,
            line: 1,
            column: 3,
        })
        .expect("route should be registered");
    assert_eq!(route.dsl_id, "reml");
    assert_eq!(route.root_id, "markdown");
    assert_eq!(
        route.graph_path,
        vec!["markdown".to_string(), "reml".to_string()]
    );
}
