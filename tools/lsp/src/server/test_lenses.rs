//! 静的に検出したテストの CodeLens を構成する。
use super::positions::span_to_lsp_range;
use super::{document_module_name, document_uri_from_params, COMMAND_DEBUG_TEST, COMMAND_RUN_TEST};
use crate::lsp::{protocol::JsonRpcResponse, session::DocumentStore};
use crate::testing::{build_test_discovery, TestDiscoveryContext};
use crate::typeck::{TypecheckConfig, TypecheckDriver};
use crate::Span;
use serde_json::{json, Value};

/// Returns run and debug actions from static discovery in `textDocument/codeLens`.
pub(super) fn build_code_lens_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let parsed = document.parse();
    let Some(module) = parsed.value.as_ref() else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    if !report.is_success() {
        return JsonRpcResponse::success(id, json!([]));
    }
    let logical_path = uri
        .strip_prefix("file:///")
        .unwrap_or(uri)
        .trim_start_matches('/')
        .to_string();
    let module_name = document_module_name(module, uri);
    let Ok(discovery) = build_test_discovery(
        &report.typed_module,
        &TestDiscoveryContext {
            package: None,
            module: &module_name,
            logical_path: &logical_path,
            source: &document.text,
            dependency_hash: None,
        },
    ) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let lenses = discovery
        .tests
        .iter()
        .flat_map(|test| test_code_lenses(test, &document.text, uri))
        .collect::<Vec<_>>();
    JsonRpcResponse::success(id, json!(lenses))
}

fn test_code_lenses(
    test: &reml_contracts::testing::TestDescriptor,
    source: &str,
    uri: &str,
) -> [Value; 2] {
    let range = span_to_lsp_range(
        Span::new(test.source.span.start, test.source.span.end),
        source,
    );
    [
        json!({
            "range": range.clone(),
            "command": {
                "title": "Run Test",
                "command": COMMAND_RUN_TEST,
                "arguments": [{"uri": uri, "testId": test.id}]
            }
        }),
        json!({
            "range": range,
            "command": {
                "title": "Debug Test",
                "command": COMMAND_DEBUG_TEST,
                "arguments": [{"uri": uri, "testId": test.id}]
            }
        }),
    ]
}
