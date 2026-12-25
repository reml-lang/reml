//! Checks the diagnostic code reported for each kind of invalid declaration or expression.
use super::ParserDriver;

#[test]
fn invalid_forms_report_their_diagnostic_codes() {
    for (source, code) in [
        ("fn f() -> int = rec (1 + 2)", "parser.rec.invalid_form"),
        (
            "fn f() = handle emit() handler Console { operation log(x, resume) { resume(()) } }",
            "effects.handler.missing_with",
        ),
        (
            "extern \"C\" { @ownership(result: true, mode: \"owned\") fn value(); }",
            "language.attribute.invalid_arguments",
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_deref() == Some(code)),
            "{source}: {:?}",
            parsed
                .diagnostics
                .iter()
                .map(|diagnostic| (&diagnostic.code, &diagnostic.message))
                .collect::<Vec<_>>()
        );
    }
}
