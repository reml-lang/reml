#![allow(dead_code)]
//! Shared types for the FRP parser API. See `libraries/std/parse/reference.md` for the standard parser model.
//!
//! Phase 2-5 introduced these public types so parser implementations and callers
//! can use the same `Parser<T>`, `RunConfig`, and `ParseResult` types.

use super::path_syntax::PathSyntaxNode;
use super::{CompatibilitySyntaxOccurrence, ParserTraceEvent};
use crate::diagnostic::{ExpectedToken, FrontendDiagnostic};
use crate::span::Span;
use crate::streaming::{
    PackratCacheEntry, PackratSnapshot, PackratStats, StreamFlowState, StreamMetrics, TraceFrame,
};
use crate::token::Token;
use crate::unicode::UnicodeDetail;
use indexmap::IndexMap;
use reml_runtime_core::config::ResolvedConfigCompatibility;
use serde_json::Value;
use std::str::FromStr;

/// Controls how the parser handles left recursion.
///
/// Selects whether to disable left recursion, enable it, or let the parser decide.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::api::LeftRecursionMode;
/// let mode: LeftRecursionMode = "auto".parse().expect("parse failed");
/// assert_eq!(mode, LeftRecursionMode::Auto);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftRecursionMode {
    /// Disables left recursion.
    Off,
    /// Explicitly enables left recursion.
    On,
    /// Lets the parser decide automatically.
    #[default]
    Auto,
}

impl FromStr for LeftRecursionMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "off" => Ok(LeftRecursionMode::Off),
            "on" => Ok(LeftRecursionMode::On),
            "auto" => Ok(LeftRecursionMode::Auto),
            _ => Err(()),
        }
    }
}

/// Configuration for a parser runner.
///
/// Collects options supplied by callers such as the CLI and language server.
/// Use `Default` for the standard configuration.
///
/// # Notes
///
/// - `RunConfig` owns its settings.
/// - `extensions` holds extension data keyed by namespace.
#[derive(Debug, Clone)]
pub struct RunConfig {
    /// Whether parsing must reach the end of the input.
    pub require_eof: bool,
    /// Whether to enable the packrat cache.
    pub packrat: bool,
    /// How to handle left recursion.
    pub left_recursion: LeftRecursionMode,
    /// Whether to emit a trace.
    pub trace: bool,
    /// Whether to merge warnings.
    pub merge_warnings: bool,
    /// Whether to allow top-level expressions.
    pub allow_top_level_expr: bool,
    /// Whether to accept experimental diagnostics.
    pub ack_experimental_diagnostics: bool,
    /// Whether to include the legacy result.
    pub legacy_result: bool,
    /// Locale for diagnostics and display.
    pub locale: Option<String>,
    /// Extension data keyed by namespace.
    pub extensions: IndexMap<String, Value>,
    /// Compatibility profile resolved during parsing.
    pub config_compat: Option<ResolvedConfigCompatibility>,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            require_eof: false,
            packrat: true,
            left_recursion: LeftRecursionMode::Auto,
            trace: true,
            merge_warnings: true,
            allow_top_level_expr: false,
            ack_experimental_diagnostics: false,
            legacy_result: false,
            locale: None,
            extensions: IndexMap::new(),
            config_compat: None,
        }
    }
}

impl RunConfig {
    /// Returns a new configuration with the namespace updated.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::api::RunConfig;
    /// # use serde_json::json;
    /// let config = RunConfig::default();
    /// let updated = config.with_extension("foo", |_| json!({"enabled": true}));
    /// assert!(updated.extension("foo").is_some());
    /// ```
    pub fn with_extension(
        &self,
        key: impl Into<String>,
        update: impl FnOnce(Option<&Value>) -> Value,
    ) -> Self {
        let mut extensions = self.extensions.clone();
        let key_string = key.into();
        let updated = update(extensions.get(&key_string));
        extensions.insert(key_string, updated);
        let mut next = self.clone();
        next.extensions = extensions;
        next
    }

    /// Replaces the extension data for a namespace.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::api::RunConfig;
    /// # use serde_json::json;
    /// let config = RunConfig::default().insert_extension("foo", json!(1));
    /// assert_eq!(config.extension("foo").unwrap(), &json!(1));
    /// ```
    pub fn insert_extension(mut self, key: impl Into<String>, value: Value) -> Self {
        self.extensions.insert(key.into(), value);
        self
    }

