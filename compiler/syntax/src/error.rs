//! Error types produced by the frontend.
//!
//! Represents lexer and parser failures in a common form for diagnostics.
//! Also records whether processing can continue after the error.

use crate::{span::Span, unicode::UnicodeDetail};

/// Whether the frontend can recover from an error.
///
/// Communicates the decision to continue parsing to the diagnostics layer.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recoverability {
    /// Report the diagnostic and attempt to continue.
    Recoverable,
    /// Stop further processing.
    Fatal,
}

/// Kind of frontend error.
///
/// Stores phase-specific failure information for building diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrontendErrorKind {
    /// An unknown token found by the lexer.
    UnknownToken { span: Span },
    /// A token expected by the parser is missing.
    MissingToken { expected: String, span: Span },
    /// Invalid syntax or structure.
    UnexpectedStructure {
        /// The message shown in the diagnostic.
        message: String,
        /// The span, if the location is known.
        span: Option<Span>,
        /// Details of a Unicode error, if present.
        unicode: Option<UnicodeDetail>,
    },
    /// A possible implementation bug, such as inconsistent packrat cache state.
    InternalState { message: String },
}

/// Common frontend error representation.
///
/// Combines an error kind with its recoverability.
#[derive(Debug, Clone)]
pub struct FrontendError {
    /// The error kind.
    pub kind: FrontendErrorKind,
    /// Whether processing can continue.
    pub recoverability: Recoverability,
}

impl FrontendError {
    /// Creates an error from its kind and recoverability.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::error::{FrontendError, FrontendErrorKind, Recoverability};
    /// use reml_syntax::span::Span;
    ///
    /// let kind = FrontendErrorKind::UnknownToken { span: Span::new(0, 1) };
    /// let error = FrontendError::new(kind, Recoverability::Recoverable);
    /// assert_eq!(error.recoverability, Recoverability::Recoverable);
    /// ```
    pub fn new(kind: FrontendErrorKind, recoverability: Recoverability) -> Self {
        Self {
            kind,
            recoverability,
        }
    }

    /// Returns the message used for diagnostics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::error::{FrontendError, FrontendErrorKind, Recoverability};
    /// use reml_syntax::span::Span;
    ///
    /// let kind = FrontendErrorKind::MissingToken {
    ///     expected: ";".to_string(),
    ///     span: Span::new(4, 5),
    /// };
    /// let error = FrontendError::new(kind, Recoverability::Recoverable);
    /// assert!(error.message().contains("`;`"));
    /// ```
    pub fn message(&self) -> String {
        match &self.kind {
            FrontendErrorKind::UnknownToken { .. } => "未定義のトークンを検出しました".to_string(),
            FrontendErrorKind::MissingToken { expected, .. } => {
                format!("`{expected}` が必要ですが別の入力が検出されました")
            }
            FrontendErrorKind::UnexpectedStructure { message, .. } => message.clone(),
            FrontendErrorKind::InternalState { message } => {
                format!("内部状態エラー: {message}")
            }
        }
    }
}
