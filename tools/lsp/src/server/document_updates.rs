//! Handles document notifications, preserving the order of document and incremental parser updates.
use super::{architecture_diagnostics, project::ProjectContext, DispatchOutcome};
use crate::lsp::incremental_probe::IncrementalLspStore;
use crate::lsp::session::{
    DidChangeTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
    DocumentStore,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub(super) fn did_close(
    params: Option<Value>,
    documents: &mut DocumentStore,
    incremental: &mut IncrementalLspStore,
    project: &ProjectContext,
) -> DispatchOutcome {
    let Some(uri) = super::document_uri_from_params(params.as_ref()) else {
        return DispatchOutcome::Continue;
    };
    documents.close(uri);
    incremental.close(uri);
    let mut outbound = vec![serde_json::json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": { "uri": uri, "diagnostics": [] }
    })];
    outbound.extend(architecture_diagnostics::publish(documents, project, uri));
    DispatchOutcome::Outbound(outbound)
}

pub(super) fn did_open(
    params: Option<Value>,
    documents: &mut DocumentStore,
    incremental: &mut IncrementalLspStore,
    project: &ProjectContext,
) -> DispatchOutcome {
    let mut outbound = Vec::new();
    apply_notification_params(params, |params: DidOpenTextDocumentParams| {
        let uri = params.text_document.uri.clone();
        let version = params.text_document.version;
        let text = params.text_document.text.clone();
        documents.apply_did_open(params);
        incremental.open(&uri, version, &text);
        outbound.extend(architecture_diagnostics::publish(documents, project, &uri));
    });
    DispatchOutcome::Outbound(outbound)
}

pub(super) fn did_change(
    params: Option<Value>,
    documents: &mut DocumentStore,
    incremental: &mut IncrementalLspStore,
    project: &ProjectContext,
) -> DispatchOutcome {
    let mut outbound = Vec::new();
    apply_notification_params(params, |params: DidChangeTextDocumentParams| {
        let uri = params.text_document.uri.clone();
        let version = params.text_document.version;
        if !documents.accepts_change(&uri, version) {
            return;
        }
        incremental.apply_change(&params);
        documents.apply_did_change(params);
        if let Some(document) = documents.get(&uri) {
            incremental.synchronize(&uri, version, &document.text);
        }
        outbound.extend(architecture_diagnostics::publish(documents, project, &uri));
    });
    DispatchOutcome::Outbound(outbound)
}

pub(super) fn did_save(
    params: Option<Value>,
    documents: &mut DocumentStore,
    incremental: &mut IncrementalLspStore,
    project: &ProjectContext,
) -> DispatchOutcome {
    let mut outbound = Vec::new();
    apply_notification_params(params, |params: DidSaveTextDocumentParams| {
        let uri = params.text_document.uri.clone();
        documents.apply_did_save(params);
        if let Some(document) = documents.get(&uri) {
            incremental.synchronize(&uri, document.version, &document.text);
        }
        outbound.extend(architecture_diagnostics::publish(documents, project, &uri));
    });
    DispatchOutcome::Outbound(outbound)
}

/// Decodes typed notification parameters and passes them to the handler.
fn apply_notification_params<T, F>(params: Option<Value>, mut apply: F)
where
    T: DeserializeOwned,
    F: FnMut(T),
{
    let Some(raw) = params else {
        return;
    };
    if let Ok(decoded) = serde_json::from_value::<T>(raw) {
        apply(decoded);
    }
}
