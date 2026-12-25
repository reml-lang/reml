use reml_frontend::{
    diagnostic::DiagnosticSeverity,
    parser::{ParserDriver, ParserOptions, RunConfig},
};

fn rejects(source: &str) {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.value.is_none()
            || parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error),
        "retired spelling must not produce an executable canonical AST: {source}"
    );
}

#[test]
fn canonical_spellings_parse() {
    for source in [
        "fn update() = { var current = 0; current = 1; current }",
        "fn make() = { legacy: 1, canonical: 2 }",
        "fn positive(value: int) -> int = match value with | n when n > 0 -> n | _ -> 0",
        "fn emit() !{audit} = perform Audit(\"event\")",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.value.is_some(), "{source}: {:?}", parsed.diagnostics);
        assert!(parsed
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity_or_default() != DiagnosticSeverity::Error));
    }
}

#[test]
fn retired_token_spellings_are_rejected() {
    for source in [
        "fn f() = do Console.log(\"x\")",
        "fn f(x: int) = match x with | n if n > 0 -> n | _ -> 0",
        "fn f() = { var x = 0; x := 1; x }",
        "fn f() = Named { value = 1 }",
    ] {
        rejects(source);
    }
}

#[test]
fn retired_builtin_type_spellings_do_not_publish_mir() {
    let check = |name: &str| {
        let source = format!("fn f(x: {name}) -> {name} = x");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.value.is_some(), "{source}: {:?}", parsed.diagnostics);
        reml_frontend::typeck::TypecheckDriver::infer_module(
            parsed.value.as_ref(),
            &reml_frontend::typeck::TypecheckConfig::default(),
        )
    };
    for name in [
        "Int", "UInt", "Float", "Bool", "Str", "String", "Text", "Int8", "UInt32", "Float64",
        "I64", "U16", "F64", "isize", "usize",
    ] {
        let report = check(name);
        assert!(!report.can_publish_mir(), "{name}");
        assert!(
            report
                .violations
                .iter()
                .all(|violation| violation.code == "type.unresolved_ident"),
            "{name}: {:?}",
            report.violations
        );
    }
    for name in [
        "int", "uint", "float", "bool", "string", "i8", "i16", "i32", "i64", "u8", "u16", "u32",
        "u64", "f32", "f64",
    ] {
        let report = check(name);
        assert!(report.can_publish_mir(), "{name}: {:?}", report.violations);
    }
}

#[test]
fn retired_attribute_aliases_are_rejected() {
    for source in [
        r#"extern "C" { @calling_convention("c") @link_name("f") fn f() -> int; }"#,
        r#"extern "C" { @ffi_link_name("f") fn f() -> int; }"#,
        r#"@dsl_export(capabilities: ["io"]) fn f() = 0"#,
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.value.is_none()
                || parsed.diagnostics.iter().any(|diagnostic| {
                    diagnostic.severity_or_default() == DiagnosticSeverity::Error
                }),
            "{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn retired_conductor_declaration_keeps_specific_rejection() {
    let parsed = ParserDriver::parse("conductor Pipeline { stage = 1 }");
    assert!(parsed.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.conductor.retired")
            && diagnostic.severity_or_default() == DiagnosticSeverity::Error
    }));
}

#[test]
fn only_default_profile_mode_is_accepted() {
    let default = RunConfig::default().insert_extension(
        "canonical_language",
        serde_json::json!({"profile": "default"}),
    );
    let accepted = ParserDriver::parse_with_options_and_run_config(
        "fn f() = 1",
        ParserOptions::from_run_config(&default),
        default,
    );
    assert!(accepted.diagnostics.iter().all(|diagnostic| {
        diagnostic.code.as_deref() != Some("language.canonical.profile_unknown")
    }));

    for mode in ["strict", "legacy-reader", "future"] {
        let config = RunConfig::default()
            .insert_extension("canonical_language", serde_json::json!({"profile": mode}));
        let parsed = ParserDriver::parse_with_options_and_run_config(
            "fn f() = 1",
            ParserOptions::from_run_config(&config),
            config,
        );
        assert!(parsed.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.as_deref() == Some("language.canonical.profile_unknown")
        }));
    }
}
