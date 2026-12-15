//! Parser combinators and supporting types for Reml.

use super::cst::{CstBuilder, CstNode, CstOutput, Token as CstToken, Trivia, TriviaKind};
use super::embedded::{
    acquire_embedded_execution, shift_position, ContextBridge, EmbeddedDslGraph, EmbeddedDslSpec,
    EmbeddedMode, EmbeddedNode,
};
use super::meta::{normalize_doc, ObservedToken, ParseMetaRegistry, ParserMetaKind};
use super::op_builder::FixitySymbol;
use crate::lsp::EmbeddedLspRegistry;
use crate::prelude::ensure::{DiagnosticNote, DiagnosticSeverity, GuardDiagnostic};
use crate::run_config::{LeftRecursionStrategy, RunConfig};
use crate::text::{Str, String as TextString};
use once_cell::sync::Lazy;
use regex::Regex;
use reml_text_core::is_bidi_control;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::fmt;
#[cfg(test)]
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use unicode_ident::{is_xid_continue, is_xid_start};
use unicode_normalization::{is_nfc_quick, IsNormalized};

#[cfg(feature = "metrics")]
use crate::diagnostics::apply_dsl_metadata;

#[cfg(not(feature = "metrics"))]
use dsl_metadata::apply_dsl_metadata;

mod alternation;
mod auto_whitespace;
mod batch_result;
mod block_synchronization;
mod bounded_repetition;
mod chain_left;
mod chain_right;
#[cfg(test)]
mod choice_construction_tests;
mod commit_point;
mod configuration_codec;
mod constant_failure;
mod constant_success;
mod cut_execution;
mod diagnostic_model;
mod documented;
mod dsl_context;
#[cfg(not(feature = "metrics"))]
mod dsl_metadata;
mod embedded_execution;
mod end_of_input;
mod expression_execution;
mod expression_fixity;
mod expression_infix;
mod expression_level;
mod expression_nonassoc;
mod expression_space;
mod expression_ternary;
mod expression_unary;
mod guard_projection;
mod identifier_model;
mod identifier_parser;
mod input_model;
mod input_progress;
mod insert_recovery;
mod keyword_parser;
mod labelled;
mod layout_state;
mod layout_token;
mod left_recursion_log;
mod left_recursion_state;
mod lex_configuration;
mod lexeme_parser;
mod lexical_space;
mod memo_execution;
mod memo_storage;
mod named_rule;
mod negative_peek;
mod operator_configuration;
mod optional_execution;
mod peek;
mod profile_observation;
#[path = "../../../../../runtime/hosts/io/src/parse_profile.rs"]
mod profile_output;
#[cfg(test)]
mod projection_delegate_tests;
#[cfg(test)]
mod public_wrapper_tests;
mod recover_configuration;
mod recovery;
mod repetition_one;
mod repetition_zero;
mod reply_model;
mod resource_budget;
mod runner_protocol;
mod separated;
mod separated_one;
mod sequence_bind;
mod sequence_pair;
mod space_scope;
mod span_pair;
#[cfg(test)]
mod state_field_protocol_tests;
mod state_initialization;
mod state_snapshot;
mod symbol_parser;
mod synchronization;
mod till;
mod token_recording;
#[cfg(test)]
mod trace_delegate_tests;
mod value_transformation;
mod whitespace_parser;

#[cfg(test)]
use lex_configuration::TYPED_LEX_SPACES;

use state_snapshot::ParseStateSnapshot;

/// Packrat memoization key.
pub type MemoKey = (ParserId, usize);

/// Binds the whitespace parser owned by a typed `LexProfile` to the stable ID in RunConfig.
pub(crate) fn register_typed_lex_space(parser: Parser<()>) -> ParserId {
    lex_configuration::register(parser)
}

/// Error message used for left-recursion detection.
pub const LEFT_RECURSION_MESSAGE: &str = "left recursion";

/// Type-erased value stored by packrat memoization.
/// The public alias stays at the canonical entry point. memo_storage and memo_execution own and look up the values.
pub type MemoEntry = Box<dyn Any + Send + Sync>;

/// Packrat memoization table.
pub type MemoTable = HashMap<MemoKey, MemoEntry>;

/// Computes how many input bytes a Reply consumed.
fn reply_progress<T>(reply: &Reply<T>, start_offset: usize) -> usize {
    reply_model::progress(reply, start_offset)
}

/// Caches the setting for left-recursion logging.
static LEFT_RECURSION_LOG_ENABLED: OnceLock<bool> = OnceLock::new();

/// Checks whether left-recursion logging is enabled.
fn left_recursion_log_enabled() -> bool {
    left_recursion_log::enabled(&LEFT_RECURSION_LOG_ENABLED)
}

/// Formats left-recursion logs only when enabled.
fn left_recursion_log_with<F>(message: F)
where
    F: FnOnce() -> String,
{
    left_recursion_log::emit(left_recursion_log_enabled(), message)
}

/// Builds a short label from the metadata for a parser ID.
fn left_recursion_meta_label(state: &ParseState, id: ParserId) -> String {
    left_recursion_log::meta_label(state.meta_registry(), id)
}

/// Parser identifier used in diagnostics and packrat keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParserId(u32);

impl ParserId {
    /// Creates a new identifier. Use `from_raw` when an operation such as `rule` requires a fixed identifier.
    pub fn fresh() -> Self {
        static NEXT_ID: AtomicU32 = AtomicU32::new(1);
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    /// Wraps an identifier assigned by the caller.
    pub fn from_raw(value: u32) -> Self {
        Self(value)
    }

    /// Returns the raw identifier.
    pub fn as_u32(self) -> u32 {
        self.0
    }
}

/// Current input position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPosition {
    /// Byte offset from the start of the input.
    pub byte: usize,
    /// One-based line number.
    pub line: usize,
    /// One-based column number.
    pub column: usize,
}

impl From<reml_parse_plan::lexer::SourcePosition> for InputPosition {
    fn from(position: reml_parse_plan::lexer::SourcePosition) -> Self {
        Self {
            byte: position.byte,
            line: position.line,
            column: position.column,
        }
    }
}

/// Input view that shares the text through Arc and advances its own offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// Shared input string.
    source: Arc<str>,
    /// Current byte offset.
    byte_offset: usize,
    /// Current line number.
    line: usize,
    /// Current column number.
    column: usize,
}

impl Input {
    /// Creates an input view from a string.
    pub fn new(source: impl AsRef<str>) -> Self {
        Self::from_arc_str(Arc::<str>::from(source.as_ref()))
    }

    /// Creates an input view from a shared string.
    pub fn from_arc_str(source: Arc<str>) -> Self {
        Self {
            source,
            byte_offset: 0,
            line: 1,
            column: 1,
        }
    }

    /// Borrows the remaining input, returning None if the offset is outside a UTF-8 boundary.
    pub fn remaining_checked(&self) -> Option<&str> {
        self.source.get(self.byte_offset..)
    }

    /// Borrows the remaining input and panics if the offset is outside a UTF-8 boundary.
    pub fn remaining(&self) -> &str {
        self.remaining_checked().expect(
            "Input.byte_offset が UTF-8 境界ではありません（Input::advance の誤用の可能性）",
        )
    }

    /// Returns whether the input is empty.
    pub fn is_empty(&self) -> bool {
        self.byte_offset >= self.source.len()
    }

    /// Returns the current position as an `InputPosition`.
    pub fn position(&self) -> InputPosition {
        InputPosition {
            byte: self.byte_offset,
            line: self.line,
            column: self.column,
        }
    }

    /// Returns the byte offset.
    pub fn byte_offset(&self) -> usize {
        self.byte_offset
    }

    /// Returns the line number.
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns the column number.
    pub fn column(&self) -> usize {
        self.column
    }

    /// Returns a new view advanced by the given number of bytes.
    pub fn advance(&self, bytes: usize) -> Self {
        input_progress::advance(self, bytes)
    }

    /// Creates a span from the current position to the given input position.
    pub fn span_to(&self, end: &Input) -> Span {
        Span::new(self.position(), end.position())
    }
}

