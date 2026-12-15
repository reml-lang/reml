use super::*;
use reml_lsp::protocol::JsonRpcResponse;

pub(super) fn build_code_lens_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let parsed = ParserDriver::parse(&document.text);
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
        .flat_map(|test| {
            let range = span_to_lsp_range(
                Span::new(test.source.span.start, test.source.span.end),
                &document.text,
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
        })
        .collect::<Vec<_>>();
    JsonRpcResponse::success(id, json!(lenses))
}
