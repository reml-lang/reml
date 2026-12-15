//! Minimal support for embedded LSP.
//!
//! Provides Reml runtime types and JSON-RPC helpers for LSP integration.
//! Covers low-level serialization and deserialization and creation of
//! `textDocument/publishDiagnostics` notifications.

use serde::Serialize;
use std::collections::BTreeMap;

use crate::prelude::ensure::DiagnosticSeverity as RuntimeSeverity;
use crate::prelude::ensure::GuardDiagnostic;

/// Collects derived language server information.
pub mod derive;
/// Routes embedded LSP requests.
pub mod embedded;

pub use embedded::{EmbeddedLspRegistry, EmbeddedLspRoute, EmbeddedLspRouteError};

/// Zero-based position.
///
/// Lines and columns start at zero, as in LSP `Position`.
///
/// # Notes
///
/// - Ownership is retained by value.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Position {
    /// The line number.
    pub line: i64,
    /// Column number.
    pub character: i64,
}

/// Range of positions.
///
/// Half-open interval from `start` to `end`.
///
/// # Notes
///
/// - Ownership is retained by value.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Range {
    /// Start position.
    pub start: Position,
    /// End position.
    pub end: Position,
}

/// LSP capability flags.
///
/// Indicates which basic capabilities the server supports.
///
/// # Notes
///
/// - Ownership is retained by value.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LspCapabilities {
    /// Whether completion is supported.
    pub completion: bool,
    /// Whether outlines are supported.
    pub outline: bool,
    /// Whether semantic tokens are supported.
    pub semantic_tokens: bool,
    /// Whether hover is supported.
    pub hover: bool,
}

/// Minimal LSP server representation.
///
/// Stores supported capabilities. Routing and transport are handled separately.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{LspCapabilities, LspServer};
///
/// let capabilities = LspCapabilities {
///     completion: true,
///     hover: true,
///     ..Default::default()
/// };
/// let server = LspServer::new().with_capabilities(capabilities);
/// assert!(server.capabilities().hover);
/// ```
///
/// # Notes
///
/// - Ownership is retained by value.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone)]
pub struct LspServer {
    capabilities: LspCapabilities,
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

impl LspServer {
    /// Creates an empty LSP server.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::LspServer;
    ///
    /// let server = LspServer::new();
    /// assert!(!server.capabilities().completion);
    /// ```
    pub fn new() -> Self {
        Self {
            capabilities: LspCapabilities::default(),
        }
    }

    /// Sets the available capabilities.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::{LspCapabilities, LspServer};
    ///
    /// let capabilities = LspCapabilities {
    ///     completion: true,
    ///     ..Default::default()
    /// };
    /// let server = LspServer::new().with_capabilities(capabilities);
    /// assert!(server.capabilities().completion);
    /// ```
    pub fn with_capabilities(mut self, capabilities: LspCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Returns the available capabilities.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::LspServer;
    ///
    /// let server = LspServer::new();
    /// let _ = server.capabilities();
    /// ```
    pub fn capabilities(&self) -> &LspCapabilities {
        &self.capabilities
    }
}

/// LSP diagnostic severity.
///
/// Minimal set of severity levels corresponding to LSP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

/// LSP diagnostic.
///
/// Holds the essential fields of an LSP `Diagnostic`.
///
/// # Notes
///
/// - Takes ownership of the caller's `message` and `code`.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspDiagnostic {
    /// Diagnostic range.
    pub range: Range,
    /// Diagnostic severity.
    pub severity: DiagnosticSeverity,
    /// Diagnostic message.
    pub message: String,
    /// Diagnostic code.
    pub code: Option<String>,
    /// Related source location and explanatory message.
    pub related_information: Vec<RelatedInformation>,
}

/// LSP diagnostic related information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedInformation {
    /// Document URI of the related location.
    pub uri: String,
    /// Range of the related location.
    pub range: Range,
    /// Message describing the related location.
    pub message: String,
}

/// JSON-RPC message.
///
/// Holds the essential fields shared by LSP notifications and requests.
///
/// # Notes
///
/// - Takes ownership of the caller's `method` and `params`.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonRpcMessage {
    /// The method name.
    pub method: String,
    /// Parameters.
    pub params: BTreeMap<String, String>,
}

/// LSP error.
///
/// Holds decoding errors and unsupported method errors.
///
/// # Notes
///
/// - Takes ownership of the caller's `message`.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspError {
    /// Error kind.
    pub kind: LspErrorKind,
    /// Error message.
    pub message: String,
}

/// LSP error kind.
///
/// Error categories handled by this minimal implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LspErrorKind {
    DecodeFailed,
    UnsupportedMethod,
}

