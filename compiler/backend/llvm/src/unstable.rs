//! Identifies unstable APIs and checks whether the LLVM backend enables them.
//!
//! Compares `unstable:` attributes from the frontend with backend feature flags
//! and keeps the information needed for audit logs and diagnostics.

/// Kind of native or unstable API.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::UnstableKind;
///
/// let kind = UnstableKind::InlineAsm;
/// assert_eq!(kind.as_label(), "inline_asm");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnstableKind {
    /// Unstable API that uses inline assembly.
    InlineAsm,
    /// Unstable API that supplies LLVM IR directly.
    LlvmIr,
}

impl UnstableKind {
    /// Returns the label used by the `unstable:` attribute.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::unstable::UnstableKind;
    ///
    /// assert_eq!(UnstableKind::InlineAsm.as_label(), "inline_asm");
    /// assert_eq!(UnstableKind::LlvmIr.as_label(), "llvm_ir");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string without transferring ownership.
    pub fn as_label(&self) -> &'static str {
        match self {
            UnstableKind::InlineAsm => "inline_asm",
            UnstableKind::LlvmIr => "llvm_ir",
        }
    }
}

/// Whether an unstable API is enabled.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::UnstableStatus;
///
/// let status = UnstableStatus::Enabled;
/// assert!(matches!(status, UnstableStatus::Enabled));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnstableStatus {
    /// The API is allowed.
    Enabled,
    /// The API is denied.
    Disabled,
}

/// Information about a detected use of an unstable API.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::{UnstableKind, UnstableStatus, UnstableUse};
///
/// let info = UnstableUse {
///     function: "foo".to_string(),
///     kind: UnstableKind::InlineAsm,
///     payload: None,
///     annotation_present: true,
///     status: UnstableStatus::Enabled,
/// };
/// assert_eq!(info.function, "foo");
/// ```
#[derive(Clone, Debug)]
pub struct UnstableUse {
    /// Name of the function for audit logging.
    pub function: String,
    /// Kind of unstable API used.
    pub kind: UnstableKind,
    /// Optional payload attached to the attribute.
    pub payload: Option<String>,
    /// Whether the matching `@unstable` attribute was present in MIR.
    pub annotation_present: bool,
    /// Decision on whether this use is allowed.
    pub status: UnstableStatus,
}

impl UnstableUse {
    /// Returns a `kind[:payload]` string for the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::unstable::{UnstableKind, UnstableStatus, UnstableUse};
    ///
    /// let use_inline = UnstableUse {
    ///     function: "foo".to_string(),
    ///     kind: UnstableKind::InlineAsm,
    ///     payload: None,
    ///     annotation_present: true,
    ///     status: UnstableStatus::Enabled,
    /// };
    /// assert_eq!(use_inline.describe(), "inline_asm");
    ///
    /// let use_llvm_ir = UnstableUse {
    ///     function: "bar".to_string(),
    ///     kind: UnstableKind::LlvmIr,
    ///     payload: Some("module".to_string()),
    ///     annotation_present: true,
    ///     status: UnstableStatus::Disabled,
    /// };
    /// assert_eq!(use_llvm_ir.describe(), "llvm_ir:module");
    /// ```
    ///
    /// # Notes
    ///
    /// - Allocates a new `String`.
    pub fn describe(&self) -> String {
        match &self.payload {
            Some(payload) => format!("{}:{}", self.kind.as_label(), payload),
            None => self.kind.as_label().to_string(),
        }
    }
}

/// Request for an unstable API read from an attribute.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::{UnstableKind, UnstableRequest};
///
/// let request = UnstableRequest {
///     kind: UnstableKind::LlvmIr,
///     payload: Some("module".to_string()),
/// };
/// assert_eq!(request.payload.as_deref(), Some("module"));
/// ```
#[derive(Clone, Debug)]
pub struct UnstableRequest {
    /// Kind of unstable API requested.
    pub kind: UnstableKind,
    /// Optional payload attached to the attribute.
    pub payload: Option<String>,
}

/// Parses an `unstable:` attribute into a request.
///
/// Recognizes `unstable:inline_asm` and `unstable:llvm_ir` and treats text after `=` as the payload.
/// Leading and trailing whitespace is ignored.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::{parse_unstable_attribute, UnstableKind};
///
/// let request = parse_unstable_attribute("unstable:inline_asm=foo")
///     .expect("attribute should be parsed");
/// assert_eq!(request.kind, UnstableKind::InlineAsm);
/// assert_eq!(request.payload.as_deref(), Some("foo"));
///
/// assert!(parse_unstable_attribute("unstable:unknown").is_none());
/// ```
///
/// # Notes
///
/// - An empty payload is returned as `None`.
pub fn parse_unstable_attribute(attr: &str) -> Option<UnstableRequest> {
    let trimmed = attr.trim();
    if let Some(rest) = trimmed.strip_prefix("unstable:inline_asm") {
        if rest.trim().is_empty() || rest.trim_start().starts_with('=') {
            return Some(UnstableRequest {
                kind: UnstableKind::InlineAsm,
                payload: parse_payload(rest),
            });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("unstable:llvm_ir") {
        if rest.trim().is_empty() || rest.trim_start().starts_with('=') {
            return Some(UnstableRequest {
                kind: UnstableKind::LlvmIr,
                payload: parse_payload(rest),
            });
        }
    }
    None
}

/// Returns whether the `native-unstable` feature is enabled.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::unstable::native_unstable_enabled;
///
/// let _ = native_unstable_enabled();
/// ```
///
/// # Notes
///
/// - The result is determined at compile time.
pub fn native_unstable_enabled() -> bool {
    cfg!(feature = "native-unstable")
}

/// Returns the normalized payload from an unstable attribute.
fn parse_payload(rest: &str) -> Option<String> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        None
    } else if let Some(value) = trimmed.strip_prefix('=') {
        let value = value.trim();
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unstable_attribute_requires_an_exact_kind_token() {
        assert!(parse_unstable_attribute("unstable:inline_asm").is_some());
        assert!(parse_unstable_attribute("unstable:llvm_ir=fragment").is_some());
        assert!(parse_unstable_attribute("unstable:inline_asn").is_none());
        assert!(parse_unstable_attribute("unstable:inline_asm_typo").is_none());
    }
}
