use reml_runtime::lsp::{
    diagnostic_related, encode_publish_versioned, range, utf16_character, DiagnosticSeverity,
    LspErrorKind,
};

#[test]
fn versioned_publish_preserves_utf16_coordinates_and_related_information() {
    let line_text = "a😀é日本";
    let start_character = utf16_character(line_text, 1).expect("ASCII boundary");
    let end_character = utf16_character(line_text, 14).expect("line end boundary");
    let diagnostic = diagnostic_related(
        range(0, start_character, 0, end_character),
        DiagnosticSeverity::Hint,
        "emoji range",
        "file:///definition.reml",
        range(2, 0, 2, 4),
        "defined here",
    );
    let payload = encode_publish_versioned("file:///unicode.reml", 7, vec![diagnostic]);
    let value: serde_json::Value = serde_json::from_str(&payload).expect("valid JSON-RPC");

    assert_eq!(value["jsonrpc"], "2.0");
    assert_eq!(value["params"]["version"], 7);
    assert_eq!(value["params"]["positionEncoding"], "utf-16");
    assert_eq!(
        value["params"]["diagnostics"][0]["range"]["end"]["character"],
        7
    );
    assert_eq!(
        value["params"]["diagnostics"][0]["relatedInformation"][0]["location"]["uri"],
        "file:///definition.reml"
    );
    assert_eq!(
        value["params"]["diagnostics"][0]["relatedInformation"][0]["message"],
        "defined here"
    );
}

#[test]
fn utf16_conversion_rejects_a_byte_inside_an_emoji() {
    let error = utf16_character("a😀é日本", 2).expect_err("inside UTF-8 scalar");
    assert_eq!(error.kind, LspErrorKind::DecodeFailed);
}
