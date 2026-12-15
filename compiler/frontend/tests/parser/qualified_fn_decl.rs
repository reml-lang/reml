use reml_frontend::parser::ParserDriver;

#[test]
fn parses_qualified_function_decl() {
    let source = r#"
fn Example.Dsl.Object.call<Value>(input: Value) = input
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    let function = module.functions.first().expect("function");
    assert_eq!(function.name.name, "Example::Dsl::Object::call");
    assert_eq!(
        function.generics.first().map(|ident| ident.name.as_str()),
        Some("Value")
    );
}

#[test]
fn parses_qualified_function_decl_with_match_segment() {
    let source = r#"
fn Option.match<Value, R>(value: Option<Value>, on_some: fn(Value) -> R, on_none: fn() -> R) = on_none()
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    let function = module.functions.first().expect("function");
    assert_eq!(function.name.name, "Option::match");
}

#[test]
fn rejects_unqualified_match_function_decl() {
    let source = r#"
fn match<Value>(value: Value) = value
"#;
    let parsed = ParserDriver::parse(source);
    let codes = parsed
        .diagnostics
        .iter()
        .filter_map(|diag| diag.code.as_deref())
        .collect::<Vec<_>>();
    assert!(
        codes.contains(&"parser.ident.reserved_keyword"),
        "parser.ident.reserved_keyword が必要です: {:?}",
        codes
    );
}

#[test]
fn parses_member_match_call_expression() {
    let source = r#"
fn use_option_match(
  value: Option<Int>,
  on_some: fn(Int) -> Int,
  on_none: fn() -> Int
) = value.match(on_some, on_none)
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
}