impl LspError {
    /// Builds an error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::{LspError, LspErrorKind};
    ///
    /// let err = LspError::new(LspErrorKind::DecodeFailed, "broken payload");
    /// assert_eq!(err.kind, LspErrorKind::DecodeFailed);
    /// ```
    pub fn new(kind: LspErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Creates a position.
///
/// Clamps negative inputs to zero.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::position;
///
/// let pos = position(3, 5);
/// assert_eq!(pos.line, 3);
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
pub fn position(line: i64, character: i64) -> Position {
    Position {
        line: line.max(0),
        character: character.max(0),
    }
}

/// Converts a UTF-8 byte offset to an LSP position measured in UTF-16 code units.
pub fn utf16_character(line_text: &str, byte_offset: i64) -> Result<i64, LspError> {
    let byte_offset = usize::try_from(byte_offset).map_err(|_| {
        LspError::new(
            LspErrorKind::DecodeFailed,
            "UTF-16変換のbyte offsetは0以上でなければなりません",
        )
    })?;
    let prefix = line_text.get(..byte_offset).ok_or_else(|| {
        LspError::new(
            LspErrorKind::DecodeFailed,
            "UTF-16変換のbyte offsetが文字境界または行長の範囲外です",
        )
    })?;
    i64::try_from(prefix.encode_utf16().count()).map_err(|_| {
        LspError::new(
            LspErrorKind::DecodeFailed,
            "UTF-16 code unit数を表現できません",
        )
    })
}

/// Creates a range of positions.
///
/// Clamps positions to zero or above, as in `position`.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::range;
///
/// let span = range(0, 1, 0, 4);
/// assert_eq!(span.start.line, 0);
/// assert_eq!(span.end.character, 4);
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
pub fn range(start_line: i64, start_char: i64, end_line: i64, end_char: i64) -> Range {
    Range {
        start: position(start_line, start_char),
        end: position(end_line, end_char),
    }
}

/// Creates a diagnostic.
///
/// Initializes `code` to an absent value.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{diagnostic, position, range, DiagnosticSeverity};
///
/// let span = range(0, 0, 0, 1);
/// let diag = diagnostic(span, DiagnosticSeverity::Error, "unexpected token");
/// assert!(diag.code.is_none());
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - Converts the message to an owned `String`.
/// - Access through shared references is thread-safe.
pub fn diagnostic(
    range: Range,
    severity: DiagnosticSeverity,
    message: impl Into<String>,
) -> LspDiagnostic {
    LspDiagnostic {
        range,
        severity,
        message: message.into(),
        code: None,
        related_information: Vec::new(),
    }
}

/// Creates a diagnostic with one related information entry.
pub fn diagnostic_related(
    range: Range,
    severity: DiagnosticSeverity,
    message: impl Into<String>,
    related_uri: impl Into<String>,
    related_range: Range,
    related_message: impl Into<String>,
) -> LspDiagnostic {
    LspDiagnostic {
        range,
        severity,
        message: message.into(),
        code: None,
        related_information: vec![RelatedInformation {
            uri: related_uri.into(),
            range: related_range,
            message: related_message.into(),
        }],
    }
}

/// Converts a `std.errors.diagnostic`-compatible diagnostic to LSP form.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{range, to_lsp};
/// use reml_runtime::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
/// use serde_json::Map;
///
/// let guard = GuardDiagnostic {
///     code: "prelude.ensure_failed",
///     domain: "runtime",
///     severity: DiagnosticSeverity::Error,
///     message: "broken".to_string(),
///     notes: Vec::new(),
///     extensions: Map::new(),
///     audit_metadata: Map::new(),
/// };
/// let span = range(0, 0, 0, 1);
/// let lsp = to_lsp(span, &guard);
/// assert_eq!(lsp.message, "broken");
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - Borrows `diagnostic` and copies the data it needs.
/// - Access through shared references is thread-safe.
pub fn to_lsp(range: Range, diagnostic: &GuardDiagnostic) -> LspDiagnostic {
    LspDiagnostic {
        range,
        severity: diagnostic.severity.into(),
        message: diagnostic.message.clone(),
        code: Some(diagnostic.code.to_string()),
        related_information: Vec::new(),
    }
}

impl From<RuntimeSeverity> for DiagnosticSeverity {
    fn from(severity: RuntimeSeverity) -> Self {
        match severity {
            RuntimeSeverity::Error => Self::Error,
            RuntimeSeverity::Warning => Self::Warning,
            RuntimeSeverity::Info => Self::Information,
            RuntimeSeverity::Hint => Self::Hint,
        }
    }
}

/// Encodes a `textDocument/publishDiagnostics` notification.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{diagnostic, encode_publish, range, DiagnosticSeverity};
///
/// let span = range(0, 0, 0, 1);
/// let diag = diagnostic(span, DiagnosticSeverity::Warning, "note");
/// let json = encode_publish("file:///tmp/example.reml", vec![diag]);
/// assert!(json.contains("publishDiagnostics"));
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - Consumes `diagnostics`.
/// - Access through shared references is thread-safe.
pub fn encode_publish(uri: impl Into<String>, diagnostics: Vec<LspDiagnostic>) -> String {
    let params = PublishParams {
        uri: uri.into(),
        version: None,
        diagnostics: diagnostics.iter().map(LspDiagnosticJson::from).collect(),
        position_encoding: "utf-16",
    };
    let payload = PublishNotification {
        jsonrpc: "2.0",
        method: "textDocument/publishDiagnostics",
        params,
    };
    serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string())
}

/// Encodes a `textDocument/publishDiagnostics` notification with an explicit document version.
pub fn encode_publish_versioned(
    uri: impl Into<String>,
    version: i64,
    diagnostics: Vec<LspDiagnostic>,
) -> String {
    let params = PublishParams {
        uri: uri.into(),
        version: Some(version),
        diagnostics: diagnostics.iter().map(LspDiagnosticJson::from).collect(),
        position_encoding: "utf-16",
    };
    serde_json::to_string(&PublishNotification {
        jsonrpc: "2.0",
        method: "textDocument/publishDiagnostics",
        params,
    })
    .unwrap_or_else(|_| "{}".to_string())
}

/// Decodes a JSON-RPC message.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::decode_message;
///
/// let json = r#"{"method":"initialize","params":{"client":"test"}}"#;
/// let msg = decode_message(json).expect("decode failed");
/// assert_eq!(msg.method, "initialize");
/// ```
///
/// # Errors
///
/// - Returns `LspErrorKind::DecodeFailed` if the input is invalid JSON.
/// - Returns `LspErrorKind::DecodeFailed` if the `method` field is absent.
///
/// # Notes
///
/// - The caller owns the result.
/// - Stores `params` as serialized JSON.
/// - Access through shared references is thread-safe.
pub fn decode_message(payload: impl AsRef<str>) -> Result<JsonRpcMessage, LspError> {
    let value: serde_json::Value = serde_json::from_str(payload.as_ref())
        .map_err(|err| LspError::new(LspErrorKind::DecodeFailed, err.to_string()))?;
    let method = value
        .get("method")
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            LspError::new(
                LspErrorKind::DecodeFailed,
                "method フィールドが見つかりません",
            )
        })?;
    let mut params = BTreeMap::new();
    if let Some(obj) = value.get("params").and_then(|value| value.as_object()) {
        for (key, value) in obj.iter() {
            let value = match value.as_str() {
                Some(text) => text.to_string(),
                None => value.to_string(),
            };
            params.insert(key.clone(), value);
        }
    }
    Ok(JsonRpcMessage {
        method: method.to_string(),
        params,
    })
}