/// Range in the input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// Start position.
    pub start: InputPosition,
    /// End position.
    pub end: InputPosition,
}

impl Span {
    /// Creates a span from its start and end positions.
    pub fn new(start: InputPosition, end: InputPosition) -> Self {
        Self { start, end }
    }
}

/// Creates an empty span at the current position.
fn empty_span(input: &Input) -> Span {
    let pos = input.position();
    Span::new(pos, pos)
}

/// Creates a span between two input views.
fn span_from_inputs(start: &Input, end: &Input) -> Span {
    Span::new(start.position(), end.position())
}

/// Returns the text covered by the span.
fn slice_input_text(start: &Input, end: &Input) -> Option<TextString> {
    input_model::slice(&start.source, start.byte_offset, end.byte_offset)
}

/// Derives a stable ParserId from the rule name.
fn parser_id_from_name(name: &str) -> ParserId {
    input_model::named_id(name)
}

/// Regular expression for matching extended pictographic characters.
static EXTENDED_PICTOGRAPHIC_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\p{Extended_Pictographic}$").expect("emoji regex init failed"));
/// Regular expression for matching Emoji_Component.
static EMOJI_COMPONENT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\p{Emoji_Component}$").expect("emoji regex init failed"));

/// Basic identifier continuation check.
fn is_ident_start(ch: char, profile: IdentifierProfile) -> bool {
    identifier_model::is_ident_start(ch, profile)
}

/// Checks whether the character can continue an identifier.
fn is_ident_continue(ch: char, profile: IdentifierProfile) -> bool {
    identifier_model::is_ident_continue(ch, profile)
}

/// Checks the Unicode Extended_Pictographic property.
fn is_extended_pictographic(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    EXTENDED_PICTOGRAPHIC_RE.is_match(s)
}

/// Checks the Unicode Emoji_Component property.
fn is_emoji_component(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    EMOJI_COMPONENT_RE.is_match(s)
}

/// Checks whether the input is normalized to NFC.
fn is_nfc_char(ch: char) -> bool {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    matches!(is_nfc_quick(s.chars()), IsNormalized::Yes)
}

/// Layout profile for the offside rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutProfile {
    /// Layout token for an indent.
    pub indent_token: String,
    /// Layout token for a dedent.
    pub dedent_token: String,
    /// Layout token for a line break.
    pub newline_token: String,
    /// Whether to enable the offside rule.
    pub offside: bool,
    /// Whether indentation may mix tabs and spaces.
    pub allow_mixed_tabs: bool,
}

impl Default for LayoutProfile {
    fn default() -> Self {
        Self {
            indent_token: "<indent>".to_string(),
            dedent_token: "<dedent>".to_string(),
            newline_token: "<newline>".to_string(),
            offside: false,
            allow_mixed_tabs: false,
        }
    }
}

/// Configuration for automatic whitespace handling.
/// This canonical value owns the profile parser and layout. auto_whitespace executes the strategy.
#[derive(Clone, Debug)]
pub struct AutoWhitespaceConfig {
    /// Whitespace parser from the lex profile. If absent, uses RunConfig or the active space parser.
    pub profile: Option<Parser<()>>,
    /// Layout profile for the offside rule.
    pub layout: Option<LayoutProfile>,
    /// Selects whether to prefer RunConfig, force the profile, or disable the RunConfig bridge.
    pub strategy: AutoWhitespaceStrategy,
}

impl Default for AutoWhitespaceConfig {
    fn default() -> Self {
        Self {
            profile: None,
            layout: None,
            strategy: AutoWhitespaceStrategy::PreferRunConfig,
        }
    }
}

/// Strategy for automatic whitespace handling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoWhitespaceStrategy {
    /// Prefers RunConfig.extensions["lex"] and uses the profile if it is absent.
    PreferRunConfig,
    /// Forces the profile regardless of RunConfig.
    ForceProfile,
    /// Disables the lex bridge and uses only the active space parser or profile.
    NoLexBridge,
}

/// Metrics collected during parsing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParserProfile {
    /// Packrat cache hits.
    pub packrat_hits: u64,
    /// Packrat cache misses.
    pub packrat_misses: u64,
    /// Number of backtracks.
    pub backtracks: u64,
    /// Number of recoveries.
    pub recoveries: u64,
    /// Number of times the left-recursion guard fires.
    pub left_recursion_guard_hits: u64,
    /// Number of entries in the memoization table.
    pub memo_entries: usize,
}

impl ParserProfile {
    /// Converts the metrics to a JSON-compatible value.
    pub fn to_json(&self) -> Value {
        profile_observation::to_json(self)
    }
}

/// Lightweight metrics collector for observing parse runs.
#[derive(Clone, Debug)]
struct ParseObserver {
    profile: ParserProfile,
    enabled: bool,
    profile_output: Option<PathBuf>,
}

/// Configuration for capturing a ParseProfile.
#[derive(Default)]
struct ParseProfileConfig {
    enabled: bool,
    profile_output: Option<PathBuf>,
}

/// Gets the profile settings from RunConfig.
fn decode_profile_config(run_config: &RunConfig) -> ParseProfileConfig {
    configuration_codec::profile(run_config)
}

/// Checks whether RunConfig enables CST output.
fn decode_cst_mode(run_config: &RunConfig) -> bool {
    configuration_codec::cst(run_config)
}

/// Creates a RunConfig with CST output enabled.
fn enable_cst_config(run_config: &RunConfig) -> RunConfig {
    configuration_codec::enable_cst(run_config)
}

/// Mode for error recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum RecoverMode {
    /// Disables recovery.
    #[default]
    Off,
    /// Collects recovery information.
    Collect,
}

/// Stores recovery settings.
#[derive(Clone, Debug, Default)]
struct RecoverConfig {
    mode: RecoverMode,
    sync_tokens: Vec<String>,
    max_diagnostics: Option<usize>,
    max_resync_bytes: Option<usize>,
    max_recoveries: Option<usize>,
    notes: bool,
}

/// Gets recovery settings from RunConfig.
fn decode_recover_config(run_config: &RunConfig) -> RecoverConfig {
    recover_configuration::decode(run_config)
}

/// Identifier profile derived from `RunConfig.extensions["lex"].identifier_profile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentifierProfile {
    /// Uses Unicode identifier rules.
    Unicode,
    /// Uses ASCII-compatible identifier rules.
    AsciiCompat,
}

impl IdentifierProfile {
    /// Determines the identifier profile from RunConfig.
    fn from_run_config(cfg: &RunConfig) -> Self {
        identifier_model::from_extension(cfg.extensions.get("lex"))
    }

    /// Validates one identifier character.
    fn validate_char(&self, ch: char) -> Result<(), &'static str> {
        identifier_model::validate_char(ch)
    }
}

/// Unary operator type used by the precedence builder.
pub type UnaryOp<T> = Arc<dyn Fn(T) -> T + Send + Sync + 'static>;
/// Binary operator type used by the precedence builder.
pub type BinaryOp<T> = Arc<dyn Fn(T, T) -> T + Send + Sync + 'static>;
/// Ternary operator builder type used by the precedence builder.
pub type TernaryBuild<T> = Arc<dyn Fn(T, T, T) -> T + Send + Sync + 'static>;

/// Parts of a ternary operator.
#[derive(Clone)]
pub struct TernaryOp<T> {
    /// Parser for the opening operator token.
    pub head: Parser<()>,
    /// Parser for the middle operator token.
    pub mid: Parser<()>,
    /// Function that combines the ternary operator operands.
    pub build: TernaryBuild<T>,
}

