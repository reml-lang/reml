//! 診断を表示するツールとランタイムが共有するテンプレート。
use crate::ensure::DiagnosticSeverity as Severity;
use once_cell::sync::Lazy;
use std::collections::BTreeMap;
use std::sync::Mutex;

static DIAGNOSTIC_CATALOGS: Lazy<Mutex<BTreeMap<String, DiagnosticCatalog>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));

/// Diagnostic catalog for `std.system.diagnostics`.
pub type DiagnosticCatalog = BTreeMap<String, DiagnosticTemplate>;

/// Template supplying defaults for a diagnostic code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticTemplate {
    /// Default diagnostic message.
    pub default_message: String,
    /// Default severity.
    pub default_severity: Severity,
    /// Default domain.
    pub default_domain: String,
    /// Associated documentation URL.
    pub docs_url: Option<String>,
}

impl DiagnosticTemplate {
    /// Creates a `DiagnosticTemplate`.
    pub fn new(
        default_message: impl Into<String>,
        default_severity: Severity,
        default_domain: impl Into<String>,
    ) -> Self {
        Self {
            default_message: default_message.into(),
            default_severity,
            default_domain: default_domain.into(),
            docs_url: None,
        }
    }

    /// Attaches a documentation URL.
    pub fn with_docs_url(mut self, docs_url: impl Into<String>) -> Self {
        self.docs_url = Some(docs_url.into());
        self
    }
}

/// Registers or replaces the diagnostic catalog.
pub fn register_catalog(name: impl Into<String>, catalog: DiagnosticCatalog) {
    DIAGNOSTIC_CATALOGS
        .lock()
        .unwrap()
        .insert(name.into(), catalog);
}

/// Looks up a diagnostic template in the registered catalog.
pub fn resolve_catalog(name: &str, code: &str) -> Option<DiagnosticTemplate> {
    DIAGNOSTIC_CATALOGS
        .lock()
        .unwrap()
        .get(name)
        .and_then(|catalog| catalog.get(code).cloned())
}

/// Clears the catalog for tests or reinitialization.
pub fn clear_catalogs() {
    DIAGNOSTIC_CATALOGS.lock().unwrap().clear();
}