/// LSP diagnostic representation for JSON output.
#[derive(Serialize)]
struct LspDiagnosticJson {
    message: String,
    severity: u8,
    range: Range,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(rename = "relatedInformation")]
    related_information: Vec<RelatedInformationJson>,
}

#[derive(Serialize)]
struct RelatedInformationJson {
    location: RelatedLocationJson,
    message: String,
}

#[derive(Serialize)]
struct RelatedLocationJson {
    uri: String,
    range: Range,
}

impl From<&LspDiagnostic> for LspDiagnosticJson {
    fn from(value: &LspDiagnostic) -> Self {
        Self {
            message: value.message.clone(),
            severity: match value.severity {
                DiagnosticSeverity::Error => 1,
                DiagnosticSeverity::Warning => 2,
                DiagnosticSeverity::Information => 3,
                DiagnosticSeverity::Hint => 4,
            },
            range: value.range,
            code: value.code.clone(),
            related_information: value
                .related_information
                .iter()
                .map(|related| RelatedInformationJson {
                    location: RelatedLocationJson {
                        uri: related.uri.clone(),
                        range: related.range,
                    },
                    message: related.message.clone(),
                })
                .collect(),
        }
    }
}

/// JSON-RPC parameters for `textDocument/publishDiagnostics`.
#[derive(Serialize)]
struct PublishParams {
    uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<i64>,
    diagnostics: Vec<LspDiagnosticJson>,
    #[serde(rename = "positionEncoding")]
    position_encoding: &'static str,
}

/// JSON-RPC notification for `textDocument/publishDiagnostics`.
#[derive(Serialize)]
struct PublishNotification {
    jsonrpc: &'static str,
    method: &'static str,
    params: PublishParams,
}