/// Operator level configuration.
/// This canonical value owns six ordered operator lists. Cloning follows the existing Vec, Parser, and Arc contracts.
/// The expression modules handle execution, fixity, and whitespace without adding state to this type.
#[derive(Clone)]
pub struct ExprOpLevel<T> {
    /// Prefix unary operator list.
    pub prefix: Vec<Parser<UnaryOp<T>>>,
    /// Postfix unary operator list.
    pub postfix: Vec<Parser<UnaryOp<T>>>,
    /// Left-associative binary operator list.
    pub infixl: Vec<Parser<BinaryOp<T>>>,
    /// Right-associative binary operator list.
    pub infixr: Vec<Parser<BinaryOp<T>>>,
    /// Non-associative binary operator list.
    pub infixn: Vec<Parser<BinaryOp<T>>>,
    /// Ternary operator list.
    pub ternary: Vec<TernaryOp<T>>,
}

impl<T: Clone + Send + Sync + 'static> ExprOpLevel<T> {
    /// Returns a new level with the whitespace parser applied to each operator.
    fn with_space(&self, space: &Option<Parser<()>>) -> Self {
        expression_space::decorate(self, space)
    }

    /// Splits the operator level by fixity.
    fn split_by_fixity(&self) -> Vec<(FixitySymbol, ExprOpLevel<T>)> {
        expression_fixity::split(self)
    }
}

impl<T> Default for ExprOpLevel<T> {
    fn default() -> Self {
        Self {
            prefix: Vec::new(),
            postfix: Vec::new(),
            infixl: Vec::new(),
            infixr: Vec::new(),
            infixn: Vec::new(),
            ternary: Vec::new(),
        }
    }
}

/// Commit style for the precedence builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExprCommit {
    /// Preserves the operator's commit behavior.
    Preserve,
    /// Treats the operator as committed.
    CommitOperators,
}

/// Precedence builder configuration.
#[derive(Clone)]
pub struct ExprBuilderConfig {
    /// Whitespace parser applied to operators.
    pub space: Option<Parser<()>>,
    /// Diagnostic label for operands.
    pub operand_label: Option<String>,
    /// Specifies the commit behavior.
    pub commit_style: ExprCommit,
}

impl Default for ExprBuilderConfig {
    fn default() -> Self {
        Self {
            space: None,
            operand_label: None,
            commit_style: ExprCommit::Preserve,
        }
    }
}

/// Operator table override settings.
use operator_configuration::OperatorTableOverride;

/// Gets the operator table override from RunConfig.
fn decode_operator_table_override(run_config: &RunConfig) -> Option<OperatorTableOverride> {
    operator_configuration::decode(run_config.extensions.get("parse"))
}

/// Reorders operator levels by fixity.
fn reorder_levels<T: Clone + Send + Sync + 'static>(
    levels: &[ExprOpLevel<T>],
    override_fixities: &[FixitySymbol],
) -> Vec<ExprOpLevel<T>> {
    operator_configuration::reorder(levels, override_fixities)
}

/// Combines an array of parsers into a choice.
fn choice_ops<T: Clone + Send + Sync + 'static>(ops: &[Parser<T>]) -> Option<Parser<T>> {
    expression_level::choose(ops)
}

/// Builds a parser that applies prefix and postfix operators.
fn apply_prefix_postfix<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    prefix: Option<Parser<UnaryOp<T>>>,
    postfix: Option<Parser<UnaryOp<T>>>,
) -> Parser<T> {
    expression_unary::build(term, prefix, postfix)
}

/// Builds a parser for non-associative infix operators.
fn infix_nonassoc<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<BinaryOp<T>>,
) -> Parser<T> {
    expression_nonassoc::build(term, op)
}

/// Combines the operators at one level into a parser.
fn build_level<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    level: &ExprOpLevel<T>,
    commit: ExprCommit,
) -> Parser<T> {
    expression_level::build(term, level, commit)
}

/// Builds a parser that includes ternary operators.
fn apply_ternary<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<TernaryOp<T>>,
) -> Parser<T> {
    expression_ternary::build(term, op)
}

/// Precedence builder equivalent to `makeExprParser`.
///
/// Builds an expression parser from an atom parser and operator levels, applying
/// the operator table and commit overrides from RunConfig.
pub fn expr_builder<T: Clone + Send + Sync + 'static>(
    atom: Parser<T>,
    levels: Vec<ExprOpLevel<T>>,
    config: ExprBuilderConfig,
) -> Parser<T> {
    Parser::new(move |state| {
        expression_execution::execute(
            config.commit_style,
            &config.space,
            &atom,
            &levels,
            false,
            state,
        )
    })
}

pub(super) fn typed_expr_builder<T: Clone + Send + Sync + 'static>(
    atom: Parser<T>,
    levels: Vec<ExprOpLevel<T>>,
    config: ExprBuilderConfig,
) -> Parser<T> {
    Parser::new(move |state| {
        expression_execution::execute(
            config.commit_style,
            &config.space,
            &atom,
            &levels,
            true,
            state,
        )
    })
}

/// Builds a lex whitespace parser from RunConfig.
fn lex_uses_ascii_compat(run_config: &RunConfig) -> bool {
    lex_configuration::ascii_profile(run_config.extensions.get("lex"))
}

fn decode_lex_space(run_config: &RunConfig) -> Option<Parser<()>> {
    lex_configuration::decode_space(run_config)
}

/// Determines indentation width and whether tabs and spaces are mixed.
fn count_indent(input: &str, allow_mixed_tabs: bool) -> (usize, bool, usize) {
    layout_state::scan_indent(input, allow_mixed_tabs)
}

/// Builds a layout profile from RunConfig.
fn decode_layout_profile(run_config: &RunConfig) -> Option<LayoutProfile> {
    configuration_codec::layout(run_config)
}

/// Parse error structure.
/// This canonical value owns the message, expected items, recovery and embedding data, and extensions.
/// Builder methods consume self and update only their target fields, preserving duplicates and evaluation and assignment order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// User-facing error message.
    pub message: String,
    /// Input position where the error occurred.
    pub position: InputPosition,
    /// Origin DSL identifier for embedded inputs.
    pub source_dsl: Option<String>,
    /// Additional metadata from an embedded DSL.
    pub embedded_metadata: Option<EmbeddedDiagnosticMetadata>,
    /// Expected tokens.
    pub expected_tokens: Vec<String>,
    /// Recovery information.
    pub recover: Option<RecoverMeta>,
    /// Suggested fixes.
    pub fixits: Vec<ParseFixIt>,
    /// Supplemental notes.
    pub notes: Vec<String>,
    /// Diagnostic code.
    pub code: Option<&'static str>,
    /// Additional extension data.
    pub extensions: Map<String, Value>,
}

/// Metadata for diagnostics from embedded DSLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedDiagnosticMetadata {
    /// Span of the embedded block.
    pub span: Span,
    /// Parent DSL identifier.
    pub parent_id: Option<String>,
    /// Graph connecting parent and child DSLs.
    pub graph: EmbeddedDslGraph,
    /// Embedded execution mode.
    pub mode: String,
    /// Opening boundary token.
    pub start: String,
    /// Closing boundary token.
    pub end: String,
}

impl ParseError {
    /// Creates a parse error from a message and position.
    pub fn new(message: impl Into<String>, position: InputPosition) -> Self {
        Self {
            message: message.into(),
            position,
            source_dsl: None,
            embedded_metadata: None,
            expected_tokens: Vec::new(),
            recover: None,
            fixits: Vec::new(),
            notes: Vec::new(),
            code: None,
            extensions: Map::new(),
        }
    }

    /// Attaches a DSL identifier.
    pub fn with_source_dsl(mut self, dsl_id: impl Into<String>) -> Self {
        self.source_dsl = Some(dsl_id.into());
        self
    }

