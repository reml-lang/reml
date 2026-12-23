use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn succeeds(source: &str) -> bool {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default()).is_success()
}

#[test]
fn eight_availability_and_diagnostic_signatures_typecheck() {
    let source = r#"
use std.errors.availability as Availability
use std.errors.diagnostic as Diag

fn denied(id: CapabilityId, reason: DenialReason) -> AvailabilityError {
  Availability.denied(id, reason)
}

fn require_capability(id: CapabilityId) -> Result<CapabilityInfo, AvailabilityError> !{runtime} {
  Availability.require(id)
}

fn unavailable(id: CapabilityId, reason: UnavailableReason) -> AvailabilityError {
  Availability.unavailable(id, reason)
}

fn unsupported(id: CapabilityId, profile: ProfileId) -> AvailabilityError {
  Availability.unsupported(id, profile)
}

fn from_error(message: string) -> Diagnostic { Diag.from_error(message) }
fn redact(value: Diagnostic, policy: RedactionPolicy) -> Diagnostic { Diag.redact(value, policy) }
fn render(value: Diagnostic, style: DiagnosticStyle) -> string { Diag.render(value, style) }
fn with_cause(value: Diagnostic, cause: Diagnostic) -> Diagnostic { Diag.with_cause(value, cause) }
"#;
    assert!(succeeds(source));
}

#[test]
fn availability_denied_rejects_a_diagnostic_style_as_its_reason() {
    let source = r#"
use std.errors.availability as Availability

fn invalid(id: CapabilityId, style: DiagnosticStyle) -> AvailabilityError {
  Availability.denied(id, style)
}
"#;
    assert!(!succeeds(source));
}
