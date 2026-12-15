//! Projects parser and manifest diagnostics to public LSP notifications.
use super::LSP_SCHEMA_VERSION;
use crate::diagnostic::{formatter, json as diag_json, DiagnosticDomain, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::lsp::session::OpenDocument;
use crate::publish::build_lsp_diagnostics_for_source;
use crate::parser::ast::Module;
use serde_json::{json, Map, Value};
use std::path::Path;
use uuid::Uuid;

/// Converts the document's current diagnostics to a `publishDiagnostics` notification.
pub(super) fn build_publish_diagnostics_notification(
    document: &OpenDocument,
    additional: Vec<Value>,
    manifest_diagnostics: impl FnOnce(&Module) -> Vec<Value>,
) -> Value {
    let parsed = document.parse();
    let accepted = parsed.syntax_accepted();
    let mut diagnostics = parser_diagnostics_json(document, parsed.diagnostics);
    if let Some(module) = parsed.value.as_ref().filter(|_| accepted) {
        diagnostics.extend(manifest_diagnostics(module));
    }
    diagnostics.extend(additional);
    build_lsp_diagnostics_for_source(
        &document.uri,
        &diagnostics,
        document.version,
        &document.text,
    )
}

/// Converts parser diagnostics to JSON shared by the CLI and LSP.
pub(super) fn collect_parser_diagnostics_json(document: &OpenDocument) -> Vec<Value> {
    parser_diagnostics_json(document, document.parse().diagnostics)
}

pub(super) fn parser_diagnostics_json(
    document: &OpenDocument,
    diagnostics: Vec<FrontendDiagnostic>,
) -> Vec<Value> {
    let line_index = diag_json::LineIndex::new(&document.text);
    let input_path = Path::new(&document.uri);
    diagnostics
        .into_iter()
        .map(|diag| {
            frontend_diagnostic_to_json(
                diag,
                &line_index,
                input_path,
                &document.text,
                Some(document.version),
            )
        })
        .collect()
}

/// Converts a frontend diagnostic to JSON with minimal audit information.
pub(super) fn frontend_diagnostic_to_json(
    mut diagnostic: FrontendDiagnostic,
    line_index: &diag_json::LineIndex,
    input_path: &Path,
    source: &str,
    source_version: Option<i64>,
) -> Value {
    normalize_diagnostic(&mut diagnostic);

    let timestamp = formatter::current_timestamp();
    diagnostic.set_timestamp(timestamp.clone());
    let domain_label = diagnostic
        .domain
        .as_ref()
        .map(|domain| domain.label().into_owned())
        .unwrap_or_else(|| "parser".to_string());
    let extensions = diagnostic_extensions(&diagnostic, &timestamp);
    let expected = diag_json::build_expected_field(&diagnostic);
    diag_json::build_frontend_diagnostic(diag_json::FrontendDiagnosticPayload {
        diag: &diagnostic,
        timestamp: &timestamp,
        domain_label: &domain_label,
        line_index,
        input_path,
        source,
        source_version,
        extensions,
        audit_metadata: Map::new(),
        audit: Value::Null,
        recoverability: recoverability_label(diagnostic.recoverability),
        expected,
        schema_version: LSP_SCHEMA_VERSION,
    })
}

fn normalize_diagnostic(diagnostic: &mut FrontendDiagnostic) {
    if diagnostic.domain.is_none() {
        diagnostic.domain = Some(DiagnosticDomain::Parser);
    }
    if !diagnostic.has_primary_span() {
        diagnostic.set_span(crate::Span::new(0, 0));
    }
}

fn diagnostic_extensions(diagnostic: &FrontendDiagnostic, timestamp: &str) -> Map<String, Value> {
    let mut extensions = diagnostic.extensions.clone();
    extensions.insert(
        "diagnostic.v2".to_string(),
        json!({
            "timestamp": timestamp,
            "lsp_mode": true,
            "run_id": Uuid::nil().to_string(),
        }),
    );
    if let Some(recover) = diag_json::build_recover_extension(diagnostic) {
        extensions.entry("recover".to_string()).or_insert(recover);
    }
    extensions
}

/// JSON representation of recoverability.
fn recoverability_label(recoverability: Recoverability) -> &'static str {
    match recoverability {
        Recoverability::Recoverable => "recoverable",
        Recoverability::Fatal => "fatal",
    }
}