    /// Attaches metadata for an embedded DSL.
    pub fn with_embedded_metadata(
        mut self,
        span: Span,
        parent_id: Option<String>,
        graph: EmbeddedDslGraph,
        mode: impl Into<String>,
        start: impl Into<String>,
        end: impl Into<String>,
    ) -> Self {
        self.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
            span,
            parent_id,
            graph,
            mode: mode.into(),
            start: start.into(),
            end: end.into(),
        });
        self
    }

    /// Adds an expected token.
    pub fn with_expected_tokens(
        mut self,
        tokens: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.expected_tokens
            .extend(tokens.into_iter().map(Into::into));
        self
    }

    /// Attaches recovery metadata.
    pub fn with_recover(mut self, meta: RecoverMeta) -> Self {
        self.recover = Some(meta);
        self
    }

    /// Adds a suggested fix.
    pub fn with_fixit(mut self, fixit: ParseFixIt) -> Self {
        self.fixits.push(fixit);
        self
    }

    /// Adds a note.
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Attaches a diagnostic code.
    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    /// Attaches extension data.
    pub fn with_extension(mut self, key: impl Into<String>, value: Value) -> Self {
        self.extensions.insert(key.into(), value);
        self
    }
    /// Converts the error to a `GuardDiagnostic`.
    pub fn to_guard_diagnostic(&self) -> GuardDiagnostic {
        guard_projection::from_error(self)
    }
}

/// Additional information about numeric overflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumericOverflowInfo {
    /// Minimum allowed value, represented as a string.
    pub min: String,
    /// Maximum allowed value, represented as a string.
    pub max: String,
    /// Label of the target numeric type.
    pub target: String,
}

/// Creates a parse error for numeric overflow.
pub fn numeric_overflow_error(
    span: Span,
    digits: &str,
    info: NumericOverflowInfo,
    radix: u8,
) -> ParseError {
    let numeric = diagnostic_model::overflow_fields(radix, &info);
    ParseError::new(format!("numeric overflow: {digits}"), span.start)
        .with_code("parser.number.overflow")
        .with_note(format!("min: {}", info.min))
        .with_note(format!("max: {}", info.max))
        .with_extension("numeric", Value::Object(numeric))
}

/// Creates a parse error for an invalid numeric literal.
pub fn numeric_parse_error(span: Span, repr: &str, cause: impl Into<String>) -> ParseError {
    let numeric = diagnostic_model::invalid_fields(cause);
    ParseError::new(format!("invalid numeric literal: {repr}"), span.start)
        .with_code("parser.number.invalid")
        .with_extension("numeric", Value::Object(numeric))
}

/// Suggested fix for a parse error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseFixIt {
    /// Suggests inserting the given token.
    InsertToken { token: String },
}

impl ParseFixIt {
    /// Converts the suggested fix to JSON.
    fn to_json(&self) -> Value {
        match self {
            Self::InsertToken { token } => json!({
                "kind": "insert_token",
                "token": token,
            }),
        }
    }
}

/// Kind of recovery action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoverAction {
    /// Uses the default recovery procedure.
    Default,
    /// Skips input to a synchronization point.
    Skip,
    /// Inserts a token and resumes.
    Insert,
    /// Resumes with contextual information.
    Context,
}

impl RecoverAction {
    /// Returns the identifier for the recovery action.
    fn as_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Skip => "skip",
            Self::Insert => "insert",
            Self::Context => "context",
        }
    }
}

/// Recovery metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoverMeta {
    /// Recovery mode, such as collect.
    pub mode: Option<String>,
    /// Recovery action that ran.
    pub action: Option<RecoverAction>,
    /// Synchronization token information.
    pub sync: Option<String>,
    /// Inserted token information.
    pub inserted: Option<String>,
    /// Recovery context.
    pub context: Option<String>,
}

impl RecoverMeta {
    /// Creates recovery metadata for collect mode.
    pub fn collect(action: RecoverAction) -> Self {
        Self {
            mode: Some("collect".into()),
            action: Some(action),
            sync: None,
            inserted: None,
            context: None,
        }
    }

    /// Attaches synchronization token information.
    pub fn with_sync(mut self, sync: Option<String>) -> Self {
        self.sync = sync;
        self
    }

    /// Attaches inserted token information.
    pub fn with_inserted(mut self, inserted: impl Into<String>) -> Self {
        self.inserted = Some(inserted.into());
        self
    }

    /// Attaches context information.
    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
}

/// Reply returned by a parser, with explicit consumption and commit flags.
#[derive(Clone, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "Reply keeps ParseError inline on the parser hot path; boxing is a separately measured performance decision"
)]
pub enum Reply<T> {
    Ok {
        /// Parsed value.
        value: T,
        /// Span of the consumed input.
        span: Span,
        /// Whether input was consumed.
        consumed: bool,
        /// Whether parsing committed.
        committed: bool,
        /// Remaining input.
        rest: Input,
    },
    Err {
        /// Parse error.
        error: ParseError,
        /// Whether input was consumed.
        consumed: bool,
        /// Whether parsing committed.
        committed: bool,
    },
}

/// Result returned by a parser runner.
/// Owns the value, diagnostics, and legacy error without borrowing the shared State.
/// When constructing an error, clones it once into diagnostics and moves the original into the legacy field if enabled.
#[derive(Clone, Debug)]
pub struct ParseResult<T> {
    /// Value on success.
    pub value: Option<T>,
    /// Span on success.
    pub span: Option<Span>,
    /// Collected diagnostics.
    pub diagnostics: Vec<ParseError>,
    /// Whether recovery occurred.
    pub recovered: bool,
    /// Legacy compatibility error, included when enabled.
    pub legacy_error: Option<ParseError>,
    /// Parse metrics.
    pub profile: Option<ParserProfile>,
}

impl<T> ParseResult<T> {
    /// Creates a ParseResult from a successful value.
    pub fn from_value(value: T, span: Span) -> Self {
        Self {
            value: Some(value),
            span: Some(span),
            diagnostics: Vec::new(),
            recovered: false,
            legacy_error: None,
            profile: None,
        }
    }

    /// Creates a ParseResult from an error.
    pub fn from_error(error: ParseError, legacy_result: bool) -> Self {
        Self {
            value: None,
            span: None,
            diagnostics: vec![error.clone()],
            recovered: false,
            legacy_error: legacy_result.then_some(error),
            profile: None,
        }
    }

    /// Adds diagnostics to the result.
    pub fn extend_diagnostics(&mut self, diagnostics: Vec<ParseError>) {
        self.diagnostics.extend(diagnostics);
    }

    /// Returns diagnostics converted to GuardDiagnostic values.
    pub fn guard_diagnostics(&self) -> Vec<GuardDiagnostic> {
        reply_model::guard_errors(&self.diagnostics)
    }
}

/// Parser consisting of a `ParserId` and an execution closure.
/// This module defines the canonical type. Clones share the same ID and callback Arc.
/// Construction leaves the callback unevaluated and never clones T. The last Arc owner releases the callback.
pub struct Parser<T> {
    id: ParserId,
    f: Arc<ParserFn<T>>,
}

type ParserFn<T> = dyn Fn(&mut ParseState) -> Reply<T> + Send + Sync;

impl<T> Clone for Parser<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            f: Arc::clone(&self.f),
        }
    }
}

impl<T> fmt::Debug for Parser<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parser").field("id", &self.id).finish()
    }
}

