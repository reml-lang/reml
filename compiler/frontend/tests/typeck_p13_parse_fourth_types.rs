use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn token_view_and_typed_token_expose_fields() {
    let report = check(
        r#"
fn channel(value: TokenView) -> string { value.channel }
fn kind(value: TokenView) -> Option<int> { value.kind }
fn lexeme(value: TokenView) -> string { value.lexeme }
fn span(value: TokenView) -> Span { value.span }
fn token(value: TypedToken<int>) -> TokenView { value.token }
fn decoded(value: TypedToken<int>) -> Option<int> { value.value }
fn diagnostic(value: TypedToken<int>) -> Option<LexDiagnostic> { value.diagnostic }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn token_view_and_typed_token_reject_raw_literals_and_field_updates() {
    for source in [
        "fn bad(channel: string, kind: Option<int>, lexeme: string, span: Span) -> TokenView { { channel: channel, kind: kind, lexeme: lexeme, span: span } }",
        "fn bad(token: TokenView, value: Option<int>, diagnostic: Option<LexDiagnostic>) -> TypedToken<int> { { token: token, value: value, diagnostic: diagnostic } }",
    ] {
        let report = check(source);
        assert!(codes(&report).contains(&"type.mismatch"), "{source}: {:?}", report.violations);
    }
    for source in [
        "fn bad(value: TokenView) !{write} { value.lexeme =  \"x\" }",
        "fn bad(value: TypedToken<int>) !{write} { value.value =  None }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn run_config_types_are_opaque_to_raw_values_and_record_literals() {
    for source in [
        "fn bad() -> RunConfig { 0 }",
        "fn bad() -> RunConfigBuilder { 0 }",
        "fn bad() -> RunConfig { {} }",
        "fn bad() -> RunConfigBuilder { {} }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn built_in_run_config_builder_methods_take_precedence_over_trait_methods() {
    let report = check(
        r#"
use std.parse as Parse
fn build() -> RunConfig {
  Parse.run_config.builder()
    .with_extension("limits.max_steps", 42)
    .finish()
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn reply_patterns_enforce_payload_types_and_generic_arity() {
    let valid = check(
        r#"
fn inspect(reply: Reply<int>) -> int {
  match reply with
  | Reply.Ok(value, _, _, _, _) -> value
  | Reply.Err(_, _, _) -> 0
}
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad(reply: Reply<int>) -> int { match reply with | Reply.Ok(value, _, _, _) -> value | _ -> 0 }",
        "fn bad(reply: Reply<int>) -> int { match reply with | Reply.Err(_, _) -> 1 | _ -> 0 }",
        "fn bad(reply: Reply<int>) -> int { match reply with | Reply.Ok(value, _, _, 0, false) -> value | _ -> 0 }",
        "fn bad(value: Reply) -> Reply { value }",
        "fn bad(value: Reply<int, string>) -> Reply<int, string> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn owned_parse_fourth_values_can_be_copied_between_bindings() {
    let report = check(
        r#"
fn reply(value: Reply<int>) -> Reply<int> { let copy = value; value }
fn config(value: RunConfig) -> RunConfig { let copy = value; value }
fn builder(value: RunConfigBuilder) -> RunConfigBuilder { let copy = value; value }
fn token(value: TokenView) -> TokenView { let copy = value; value }
fn typed(value: TypedToken<int>) -> TypedToken<int> { let copy = value; value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
