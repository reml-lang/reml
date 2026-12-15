//! Parses document text and reads logical module names and URI parameters.
use crate::parser::ast::Module;
use serde_json::Value;

/// テストで独立したソースを構文解析する。
#[cfg(test)]
pub(super) fn parse_lsp_module(source: &str) -> Option<Module> {
    crate::parser::ParserDriver::parse(source).value
}

pub(super) fn document_module_name(module: &Module, uri: &str) -> String {
    module
        .header
        .as_ref()
        .map(|header| header.path.render().trim_start_matches("::").to_string())
        .unwrap_or_else(|| logical_module_name_from_uri(uri))
}

pub(super) fn logical_module_name_from_uri(uri: &str) -> String {
    uri.strip_prefix("file:///")
        .unwrap_or(uri)
        .trim_start_matches('/')
        .trim_end_matches(".reml")
        .replace('/', ".")
}

/// Extracts `textDocument.uri` from the raw parameters.
pub(super) fn document_uri_from_params(params: Option<&Value>) -> Option<&str> {
    params?
        .get("textDocument")
        .and_then(|text_document| text_document.get("uri"))
        .and_then(Value::as_str)
}