impl<T: Clone + Send + Sync + 'static> Parser<T> {
    /// Creates a new parser.
    pub fn new<F>(f: F) -> Self
    where
        F: Fn(&mut ParseState) -> Reply<T> + Send + Sync + 'static,
    {
        Self {
            id: ParserId::fresh(),
            f: Arc::new(f),
        }
    }

    /// Creates a parser with the given ID.
    pub fn with_id<F>(id: ParserId, f: F) -> Self
    where
        F: Fn(&mut ParseState) -> Reply<T> + Send + Sync + 'static,
    {
        Self { id, f: Arc::new(f) }
    }

    /// Returns the parser ID.
    pub fn id(&self) -> ParserId {
        self.id
    }

    /// Runs the parser.
    ///
    /// Applies the packrat and left-recursion strategies, using memoization and seed growing as needed.
    pub fn parse(&self, state: &mut ParseState) -> Reply<T> {
        self.parse_with_memo(state)
    }

    /// Sets a default whitespace parser for the scope.
    pub fn with_space(self, space: Parser<()>) -> Parser<T> {
        space_scope::build(self, space)
    }

    /// Attaches a documentation comment.
    pub fn with_doc(self, doc: impl AsRef<str>) -> Parser<T> {
        let doc = normalize_doc(doc.as_ref());
        documented::build(self, doc)
    }

    /// Transforms the parsed value.
    pub fn map<U, F>(self, f: F) -> Parser<U>
    where
        U: Clone + Send + Sync + 'static,
        F: Fn(T) -> U + Send + Sync + 'static,
    {
        value_transformation::build(self, f)
    }

    /// Runs two parsers in sequence.
    pub fn then<U>(self, other: Parser<U>) -> Parser<(T, U)>
    where
        U: Clone + Send + Sync + 'static,
    {
        sequence_pair::build(self, other)
    }

    /// Flat-maps the parsed value to the next parser.
    pub fn and_then<U, F>(self, f: F) -> Parser<U>
    where
        U: Clone + Send + Sync + 'static,
        F: Fn(T) -> Parser<U> + Send + Sync + 'static,
    {
        sequence_bind::build(self, f)
    }

    /// Discards the left result and returns the right result.
    pub fn skip_l<U>(self, other: Parser<U>) -> Parser<U>
    where
        U: Clone + Send + Sync + 'static,
    {
        self.then(other).map(|(_, r)| r)
    }

    /// Discards the right result and returns the left result.
    pub fn skip_r<U>(self, other: Parser<U>) -> Parser<T>
    where
        U: Clone + Send + Sync + 'static,
    {
        self.then(other).map(|(l, _)| l)
    }

    /// Tries the left parser before the right parser.
    pub fn or(self, other: Parser<T>) -> Parser<T> {
        alternation::choice(self, other)
    }

    /// Transforms the value and marks the reply as committed.
    pub fn cut(self) -> Parser<T> {
        cut_execution::build(self)
    }

    /// Rewinds the most recent consumption and converts failure to a non-consuming failure.
    pub fn attempt(self) -> Parser<T> {
        alternation::attempt(self)
    }

    /// On failure, skips to until and resumes with the supplied value.
    pub fn recover(self, until: Parser<()>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::skip(self, until, with)
    }

    /// Runs recovery with recovery metadata and a suggested fix.
    // View for comparisons with the original payload. The production entry point delegates directly to the recovery constructor.
    #[cfg(test)]
    fn recover_with_payload(
        self,
        until: Parser<()>,
        with: T,
        meta: RecoverMeta,
        fixit: Option<ParseFixIt>,
    ) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::build(self, until, with, meta, fixit)
    }

    /// Recovers with a default value.
    pub fn recover_with_default(self, until: Parser<()>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::default_value(self, until, with)
    }

    /// Recovers by skipping to a synchronization token.
    pub fn recover_until(self, until: Parser<()>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::skip(self, until, with)
    }

    /// Recovers by inserting a missing token.
    pub fn recover_with_insert(
        self,
        _until: Parser<()>,
        token: impl Into<String>,
        with: T,
    ) -> Parser<T>
    where
        T: Clone + 'static,
    {
        let token = token.into();
        insert_recovery::build(self, token, with)
    }

    /// Recovers with additional context.
    pub fn recover_with_context(
        self,
        until: Parser<()>,
        message: impl Into<String>,
        with: T,
    ) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::context(self, until, message, with)
    }

    /// Simplified form of `recover_with_insert`.
    pub fn recover_missing(self, until: Parser<()>, token: impl Into<String>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        self.recover_with_insert(until, token, with)
    }

    /// Skips to the synchronization token in panic mode.
    pub fn panic_until(self, until: Parser<()>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        recovery::panic_sync(self, until, with)
    }

    /// Skips a panic-mode block to recover.
    pub fn panic_block(self, open: Parser<()>, close: Parser<()>, with: T) -> Parser<T>
    where
        T: Clone + 'static,
    {
        let sync = panic_block_sync(open, close);
        recovery::panic_block(self, sync, with)
    }

    /// Runs the inner parser with the tracing flag. Currently forwards the result unchanged.
    pub fn trace(self) -> Parser<T> {
        Parser::with_id(self.id, move |state| self.parse(state))
    }

    /// Matches zero or one occurrence.
    pub fn opt(self) -> Parser<Option<T>> {
        optional_execution::build(self)
    }

    /// Matches zero or more occurrences.
    pub fn many(self) -> Parser<Vec<T>> {
        repetition_zero::build(self)
    }

    /// Matches one or more occurrences.
    pub fn many1(self) -> Parser<Vec<T>> {
        repetition_one::build(self)
    }

    /// Repeats within the requested bounds.
    pub fn repeat(self, min: usize, max: Option<usize>) -> Parser<Vec<T>> {
        bounded_repetition::build(self, min, max)
    }

    /// Matches zero or more separated items.
    pub fn sep_by<U>(self, sep: Parser<U>) -> Parser<Vec<T>>
    where
        U: Clone + Send + Sync + 'static,
    {
        Parser::new(move |state| separated::execute(&self, &sep, state))
    }

    /// Matches one or more separated items.
    pub fn sep_by1<U>(self, sep: Parser<U>) -> Parser<Vec<T>>
    where
        U: Clone + Send + Sync + 'static,
    {
        Parser::new(move |state| separated_one::execute(&self, &sep, state))
    }

    /// Reads until the end parser matches.
    pub fn many_till<U>(self, end: Parser<U>) -> Parser<Vec<T>>
    where
        U: Clone + Send + Sync + 'static,
    {
        Parser::new(move |state| till::execute(&end, &self, state))
    }

    /// Performs lookahead without consuming input.
    pub fn lookahead(self) -> Parser<T>
    where
        T: Clone + 'static,
    {
        peek::build(self)
    }

    /// Performs negative lookahead.
    pub fn not_followed_by(self) -> Parser<()> {
        negative_peek::build(self)
    }

    /// Returns the parsed value and its span.
    pub fn spanned(self) -> Parser<(T, Span)> {
        span_pair::build(self)
    }

    /// Parses a left-associative chain.
    pub fn chainl1(self, op: Parser<BinaryOp<T>>) -> Parser<T>
    where
        T: Clone,
    {
        Parser::new(move |state| chain_left::execute(&self, &op, state))
    }

    /// Parses a right-associative chain.
    pub fn chainr1(self, op: Parser<BinaryOp<T>>) -> Parser<T>
    where
        T: Clone,
    {
        Parser::new(move |state| chain_right::execute(&self, &op, state))
    }
}

impl Parser<()> {
    /// Gets the stable ID of a whitespace parser.
    pub fn space_id(&self) -> ParserId {
        // Stable IDs come from `rule` and are shared with the lex bridge.
        self.id
    }
}

/// Succeeds without consuming input.
pub fn ok<T>(value: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    constant_success::build(value)
}

/// Consumes whitespace.
pub fn space() -> Parser<()> {
    whitespace_parser::parser()
}

/// Fails without consuming input.
pub fn fail<T>(message: impl Into<String>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    constant_failure::build(message.into())
}

/// Succeeds only at the end of input.
pub fn eof() -> Parser<()> {
    end_of_input::build()
}

/// Creates a named parser with a stable ParserId.
pub fn rule<T>(name: impl AsRef<str>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let name = name.as_ref().to_string();
    named_rule::build(name, parser)
}

/// Replaces the label reported on failure.
pub fn label<T>(name: impl Into<String>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    labelled::build(name.into(), parser)
}

/// Attaches a documentation comment.
pub fn with_doc<T>(parser: Parser<T>, doc: impl AsRef<str>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.with_doc(doc)
}

/// Attaches a token kind.
pub fn token<T>(kind: impl AsRef<str>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let kind = kind.as_ref().to_string();
    token_recording::build(kind, parser)
}

/// Tries the alternatives from left to right.
pub fn choice<T>(parsers: Vec<Parser<T>>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parsers
        .into_iter()
        .reduce(|acc, p| acc.or(p))
        .unwrap_or_else(|| fail("選択肢がありません"))
}

/// Commits without consuming input.
pub fn cut_here() -> Parser<()> {
    commit_point::build()
}

