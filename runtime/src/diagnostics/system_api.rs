//! Transport and registry API for `std.system.diagnostics`.

use super::errors_api::{Diagnostic, DiagnosticDomain, Severity};
pub use reml_runtime_core::diagnostic_catalog::{
    clear_catalogs, register_catalog, resolve_catalog, DiagnosticCatalog, DiagnosticTemplate,
};
use serde_json::Value;

/// Error kind for diagnostic emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditErrorKind {
    /// Delivery to the sink failed.
    Transport,
    /// Encoding or formatting failed.
    Encoding,
    /// The audit policy was violated.
    PolicyViolation,
}

/// Error returned by `emit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditError {
    /// Error kind.
    pub kind: AuditErrorKind,
    /// Additional message.
    pub message: String,
}

impl AuditError {
    /// Creates an `AuditError`.
    pub fn new(kind: AuditErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Minimal sink trait used by `std.system.diagnostics`.
pub trait AuditSink {
    /// Emits a diagnostic.
    fn emit(&mut self, diagnostic: &Diagnostic) -> Result<(), AuditError>;
}

impl<F> AuditSink for F
where
    F: FnMut(&Diagnostic) -> Result<(), AuditError>,
{
    fn emit(&mut self, diagnostic: &Diagnostic) -> Result<(), AuditError> {
        self(diagnostic)
    }
}

pub(crate) fn apply_catalog_template(
    mut diagnostic: Diagnostic,
    template: &DiagnosticTemplate,
) -> Diagnostic {
    if diagnostic.message.trim().is_empty() {
        diagnostic.message = template.default_message.clone();
    }

    if diagnostic.domain == Some(DiagnosticDomain::Runtime) {
        diagnostic.domain = DiagnosticDomain::from_label(&template.default_domain);
        if diagnostic.domain.is_none() {
            diagnostic.extensions.insert(
                "legacy_domain".into(),
                Value::String(template.default_domain.clone()),
            );
        }
    }

    if diagnostic.severity == Severity::Error && template.default_severity != Severity::Error {
        diagnostic.severity = template.default_severity;
    }

    if let Some(docs_url) = &template.docs_url {
        diagnostic
            .extensions
            .insert("docs_url".into(), Value::String(docs_url.clone()));
    }

    diagnostic
}

/// Sends a diagnostic to the `std.system.diagnostics` sink.
pub fn emit<S>(diagnostic: Diagnostic, sink: &mut S) -> Result<(), AuditError>
where
    S: AuditSink,
{
    sink.emit(&diagnostic)
}
