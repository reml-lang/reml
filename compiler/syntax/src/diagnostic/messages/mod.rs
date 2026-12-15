//! Definition and lookup of diagnostic message templates.
//!
//! Normalizes language and pattern diagnostics to a common template that callers
//! can look up by diagnostic code.
//! Use [`find_message`] to look up a template.

/// Message definitions for configuration diagnostics.
pub mod config;
/// Message definitions for language diagnostics.
pub mod language;
/// Message definitions for pattern diagnostics.
pub mod pattern;

/// Public configuration diagnostic API.
pub use config::{
    compatibility_unsupported, missing_manifest, schema_mismatch, ConfigDiagnosticMetadata,
};
/// Public language diagnostic API.
pub use language::{find_language_message, language_messages, LanguageDiagnosticMessage};
/// Public pattern diagnostic API.
pub use pattern::{find_pattern_message, pattern_messages, PatternDiagnosticMessage};

use crate::diagnostic::DiagnosticSeverity;

/// Common template for language and pattern diagnostics.
#[derive(Debug, Clone, Copy)]
pub struct DiagnosticMessageTemplate {
    /// The diagnostic code.
    pub code: &'static str,
    /// The diagnostic title.
    pub title: &'static str,
    /// The detailed message.
    pub message: &'static str,
    /// The diagnostic severity.
    pub severity: DiagnosticSeverity,
}

impl DiagnosticMessageTemplate {
    /// Converts a pattern diagnostic to the common template.
    fn from_pattern(message: &PatternDiagnosticMessage) -> Self {
        Self {
            code: message.code,
            title: message.title,
            message: message.message,
            severity: message.severity,
        }
    }

    /// Converts a language diagnostic to the common template.
    fn from_language(message: &LanguageDiagnosticMessage) -> Self {
        Self {
            code: message.code,
            title: message.title,
            message: message.message,
            severity: message.severity,
        }
    }
}

/// Looks up the common template for a diagnostic code.
///
/// Searches pattern diagnostics first, then language diagnostics.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::find_message;
///
/// let message = find_message("pattern.guard.if_deprecated");
/// assert!(message.is_some());
/// ```
///
/// # Notes
///
/// - The caller owns the returned [`DiagnosticMessageTemplate`] copy.
/// - Searches each registry linearly in registration order.
/// - Pattern diagnostics take precedence when the same code appears in both registries.
///
/// See also: [`find_pattern_message`], [`find_language_message`]
pub fn find_message(code: &str) -> Option<DiagnosticMessageTemplate> {
    find_pattern_message(code)
        .map(DiagnosticMessageTemplate::from_pattern)
        .or_else(|| find_language_message(code).map(DiagnosticMessageTemplate::from_language))
}