/// Creates a parser that reads to a synchronization token.
pub fn sync_to(sync: Parser<()>) -> Parser<()> {
    synchronization::build(sync)
}

/// Core recovery operation.
pub fn recover<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover(until, with)
}

/// Recovery helper that resumes with a default value.
pub fn recover_with_default<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover_with_default(until, with)
}

/// Recovery helper that skips to a synchronization point.
pub fn recover_until<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover_until(until, with)
}

/// Recovery helper that inserts a missing token.
pub fn recover_with_insert<T>(
    parser: Parser<T>,
    until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover_with_insert(until, token, with)
}

/// Recovery helper that attaches a contextual hint.
pub fn recover_with_context<T>(
    parser: Parser<T>,
    until: Parser<()>,
    message: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover_with_context(until, message, with)
}

/// Alias for recovery by inserting a missing token.
pub fn recover_missing<T>(
    parser: Parser<T>,
    until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.recover_missing(until, token, with)
}

/// Panic-mode recovery helper that skips to a synchronization point (`panic_until`).
pub fn panic_until<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.panic_until(until, with)
}

/// Panic-mode recovery helper that respects block boundaries.
pub fn panic_block<T>(parser: Parser<T>, open: Parser<()>, close: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.panic_block(open, close, with)
}

/// Builds a parser for synchronization at a panic-mode block boundary.
fn panic_block_sync(open: Parser<()>, close: Parser<()>) -> Parser<()> {
    block_synchronization::build(open, close)
}

/// Parses a value between two other parsers.
pub fn between<A>(open: Parser<()>, parser: Parser<A>, close: Parser<()>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
{
    open.skip_l(parser).skip_r(close)
}

/// Parses and discards a leading parser's result.
pub fn preceded<A, B>(pre: Parser<A>, parser: Parser<B>) -> Parser<B>
where
    A: Clone + Send + Sync + 'static,
    B: Clone + Send + Sync + 'static,
{
    pre.skip_l(parser)
}

/// Parses and discards a trailing parser's result.
pub fn terminated<A, B>(parser: Parser<A>, post: Parser<B>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
    B: Clone + Send + Sync + 'static,
{
    parser.skip_r(post)
}

/// Returns only the middle result of a, b, and c.
pub fn delimited<A, B, C>(a: Parser<A>, b: Parser<B>, c: Parser<C>) -> Parser<B>
where
    A: Clone + Send + Sync + 'static,
    B: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    a.skip_l(b).skip_r(c)
}

/// Performs lookahead.
pub fn lookahead<T>(parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parser.lookahead()
}

/// Performs negative lookahead.
pub fn not_followed_by<T>(parser: Parser<T>) -> Parser<()>
where
    T: Clone + Send + Sync + 'static,
{
    parser.not_followed_by()
}

/// Consumes an indent, dedent, or newline layout token.
pub fn layout_token(text: impl AsRef<str>) -> Parser<()> {
    layout_token::parser(text)
}

/// Shares whitespace and layout handling with RunConfig and the lex profile.
pub fn auto_whitespace<T>(parser: Parser<T>, cfg: AutoWhitespaceConfig) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    auto_whitespace::parser(parser, cfg)
}

