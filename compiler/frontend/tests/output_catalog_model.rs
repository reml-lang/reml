//! Checks how shared severity values from the runtime catalog reach public CLI and LSP output.
use reml_frontend::output::cli::{
    build_lsp_publish_diagnostics, render_human_output_to_string, CliCommandKind,
    CliDiagnosticEnvelope, CliExitCode, CliPhaseKind, CliSummary,
};
use reml_runtime::diagnostics::{
    register_catalog, DiagnosticCatalog, DiagnosticTemplate, Severity,
};
use serde_json::{json, Map, Value};
use uuid::Uuid;

#[test]
fn runtime_catalog_severity_preserves_cli_and_lsp_projection() {
    let domain = "s02.output.catalog";
    let variants = [
        (Severity::Error, "error"),
        (Severity::Warning, "warning"),
        (Severity::Info, "info"),
        (Severity::Hint, "hint"),
    ];
    let mut catalog = DiagnosticCatalog::new();
    for (severity, label) in variants {
        // The runtime facade and the canonical core API expose the same borrowed type.
        let _: &reml_runtime_core::ensure::DiagnosticSeverity = &severity;
        let mut template = DiagnosticTemplate::new(format!("既定の{label}"), severity, domain);
        if label == "error" || label == "warning" {
            template = template.with_docs_url("https://docs.example.test/診断");
        }
        catalog.insert(label.into(), template);
    }
    register_catalog(domain, catalog);
    let mut diagnostics: Vec<Value> = variants
        .iter()
        .map(|(_, label)| {
            json!({
                "code": label,
                "domain": domain,
                "message": "呼出側のメッセージ",
                // The catalog default does not override the severity of an actual diagnostic.
                "severity": "hint",
                "docs_url": "https://caller.example.test/独自",
                "primary": null
            })
        })
        .collect();
    diagnostics.push(json!({"code": "unknown", "domain": domain, "severity": "warning"}));
    let envelope = CliDiagnosticEnvelope::new(
        &CliCommandKind::Check,
        &CliPhaseKind::Reporting,
        Uuid::nil(),
        diagnostics,
        CliSummary {
            inputs: vec!["入力.reml".into()],
            started_at: "2026-01-01T00:00:00Z".into(),
            finished_at: "2026-01-01T00:00:01Z".into(),
            artifact: None,
            stats: Map::new(),
            dsl_embeddings: Vec::new(),
        },
        CliExitCode::warning(),
    );
    let cli = serde_json::to_value(&envelope).unwrap();
    let values = cli["diagnostics"].as_array().unwrap();
    let lsp = build_lsp_publish_diagnostics("file:///入力.reml", values, 7);
    for (index, (_, label)) in variants.iter().enumerate() {
        let diag = &values[index];
        let docs = if *label == "error" || *label == "warning" {
            json!("https://docs.example.test/診断")
        } else {
            Value::Null
        };
        assert_eq!(
            diag["catalog"],
            json!({
                "name": domain,
                "default_message": format!("既定の{label}"),
                "default_severity": label,
                "default_domain": domain,
                "docs_url": docs
            })
        );
        assert_eq!(diag["severity"], "hint");
        assert_eq!(diag["message"], "呼出側のメッセージ");
        assert_eq!(diag["docs_url"], "https://caller.example.test/独自");
        let projected = &lsp["params"]["diagnostics"][index];
        assert_eq!(projected["severity"], 4);
        assert_eq!(projected["data"]["diagnostic"], *diag);
        assert_eq!(projected["data"]["catalog"], diag["catalog"]);
        assert_eq!(projected["data"]["docs_url"], diag["docs_url"]);
    }
    assert!(values[4].get("catalog").is_none());
    assert!(values[4].get("docs_url").is_none());
    assert_eq!(lsp["params"]["diagnostics"][4]["severity"], 2);
    assert_eq!(lsp["params"]["version"], 7);
    let human = render_human_output_to_string(&envelope).unwrap();
    assert!(human.contains("呼出側のメッセージ"));
    println!(
        "S02_OUTPUT_CATALOG_FIXTURE={}",
        json!({"cli": cli, "lsp": lsp, "human": human})
    );
}
