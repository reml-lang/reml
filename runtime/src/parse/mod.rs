//! Runtime modules behind `std.parse`.
//!
//! Defines parser combinators and the OpBuilder DSL in Rust, including
//! the precedence tables and [`Parser`](crate::parse::Parser) types used at runtime.
//! Use [`combinator`](crate::parse::combinator) to execute parsers and
//! [`op_builder`](crate::parse::op_builder) to define operators, then inspect
//! and format results with [`cst`](crate::parse::cst) and [`meta`](crate::parse::meta).
//!
//! This module gathers the Rust implementations of `std.parse`.

/// Core parser combinator APIs.
///
/// Provides runtime entry points such as [`Parser`], [`run`], and [`run_with_recovery`].
#[path = "../../../libraries/std/parse/src/combinator/mod.rs"]
pub mod combinator;
/// Types and builders for constructing concrete syntax trees.
#[path = "../../../libraries/std/parse/src/cst.rs"]
pub mod cst;
/// Boundaries and nodes for embedded DSLs.
#[path = "../../../libraries/std/parse/src/embedded.rs"]
pub mod embedded;
/// Bridge to the C ABI.
pub mod ffi;
/// Collects and formats parser metadata.
#[path = "../../../libraries/std/parse/src/meta.rs"]
pub mod meta;
/// Constructs operator precedence tables.
#[path = "../../../libraries/std/parse/src/op_builder.rs"]
pub mod op_builder;
/// Optional integration for `std.parse.plugin`.
#[path = "../../../libraries/std/parse/src/plugin.rs"]
pub mod plugin;

pub use combinator::{
    between, chainl1, chainr1, choice, cut_here, delimited, embedded_dsl, eof, fail,
    identifier_value, keyword, label, layout_token, lexeme, lookahead, not_followed_by,
    numeric_overflow_error, numeric_parse_error, ok, padded, panic_block, panic_until,
    parse_errors_to_guard_diagnostics, parse_result_to_guard_diagnostics, position, preceded,
    recover, recover_missing, recover_until, recover_with_context, recover_with_default,
    recover_with_insert, rule, run, run_shared, run_with_cst, run_with_cst_shared,
    run_with_default, run_with_recovery, run_with_recovery_config, spanned, symbol, sync_to,
    terminated, token, with_doc, with_embedded, BinaryOp, ExprBuilderConfig, ExprCommit,
    ExprOpLevel, Input, InputPosition, MemoEntry, MemoKey, MemoTable, NumericOverflowInfo,
    ParseError, ParseFixIt, ParseResult, ParseState, Parser, ParserId, ParserProfile,
    RecoverAction, RecoverMeta, Reply, Span, UnaryOp,
};
pub use cst::{
    CstBuilder, CstChild, CstNode, CstOutput, Token, Token as CstToken, Trivia, TriviaKind,
};
pub use embedded::{
    ContextBridge, ContextBridgeHandler, EmbeddedBoundary, EmbeddedDslGraph, EmbeddedDslSpec,
    EmbeddedGraphEdge, EmbeddedMode, EmbeddedNode,
};
pub use meta::{normalize_doc, ObservedToken, ParseMetaRegistry, ParserMeta, ParserMetaKind};
pub use op_builder::{
    FixitySymbol, OpBuilder, OpBuilderError, OpBuilderErrorKind, OpLevel, OpTable, OperatorSpec,
};
pub use plugin::{
    plugin_error_diagnostic_code, plugin_failure_diagnostic_code, register_bundle, register_plugin,
    with_capabilities, PluginCapabilityRequirement,
};