/// Applies whitespace parsers before and after the target.
pub fn padded<A>(parser: Parser<A>, space: Parser<()>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
{
    space.clone().skip_l(parser).skip_r(space)
}

/// Consumes trailing whitespace.
pub fn lexeme<A, S>(space: S, parser: Parser<A>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
    S: Into<Option<Parser<()>>>,
{
    lexeme_parser::parser(space, parser)
}

/// Reads a symbol and consumes trailing whitespace.
pub fn symbol<S>(space: S, text: impl AsRef<str>) -> Parser<()>
where
    S: Into<Option<Parser<()>>>,
{
    symbol_parser::parser(space, text, lexical_space::SpaceRequirement::Optional)
}

pub(crate) fn symbol_with_required_space(space: Parser<()>, text: impl AsRef<str>) -> Parser<()> {
    symbol_parser::parser(Some(space), text, lexical_space::SpaceRequirement::Required)
}

/// Reads a keyword and checks the identifier boundary.
pub fn keyword<S>(space: S, kw: impl AsRef<str>) -> Parser<()>
where
    S: Into<Option<Parser<()>>>,
{
    keyword_parser::parser(space, kw)
}

/// Reads an identifier and returns the matching text.
pub fn identifier_value() -> Parser<String> {
    identifier_parser::parser()
}

/// Parses the current position.
pub fn position() -> Parser<Span> {
    Parser::new(|state| {
        let span = empty_span(state.input());
        Reply::Ok {
            value: span.clone(),
            span,
            consumed: false,
            committed: false,
            rest: state.input().clone(),
        }
    })
}

/// Returns the parsed value and its span.
pub fn spanned<T>(parser: Parser<T>) -> Parser<(T, Span)>
where
    T: Clone + Send + Sync + 'static,
{
    parser.spanned()
}

/// Combinator for parsing an embedded DSL.
pub fn embedded_dsl<T>(spec: EmbeddedDslSpec<T>) -> Parser<EmbeddedNode<T>>
where
    T: Clone + Send + Sync + 'static,
{
    embedded_execution::parser(spec)
}

/// Runs the parser with parent DSL metadata.
pub fn with_embedded<T>(parent_id: impl Into<String>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    embedded_execution::parent_wrapper(parent_id, parser)
}

/// Parses a left-associative chain.
pub fn chainl1<T>(term: Parser<T>, op: Parser<BinaryOp<T>>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    term.chainl1(op)
}

/// Parses a right-associative chain.
pub fn chainr1<T>(term: Parser<T>, op: Parser<BinaryOp<T>>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    term.chainr1(op)
}

/// Mutable state used during parsing.
///
/// This type owns all state fields. Each operation borrows only the fields it needs.
/// `input`, `context_bridge`, `meta_registry`, and `observed_tokens` return borrowed views.
/// The input, bridge, and space setters replace their owned values. The `space`
/// getter clones the existing Parser without assigning a new ID. Metadata and LSP
/// modules handle registration. The take methods move fields out and restore their empty defaults.
/// Configuration, CST, and memoization queries are read-only. Separate modules manage
/// memoization, recovery, budgets, and observation while this API accesses the owned fields directly.
#[derive(Debug)]
pub struct ParseState {
    /// Current input view.
    input: Input,
    /// Execution configuration.
    pub run_config: RunConfig,
    /// Packrat memoization table.
    pub memo: MemoTable,
    /// Metrics collector, if enabled.
    observer: Option<ParseObserver>,
    /// Collected diagnostics.
    diagnostics: Vec<ParseError>,
    /// Stack of embedded DSLs.
    dsl_stack: Vec<String>,
    /// Context bridge for embedded DSLs.
    context_bridge: Option<ContextBridge>,
    /// Stack of parent DSL metadata.
    embedded_parent_dsl_stack: Vec<String>,
    /// LSP routing records for embedded DSLs.
    embedded_lsp_registry: EmbeddedLspRegistry,
    /// Whether recovery ran.
    pub recovered: bool,
    /// Memoization keys for active parsers.
    active_parsers: HashSet<MemoKey>,
    /// Stack of permitted left-recursion roots.
    left_recursion_roots: Vec<ParserId>,
    /// Detected left-recursion roots.
    left_recursion_auto_roots: HashSet<ParserId>,
    /// Memoization keys registered during left recursion.
    left_recursion_memo_keys: Vec<MemoKey>,
    /// Starting offset for tracking left-recursion memoization.
    left_recursion_memo_marks: Vec<usize>,
    /// Recovery settings.
    recover_config: RecoverConfig,
    /// Number of recovery attempts run.
    recoveries: usize,
    /// Number of bytes skipped during recovery resynchronization.
    recover_resync_bytes: usize,
    /// Whitespace parser.
    space: Option<Parser<()>>,
    /// Layout profile.
    layout_profile: Option<LayoutProfile>,
    /// Pending layout tokens.
    layout_pending: VecDeque<String>,
    /// Stack of indentation widths.
    layout_stack: Vec<usize>,
    /// Identifier profile.
    identifier_profile: IdentifierProfile,
    /// Registry of parser metadata.
    meta_registry: ParseMetaRegistry,
    /// Rule stack for parser metadata.
    meta_rule_stack: Vec<ParserId>,
    /// Observed tokens.
    observed_tokens: Vec<ObservedToken>,
    /// CST builder, if enabled.
    cst_builder: Option<CstBuilder>,
    parser_invocations: usize,
    backtrack_count: usize,
    budget_error: Option<ParseError>,
}

impl ParseState {
    /// Creates parse state from a string.
    pub fn new(source: &str, run_config: RunConfig) -> Self {
        Self::new_with_input(Input::new(source), run_config)
    }

    /// Creates parse state from a shared string.
    pub fn new_shared(source: Arc<str>, run_config: RunConfig) -> Self {
        Self::new_with_input(Input::from_arc_str(source), run_config)
    }

    /// Creates parse state from an input view.
    pub fn new_with_input(input: Input, run_config: RunConfig) -> Self {
        state_initialization::build(input, run_config)
    }

    /// Borrows the current input view.
    pub fn input(&self) -> &Input {
        &self.input
    }

    /// Replaces the input view.
    pub fn set_input(&mut self, input: Input) {
        self.input = input;
    }

    /// Pushes an ID onto the DSL stack.
    pub fn enter_dsl(&mut self, dsl_id: &str) {
        self.dsl_stack.push(dsl_id.to_string());
    }

    /// Pops one ID from the DSL stack.
    pub fn exit_dsl(&mut self) {
        self.dsl_stack.pop();
    }

    /// Returns the current DSL ID.
    pub fn current_dsl_id(&self) -> Option<&str> {
        self.dsl_stack.last().map(String::as_str)
    }

    /// Sets the context bridge.
    pub fn set_context_bridge(&mut self, bridge: Option<ContextBridge>) {
        self.context_bridge = bridge;
    }

    /// Pushes the parent DSL ID for embedded metadata.
    pub fn enter_embedded_parent_dsl(&mut self, parent_id: &str) {
        self.embedded_parent_dsl_stack.push(parent_id.to_string());
    }

    /// Pops the parent DSL ID for embedded metadata.
    pub fn exit_embedded_parent_dsl(&mut self) {
        self.embedded_parent_dsl_stack.pop();
    }

    /// Returns the current parent DSL ID.
    pub fn current_embedded_parent_dsl_id(&self) -> Option<&str> {
        self.embedded_parent_dsl_stack.last().map(String::as_str)
    }

    /// Returns the current parent DSL path.
    pub fn current_embedded_parent_dsl_path(&self) -> Vec<String> {
        dsl_context::parent_path(&self.embedded_parent_dsl_stack, &self.dsl_stack)
    }

    /// Replaces the parent DSL path.
    pub fn set_embedded_parent_dsl_path(&mut self, path: Vec<String>) {
        self.embedded_parent_dsl_stack = path;
    }

    /// Registers an embedded LSP route.
    pub fn register_embedded_lsp_route(
        &mut self,
        span: Span,
        dsl_id: impl Into<String>,
        root_id: impl Into<String>,
        graph_path: Vec<String>,
        server: crate::lsp::LspServer,
    ) {
        self.embedded_lsp_registry
            .register_graph_route(span, dsl_id, root_id, graph_path, server);
    }

    /// Takes the embedded LSP registry.
    pub fn take_embedded_lsp_registry(&mut self) -> EmbeddedLspRegistry {
        std::mem::take(&mut self.embedded_lsp_registry)
    }

    /// Borrows the context bridge.
    pub fn context_bridge(&self) -> Option<&ContextBridge> {
        self.context_bridge.as_ref()
    }

    /// Gets the whitespace parser.
    pub fn space(&self) -> Option<Parser<()>> {
        self.space.clone()
    }

    /// Sets the whitespace parser.
    pub fn set_space(&mut self, space: Option<Parser<()>>) {
        self.space = space;
    }

    /// Gets the layout profile.
    pub fn layout_profile(&self) -> Option<LayoutProfile> {
        layout_state::profile(&self.layout_profile)
    }

    /// Sets the layout profile.
    pub fn set_layout_profile(&mut self, layout: Option<LayoutProfile>) {
        layout_state::set_profile(
            &mut self.layout_profile,
            &mut self.layout_pending,
            &mut self.layout_stack,
            layout,
        )
    }

    /// Checks whether the offside rule is enabled.
    fn layout_active(&self) -> bool {
        layout_state::active(&self.layout_profile)
    }

    #[allow(dead_code)]
    /// Gets the first pending layout token.
    fn layout_peek_token(&self) -> Option<String> {
        layout_state::peek(&self.layout_pending)
    }

    /// Takes the pending layout token.
    fn layout_pop_token(&mut self) -> Option<String> {
        layout_state::pop(&mut self.layout_pending)
    }

    /// Adds a layout diagnostic.
    fn emit_layout_diagnostic(&mut self, message: impl Into<String>) {
        let error = layout_state::diagnostic(message, self.input.position());
        self.push_diagnostic(error);
    }

    /// Generates layout tokens from the input and queues them.
    fn produce_layout_tokens(&mut self) {
        layout_state::produce(self)
    }

    /// Returns the identifier profile.
    pub fn identifier_profile(&self) -> IdentifierProfile {
        self.identifier_profile
    }

    /// Borrows the parser metadata registry.
    pub fn meta_registry(&self) -> &ParseMetaRegistry {
        &self.meta_registry
    }

    /// Borrows the observed token list.
    pub fn observed_tokens(&self) -> &[ObservedToken] {
        &self.observed_tokens
    }

    /// Takes the parser metadata registry.
    pub fn take_meta_registry(&mut self) -> ParseMetaRegistry {
        std::mem::take(&mut self.meta_registry)
    }

    /// Takes the observed token list.
    pub fn take_observed_tokens(&mut self) -> Vec<ObservedToken> {
        std::mem::take(&mut self.observed_tokens)
    }

    /// Checks whether CST collection is enabled.
    pub fn cst_enabled(&self) -> bool {
        self.cst_builder.is_some()
    }

    /// Takes the collected CST.
    pub fn take_cst(&mut self) -> Option<CstNode> {
        batch_result::take_cst(&mut self.cst_builder, &self.input)
    }

    /// Checks whether packrat memoization is enabled.
    pub fn packrat_enabled(&self) -> bool {
        self.run_config.packrat
    }

    /// Checks whether the given parser ID may be memoized.
    fn memo_allowed(&self, _id: ParserId) -> bool {
        true
    }

    /// Registers parser metadata.
    fn register_meta(
        &mut self,
        id: ParserId,
        kind: ParserMetaKind,
        name: String,
        token_kind: Option<String>,
    ) {
        self.meta_registry.register(id, kind, name, token_kind);
    }

    /// Updates the documentation associated with a parser.
    fn update_meta_doc(&mut self, id: ParserId, doc: String) {
        documented::update(&mut self.meta_registry, id, doc);
    }

    /// Pushes nested rule metadata.
    fn enter_rule_meta(&mut self, id: ParserId) {
        named_rule::enter(&mut self.meta_registry, &mut self.meta_rule_stack, id);
    }

    /// Pops an entry from the rule metadata stack.
    fn exit_rule_meta(&mut self, id: ParserId) {
        named_rule::exit(&mut self.meta_rule_stack, id);
    }

    /// Records a semantic token.
    fn record_semantic_token(&mut self, kind: impl Into<String>, span: Span) {
        token_recording::semantic(&mut self.observed_tokens, kind, span);
    }

    /// Records a CST token.
    fn record_cst_token(&mut self, kind: TextString, text: TextString, span: Span) {
        token_recording::cst(&mut self.cst_builder, kind, text, span);
    }

    /// Records CST trivia.
    /// Legacy State view for comparison with the original implementation. Runtime code delegates to the layout and lexical whitespace builders.
    #[cfg(test)]
    fn record_cst_trivia(
        &mut self,
        kind: TriviaKind,
        text: TextString,
        span: Span,
        trailing: bool,
    ) {
        if let Some(builder) = self.cst_builder.as_mut() {
            builder.push_trivia(Trivia { kind, text, span }, trailing);
        }
    }

    /// Adds a diagnostic.
    pub fn push_diagnostic(&mut self, mut error: ParseError) {
        if self.public_budget_exceeded(
            "parse.resource.diagnostic_limit",
            "max_diagnostics",
            self.diagnostics.len().saturating_add(1),
        ) {
            return;
        }
        dsl_context::annotate(&self.dsl_stack, &mut error);
        self.diagnostics.push(error);
    }

    fn public_budget_exceeded(&mut self, code: &'static str, key: &str, used: usize) -> bool {
        if !resource_budget::has_public_limits(&self.run_config)
            || !self.resource_limit(key).is_some_and(|limit| used > limit)
        {
            return false;
        }
        resource_budget::set_public_error(
            &mut self.budget_error,
            &self.run_config,
            &self.input,
            code,
            key,
            used,
        );
        true
    }

    /// Checks whether the recovery limit was reached.
    fn recover_limits_exceeded(&self) -> bool {
        recovery::limits(
            &self.recover_config,
            self.recoveries,
            self.recover_resync_bytes,
        )
    }

    /// Resolves the synchronization token name from its span.
    fn match_sync_token(&self, start: &Input, end: &Input) -> Option<String> {
        recovery::sync_token(&self.recover_config.sync_tokens, start, end)
    }

    /// Takes the collected diagnostics.
    pub fn take_diagnostics(&mut self) -> Vec<ParseError> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Records a packrat hit.
    pub fn record_packrat_hit(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.record_packrat_hit();
        }
    }

    /// Records a packrat miss.
    pub fn record_packrat_miss(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.record_packrat_miss();
        }
    }

    /// Records a backtrack.
    pub fn record_backtrack(&mut self) {
        resource_budget::record_backtrack(
            &self.run_config,
            &self.input,
            &mut self.backtrack_count,
            &mut self.budget_error,
            &mut self.observer,
        );
    }

    fn resource_limit(&self, key: &str) -> Option<usize> {
        resource_budget::limit(&self.run_config, key)
    }

    fn set_budget_error(&mut self, code: &'static str, message: String) {
        resource_budget::set_error(&mut self.budget_error, &self.input, code, message);
    }

    fn enter_resource_scope(&mut self) -> Option<ParseError> {
        resource_budget::enter_scope(
            &self.run_config,
            &self.input,
            &mut self.parser_invocations,
            &self.active_parsers,
            &mut self.budget_error,
        )
    }

    pub(super) fn take_budget_error(&mut self) -> Option<ParseError> {
        self.budget_error.take()
    }

    /// Records a recovery.
    pub fn record_recovery(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.record_recovery();
        }
    }

    /// Records a hit on the left-recursion guard.
    pub fn record_left_recursion_guard(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.record_left_recursion_guard();
        }
    }

    /// Takes the collected profile information.
    pub fn take_profile(&mut self) -> Option<(ParserProfile, Option<PathBuf>)> {
        batch_result::take_profile(&mut self.observer, &self.memo)
    }
}