    /// Returns the extension data for the namespace.
    pub fn extension(&self, key: &str) -> Option<&Value> {
        self.extensions.get(key)
    }

    /// Stores the compatibility profile used during parsing.
    pub fn set_config_compat(&mut self, resolved: ResolvedConfigCompatibility) {
        self.config_compat = Some(resolved);
    }

    /// Returns the compatibility profile used during parsing.
    pub fn config_compat(&self) -> Option<&ResolvedConfigCompatibility> {
        self.config_compat.as_ref()
    }
}

/// A view of the parser input, corresponding to `Input` in the specification.
///
/// Holds the source text and the current byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input<'src> {
    /// The entire source text.
    pub source: &'src str,
    /// The current byte offset.
    pub offset: usize,
}

/// An invalid byte offset in an [`Input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputBoundaryError {
    /// The current or advanced offset exceeds the input length.
    OutOfBounds { offset: usize, length: usize },
    /// The current or advanced offset falls within a UTF-8 code point.
    NotCharBoundary { offset: usize },
}

impl<'src> Input<'src> {
    /// Creates an input view at the start of the source.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::api::Input;
    /// let input = Input::new("let x = 1;");
    /// assert_eq!(input.offset, 0);
    /// ```
    pub fn new(source: &'src str) -> Self {
        Self { source, offset: 0 }
    }

    /// Returns the input from the current offset onward.
    ///
    /// # Panics
    ///
    /// Panics if `offset` is out of range or falls within a UTF-8 code point.
    pub fn rest(&self) -> &'src str {
        self.try_rest()
            .expect("Input.offset must be an in-range UTF-8 boundary")
    }

    /// Validates the current offset and returns the remaining input.
    pub fn try_rest(&self) -> Result<&'src str, InputBoundaryError> {
        if self.offset > self.source.len() {
            return Err(InputBoundaryError::OutOfBounds {
                offset: self.offset,
                length: self.source.len(),
            });
        }
        self.source
            .get(self.offset..)
            .ok_or(InputBoundaryError::NotCharBoundary {
                offset: self.offset,
            })
    }

    /// Returns a view advanced by the given number of bytes.
    ///
    /// # Notes
    ///
    /// - The advance is measured in bytes.
    /// - The caller must ensure the resulting offset is in range and at a UTF-8 character boundary.
    pub fn advance(&self, bytes: usize) -> Self {
        self.try_advance(bytes)
            .expect("Input::advance must remain in range and on a UTF-8 boundary")
    }

    /// Advances by the given number of bytes and checks bounds and UTF-8 character boundaries.
    pub fn try_advance(&self, bytes: usize) -> Result<Self, InputBoundaryError> {
        let offset = self
            .offset
            .checked_add(bytes)
            .ok_or(InputBoundaryError::OutOfBounds {
                offset: usize::MAX,
                length: self.source.len(),
            })?;
        if offset > self.source.len() {
            return Err(InputBoundaryError::OutOfBounds {
                offset,
                length: self.source.len(),
            });
        }
        if !self.source.is_char_boundary(offset) {
            return Err(InputBoundaryError::NotCharBoundary { offset });
        }
        Ok(Self {
            source: self.source,
            offset,
        })
    }
}

#[cfg(test)]
mod cycle4_input_tests {
    use super::{Input, InputBoundaryError};

    #[test]
    fn try_advance_distinguishes_out_of_bounds_from_invalid_utf8_boundary() {
        let input = Input::new("éx");
        assert_eq!(
            input.try_advance(1),
            Err(InputBoundaryError::NotCharBoundary { offset: 1 })
        );
        assert_eq!(
            input.try_advance(4),
            Err(InputBoundaryError::OutOfBounds {
                offset: 4,
                length: 3,
            })
        );
        assert_eq!(input.try_advance(2).unwrap().try_rest().unwrap(), "x");
    }

    #[test]
    fn try_rest_returns_error_for_invalid_offset_in_public_fields() {
        let input = Input {
            source: "é",
            offset: 1,
        };
        assert_eq!(
            input.try_rest(),
            Err(InputBoundaryError::NotCharBoundary { offset: 1 })
        );
    }
}

/// Working state for a parser invocation.
///
/// Tracks the input position and diagnostics as parsing proceeds.
#[derive(Debug)]
pub struct State<'src> {
    /// The input view.
    pub input: Input<'src>,
    /// Configuration for this run.
    pub config: RunConfig,
    /// Diagnostics collected so far.
    pub diagnostics: Vec<FrontendDiagnostic>,
    /// Trace frames.
    pub trace: Vec<TraceFrame>,
    /// Reserved for memoization within the parser.
    pub memo: (),
}

