//! Preserves state construction order and reads configuration, observation, CST, and layout settings.
use super::{
    decode_cst_mode, decode_layout_profile, decode_lex_space, decode_profile_config,
    decode_recover_config, CstBuilder, EmbeddedLspRegistry, IdentifierProfile, Input,
    LayoutProfile, MemoTable, ParseMetaRegistry, ParseObserver, ParseState, RunConfig,
};
use std::collections::{HashSet, VecDeque};

pub(super) fn build(input: Input, run_config: RunConfig) -> ParseState {
    let identifier_profile = IdentifierProfile::from_run_config(&run_config);
    let space = decode_lex_space(&run_config);
    let layout_profile = decode_layout_profile(&run_config);
    let observer = configured_observer(&run_config);
    let cst_builder = configured_cst(&input, &run_config);
    let layout_stack = initial_layout_stack(&layout_profile);
    let recover_config = decode_recover_config(&run_config);
    ParseState {
        input,
        run_config,
        memo: MemoTable::new(),
        observer,
        diagnostics: Vec::new(),
        dsl_stack: Vec::new(),
        context_bridge: None,
        embedded_parent_dsl_stack: Vec::new(),
        embedded_lsp_registry: EmbeddedLspRegistry::new(),
        recovered: false,
        active_parsers: HashSet::new(),
        left_recursion_roots: Vec::new(),
        left_recursion_auto_roots: HashSet::new(),
        left_recursion_memo_keys: Vec::new(),
        left_recursion_memo_marks: Vec::new(),
        recover_config,
        recoveries: 0,
        recover_resync_bytes: 0,
        space,
        layout_profile,
        layout_pending: VecDeque::new(),
        layout_stack,
        identifier_profile,
        meta_registry: ParseMetaRegistry::default(),
        meta_rule_stack: Vec::new(),
        observed_tokens: Vec::new(),
        cst_builder,
        parser_invocations: 0,
        backtrack_count: 0,
        budget_error: None,
    }
}

fn configured_observer(run_config: &RunConfig) -> Option<ParseObserver> {
    let profile_config = decode_profile_config(run_config);
    profile_config
        .enabled
        .then(|| ParseObserver::new(true, profile_config.profile_output))
}

fn configured_cst(input: &Input, run_config: &RunConfig) -> Option<CstBuilder> {
    let enabled = decode_cst_mode(run_config);
    enabled.then(|| CstBuilder::new(input.position()))
}

fn initial_layout_stack(profile: &Option<LayoutProfile>) -> Vec<usize> {
    let mut stack = Vec::new();
    if matches!(profile, Some(lp) if lp.offside) {
        stack.push(0);
    }
    stack
}

#[cfg(test)]
mod tests;