/// Runs a batch parse using the `require_eof` and packrat settings.
/// The public entry point preserves the order of input ownership, configuration, and its debug output. batch_result handles execution and result construction.
pub fn run<T>(parser: &Parser<T>, input: &str, cfg: &RunConfig) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let mut state = ParseState::new(input, cfg.clone());
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[combinator::run] parser.parse enter");
    }
    run_with_state(parser, &mut state, cfg)
}

/// Runs on an already shared input buffer without copying the entire input again.
pub fn run_shared<T>(parser: &Parser<T>, input: Arc<str>, cfg: &RunConfig) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let mut state = ParseState::new_shared(input, cfg.clone());
    run_with_state(parser, &mut state, cfg)
}

/// Runs the parser and collects a CST.
pub fn run_with_cst<T>(
    parser: &Parser<T>,
    input: &str,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let cst_cfg = enable_cst_config(cfg);
    let mut state = ParseState::new(input, cst_cfg.clone());
    if debug_cst {
        eprintln!("[combinator::run_with_cst] parser.parse enter");
    }
    run_with_state_cst(parser, &mut state, &cst_cfg)
}

/// Runs on an already shared input buffer and collects a CST.
pub fn run_with_cst_shared<T>(
    parser: &Parser<T>,
    input: Arc<str>,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let cst_cfg = enable_cst_config(cfg);
    let mut state = ParseState::new_shared(input, cst_cfg.clone());
    if debug_cst {
        eprintln!("[combinator::run_with_cst_shared] parser.parse enter");
    }
    run_with_state_cst(parser, &mut state, &cst_cfg)
}

/// Runs using the given ParseState and applies its configuration to produce a result.
fn run_with_state<T>(parser: &Parser<T>, state: &mut ParseState, cfg: &RunConfig) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let debug = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let reply = parser.parse(state);
    if let Some(error) = state.take_budget_error() {
        return ParseResult::from_error(error, cfg.legacy_result);
    }
    let mut result = batch_result::from_reply(reply, &mut state.input, cfg, debug);
    batch_result::finish(
        &mut result,
        &mut state.diagnostics,
        &state.recovered,
        &mut state.observer,
        &state.memo,
    );
    result
}

/// Runs using the given ParseState and returns a result with a CST.
fn run_with_state_cst<T>(
    parser: &Parser<T>,
    state: &mut ParseState,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let reply = parser.parse(state);
    if let Some(error) = state.take_budget_error() {
        return ParseResult::from_error(error, cfg.legacy_result);
    }
    let mut result = batch_result::from_cst_reply(
        reply,
        &mut state.input,
        &mut state.cst_builder,
        cfg,
        debug_cst,
    );
    batch_result::finish(
        &mut result,
        &mut state.diagnostics,
        &state.recovered,
        &mut state.observer,
        &state.memo,
    );
    result
}

/// Alias for running without an explicit RunConfig.
pub fn run_with_default<T>(parser: &Parser<T>, input: &str) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    run(parser, input, &RunConfig::default())
}

/// Runs with `RunConfig.extensions["recover"].mode="collect"` forced on.
///
/// * Defaults to `sync_tokens=[";"]` when no synchronization tokens are specified.
/// * When `extensions["recover"].notes=true`, also includes the `context` from
///   `recover_with_context` in `ParseError.notes`.
pub fn run_with_recovery<T>(parser: &Parser<T>, input: &str) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    run_with_recovery_config(parser, input, &RunConfig::default())
}

/// Runs an existing RunConfig with `mode="collect"` enabled.
pub fn run_with_recovery_config<T>(
    parser: &Parser<T>,
    input: &str,
    cfg: &RunConfig,
) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let cfg = runner_protocol::collect_config(cfg);
    run(parser, input, &cfg)
}

/// Converts the result to diagnostics for external consumers such as the CLI or LSP.
pub fn parse_result_to_guard_diagnostics<T>(result: &ParseResult<T>) -> Vec<GuardDiagnostic> {
    result.guard_diagnostics()
}

/// Converts a list of ParseError values to GuardDiagnostic values.
pub fn parse_errors_to_guard_diagnostics(errors: &[ParseError]) -> Vec<GuardDiagnostic> {
    reply_model::guard_errors(errors)
}

/// Writes the parse profile as JSON.
fn write_profile_report(profile: &ParserProfile, path: &Path) -> std::io::Result<()> {
    profile_output::write_profile(profile, path)
}

#[cfg(test)]
mod parser_model_tests;

#[cfg(test)]
mod configuration_models_tests;

#[cfg(test)]
mod expression_contract_tests;
#[cfg(test)]
mod input_contract_tests;
#[cfg(test)]
mod peek_contract_tests;
#[cfg(test)]
mod profile_contract_tests;
#[cfg(test)]
mod recovery_contract_tests;
#[cfg(test)]
mod repetition_contract_tests;
