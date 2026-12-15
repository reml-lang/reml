use super::*;
pub(super) fn parse_lsp_module(source: &str) -> Option<Module> {
    let run_config = RunConfig::default();
    let options = ParserOptions::from_run_config(&run_config);
    ParserDriver::parse_with_options_and_run_config(source, options, run_config).value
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

pub(super) fn document_uri_from_params(params: Option<&Value>) -> Option<&str> {
    params?
        .get("textDocument")
        .and_then(|text_document| text_document.get("uri"))
        .and_then(Value::as_str)
}
