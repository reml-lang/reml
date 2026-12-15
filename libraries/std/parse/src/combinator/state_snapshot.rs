//! Owns twenty temporary fields for restoration during backtracking and seed growth.
//! Execution-wide memoization, Auto detection, mark and key tracking, budgets, observers, and configuration remain live.
//! Preserves field types and clone, assignment, and release order using the original snapshot.

use super::{
    ContextBridge, CstBuilder, EmbeddedLspRegistry, IdentifierProfile, Input, LayoutProfile,
    MemoKey, ObservedToken, ParseError, ParseMetaRegistry, ParseState, Parser, ParserId,
};
use std::collections::{HashSet, VecDeque};

/// Temporary snapshot of parser state.
#[derive(Clone)]
pub(super) struct ParseStateSnapshot {
    /// Input view at snapshot time.
    pub(super) input: Input,
    /// Diagnostics at snapshot time.
    pub(super) diagnostics: Vec<ParseError>,
    /// DSL stack at snapshot time.
    pub(super) dsl_stack: Vec<String>,
    /// Context bridge at snapshot time.
    pub(super) context_bridge: Option<ContextBridge>,
    /// Parent DSL metadata stack at snapshot time.
    pub(super) embedded_parent_dsl_stack: Vec<String>,
    /// Embedded LSP registry at snapshot time.
    pub(super) embedded_lsp_registry: EmbeddedLspRegistry,
    /// Recovery state at snapshot time.
    pub(super) recovered: bool,
    /// Memoization keys for active parsers.
    pub(super) active_parsers: HashSet<MemoKey>,
    /// Stack of permitted left-recursion roots.
    pub(super) left_recursion_roots: Vec<ParserId>,
    /// Number of recovery attempts already run.
    pub(super) recoveries: usize,
    /// Number of bytes skipped during recovery resynchronization.
    pub(super) recover_resync_bytes: usize,
    /// Whitespace parser.
    pub(super) space: Option<Parser<()>>,
    /// Layout profile.
    pub(super) layout_profile: Option<LayoutProfile>,
    /// Pending layout tokens.
    pub(super) layout_pending: VecDeque<String>,
    /// Stack of indentation widths.
    pub(super) layout_stack: Vec<usize>,
    /// Identifier profile.
    pub(super) identifier_profile: IdentifierProfile,
    /// Registry of parser metadata.
    pub(super) meta_registry: ParseMetaRegistry,
    /// Rule stack for metadata.
    pub(super) meta_rule_stack: Vec<ParserId>,
    /// Observed tokens.
    pub(super) observed_tokens: Vec<ObservedToken>,
    /// CST builder, if enabled.
    pub(super) cst_builder: Option<CstBuilder>,
}

impl ParseState {
    /// Saves the current state in a snapshot.
    pub(super) fn snapshot(&self) -> ParseStateSnapshot {
        ParseStateSnapshot {
            input: self.input.clone(),
            diagnostics: self.diagnostics.clone(),
            dsl_stack: self.dsl_stack.clone(),
            context_bridge: self.context_bridge.clone(),
            embedded_parent_dsl_stack: self.embedded_parent_dsl_stack.clone(),
            embedded_lsp_registry: self.embedded_lsp_registry.clone(),
            recovered: self.recovered,
            active_parsers: self.active_parsers.clone(),
            left_recursion_roots: self.left_recursion_roots.clone(),
            recoveries: self.recoveries,
            recover_resync_bytes: self.recover_resync_bytes,
            space: self.space.clone(),
            layout_profile: self.layout_profile.clone(),
            layout_pending: self.layout_pending.clone(),
            layout_stack: self.layout_stack.clone(),
            identifier_profile: self.identifier_profile,
            meta_registry: self.meta_registry.clone(),
            meta_rule_stack: self.meta_rule_stack.clone(),
            observed_tokens: self.observed_tokens.clone(),
            cst_builder: self.cst_builder.clone(),
        }
    }

    /// Restores the state from a snapshot.
    pub(super) fn restore(&mut self, snapshot: &ParseStateSnapshot) {
        self.input = snapshot.input.clone();
        self.diagnostics = snapshot.diagnostics.clone();
        self.dsl_stack = snapshot.dsl_stack.clone();
        self.context_bridge = snapshot.context_bridge.clone();
        self.embedded_parent_dsl_stack = snapshot.embedded_parent_dsl_stack.clone();
        self.embedded_lsp_registry = snapshot.embedded_lsp_registry.clone();
        self.recovered = snapshot.recovered;
        self.active_parsers = snapshot.active_parsers.clone();
        self.left_recursion_roots = snapshot.left_recursion_roots.clone();
        self.recoveries = snapshot.recoveries;
        self.recover_resync_bytes = snapshot.recover_resync_bytes;
        self.space = snapshot.space.clone();
        self.layout_profile = snapshot.layout_profile.clone();
        self.layout_pending = snapshot.layout_pending.clone();
        self.layout_stack = snapshot.layout_stack.clone();
        self.identifier_profile = snapshot.identifier_profile;
        self.meta_registry = snapshot.meta_registry.clone();
        self.meta_rule_stack = snapshot.meta_rule_stack.clone();
        self.observed_tokens = snapshot.observed_tokens.clone();
        self.cst_builder = snapshot.cst_builder.clone();
    }
}

#[cfg(test)]
#[path = "state_snapshot_tests.rs"]
mod tests;
