use reml_frontend::parser::ParserDriver;

#[test]
fn intrinsic_attribute_requires_string_literal() {
    let result = ParserDriver::parse(r#"@intrinsic(1) fn sqrt(x: Int) = x"#);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code.as_deref() == Some("native.intrinsic.invalid_syntax")),
        "native.intrinsic.invalid_syntax が出力されるべきです"
    );
}

#[test]
fn rust_style_attributes_are_rejected_without_ast() {
    let sources = [
        "#[pure]\nfn answer() = 42",
        "extern \"C\" {\n  #[link_name(\"puts\")]\n  fn puts(x: Int) -> Int;\n}",
        "fn answer() = {\n  #[cfg(target = \"cli\")]\n  { 42 }\n}",
    ];

    for source in sources {
        let result = ParserDriver::parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "Rust 風属性は診断されるべきです: {source:?}"
        );
        assert!(
            result.value.is_none(),
            "Rust 風属性を含む入力から AST を公開してはいけません: {source:?}"
        );
    }
}