/// A parser function callable by the runner.
///
/// Takes a `State` and returns a `Reply`.
pub type Parser<'src, T> = fn(&mut State<'src>) -> Reply<T>;

/// Basic representation of a parse failure.
///
/// Records the failure position, expected tokens, and supplementary information.
#[derive(Debug, Clone)]
pub struct ParseError {
    /// The error position.
    pub at: Span,
    /// Tokens expected at the error position.
    pub expected: Vec<ExpectedToken>,
    /// Context for the failure.
    pub context: Vec<String>,
    /// Whether the parser consumed input.
    pub committed: bool,
    /// Additional notes.
    pub notes: Vec<String>,
    /// Unicode error details.
    pub unicode: Option<UnicodeDetail>,
    /// Span trace of the parse path.
    pub span_trace: Vec<Span>,
}

impl ParseError {
    /// Builds a parse error from a span and the expected tokens.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::api::ParseError;
    /// # use reml_syntax::diagnostic::ExpectedToken;
    /// # use reml_syntax::span::Span;
    /// let error = ParseError::new(Span::new(0, 1), vec![ExpectedToken::eof()]);
    /// assert!(error.expected.len() == 1);
    /// ```
    pub fn new(at: Span, expected: Vec<ExpectedToken>) -> Self {
        Self {
            at,
            expected,
            context: Vec::new(),
            committed: false,
            notes: Vec::new(),
            unicode: None,
            span_trace: Vec::new(),
        }
    }
}

impl<'src> State<'src> {
    /// Creates the parser state from a source and configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::api::{RunConfig, State};
    /// let state = State::new("let x = 1;", RunConfig::default());
    /// assert_eq!(state.input.offset, 0);
    /// ```
    pub fn new(source: &'src str, config: RunConfig) -> Self {
        Self {
            input: Input::new(source),
            config,
            diagnostics: Vec::new(),
            trace: Vec::new(),
            memo: (),
        }
    }

    /// Advances the input to the end of the source.
    pub fn consume_to_end(&mut self) {
        let remaining = self.input.source.len().saturating_sub(self.input.offset);
        self.input = self.input.advance(remaining);
    }

    /// Replaces the collected diagnostics.
    pub fn record_diagnostics(&mut self, diagnostics: Vec<FrontendDiagnostic>) {
        self.diagnostics = diagnostics;
    }

    /// Replaces the span trace.
    pub fn record_span_trace(&mut self, trace: Vec<TraceFrame>) {
        self.trace = trace;
    }
}

/// The result of running a `Parser<T>`, modeled on the specified `Reply` type.
///
/// `Ok` represents a successful parse and `Err` represents a failure.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::api::{Reply, ParseError};
/// # use reml_syntax::diagnostic::ExpectedToken;
/// # use reml_syntax::span::Span;
/// let ok: Reply<i32> = Reply::Ok {
///     value: 42,
///     span: Span::new(0, 2),
///     consumed: true,
/// };
/// let err: Reply<i32> = Reply::Err {
///     error: Box::new(ParseError::new(Span::new(0, 1), vec![ExpectedToken::eof()])),
///     consumed: false,
///     committed: false,
/// };
/// let _ = (ok, err);
/// ```
#[derive(Debug)]
pub enum Reply<T> {
    /// A successful parse.
    Ok {
        /// The parsed value.
        value: T,
        /// The span of the parsed input.
        span: Span,
        /// Whether the parser consumed input.
        consumed: bool,
    },
    /// A failed parse.
    Err {
        /// Details of the failure.
        error: Box<ParseError>,
        /// Whether the parser consumed input.
        consumed: bool,
        /// Whether the failure was committed.
        committed: bool,
    },
}

/// The result a parser runner returns to the CLI or language server.
///
/// Includes the parsed value, diagnostics, trace, and statistics.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::api::{ParseResult, ParseResultInput, RunConfig};
/// let result: ParseResult<()> = ParseResult::new(
///     ParseResultInput {
///         value: None,
///         span: None,
///         diagnostics: Vec::new(),
///         recovered: false,
///         legacy_error: None,
///         farthest_error_offset: None,
///         packrat_cache: None,
///         tokens: Vec::new(),
///         packrat_stats: Default::default(),
///         packrat_snapshot: Default::default(),
///         stream_metrics: Default::default(),
///         span_trace: Vec::new(),
///         stream_flow_state: None,
///         run_config: RunConfig::default(),
///         trace_events: Vec::new(),
///         path_syntax: Vec::new(),
///         compatibility_syntax: Vec::new(),
///     },
/// );
/// let _ = result;
/// ```
#[derive(Debug, Clone)]
pub struct ParseResultInput<T> {
    pub value: Option<T>,
    pub span: Option<Span>,
    pub diagnostics: Vec<FrontendDiagnostic>,
    pub recovered: bool,
    pub legacy_error: Option<ParseError>,
    pub farthest_error_offset: Option<u32>,
    pub packrat_cache: Option<Vec<PackratCacheEntry>>,
    pub tokens: Vec<Token>,
    pub packrat_stats: PackratStats,
    pub packrat_snapshot: PackratSnapshot,
    pub stream_metrics: StreamMetrics,
    pub span_trace: Vec<TraceFrame>,
    pub stream_flow_state: Option<StreamFlowState>,
    pub run_config: RunConfig,
    pub trace_events: Vec<ParserTraceEvent>,
    pub path_syntax: Vec<PathSyntaxNode>,
    pub compatibility_syntax: Vec<CompatibilitySyntaxOccurrence>,
}

#[derive(Debug, Clone)]
pub struct ParseResult<T> {
    /// The parsed value.
    pub value: Option<T>,
    /// The span of the parse result.
    pub span: Option<Span>,
    /// The diagnostics emitted during parsing.
    pub diagnostics: Vec<FrontendDiagnostic>,
    /// Whether the parser recovered from an error.
    pub recovered: bool,
    /// The error in the legacy format.
    pub legacy_error: Option<ParseError>,
    /// Byte offset of the furthest error.
    pub farthest_error_offset: Option<u32>,
    /// Contents of the packrat cache.
    pub packrat_cache: Option<Vec<PackratCacheEntry>>,
    /// Tokens found during parsing.
    pub tokens: Vec<Token>,
    pub(crate) interpolation_tokens: Vec<Token>,
    /// Packrat cache statistics.
    pub packrat_stats: PackratStats,
    /// Snapshot of the packrat cache.
    pub packrat_snapshot: PackratSnapshot,
    /// Streaming statistics.
    pub stream_metrics: StreamMetrics,
    /// Span trace.
    pub span_trace: Vec<TraceFrame>,
    /// Streaming flow state.
    pub stream_flow_state: Option<StreamFlowState>,
    /// Configuration used for this run.
    pub run_config: RunConfig,
    /// Parser trace events.
    pub trace_events: Vec<ParserTraceEvent>,
    /// Lossless syntax index for paths and member separators.
    pub path_syntax: Vec<PathSyntaxNode>,
    /// Compatibility spellings outside paths, with their shared profile identity.
    pub compatibility_syntax: Vec<CompatibilitySyntaxOccurrence>,
}

impl<T> ParseResult<T> {
    /// Builds a parse result.
    ///
    /// # Notes
    ///
    /// - The result takes ownership of its input.
    /// - Set `value` to `None` when there is no parsed value.
    pub fn new(input: ParseResultInput<T>) -> Self {
        let ParseResultInput {
            value,
            span,
            diagnostics,
            recovered,
            legacy_error,
            farthest_error_offset,
            packrat_cache,
            tokens,
            packrat_stats,
            packrat_snapshot,
            stream_metrics,
            span_trace,
            stream_flow_state,
            run_config,
            trace_events,
            path_syntax,
            compatibility_syntax,
        } = input;
        Self {
            value,
            span,
            diagnostics,
            recovered,
            legacy_error,
            farthest_error_offset,
            packrat_cache,
            tokens,
            interpolation_tokens: Vec::new(),
            packrat_stats,
            packrat_snapshot,
            stream_metrics,
            span_trace,
            stream_flow_state,
            run_config,
            trace_events,
            path_syntax,
            compatibility_syntax,
        }
    }
}

/// The result of a partial parse, with its remaining input.
///
/// Returns the parsed result together with any unconsumed input.
#[derive(Debug, Clone)]
pub struct ParseResultWithRest<T> {
    /// The parse result.
    pub result: ParseResult<T>,
    /// Any unconsumed input.
    pub rest: Option<String>,
}
