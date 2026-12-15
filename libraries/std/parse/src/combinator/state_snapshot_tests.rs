//! Compares the twenty saved fields and restoration with the original, keeping the ten execution-wide fields outside the snapshot.
use super::super::{ParseObserver, ParserMetaKind, RecoverConfig, Reply, RunConfig, Span};
use super::*;
use std::sync::Arc;

/// Temporary snapshot of parser state.
#[derive(Clone)]
struct BeforeSnapshot {
    /// Input view at snapshot time.
    input: Input,
    /// Diagnostics at snapshot time.
    diagnostics: Vec<ParseError>,
    /// DSL stack at snapshot time.
    dsl_stack: Vec<String>,
    /// Context bridge at snapshot time.
    context_bridge: Option<ContextBridge>,
    /// Parent DSL metadata stack at snapshot time.
    embedded_parent_dsl_stack: Vec<String>,
    /// Embedded LSP registry at snapshot time.
    embedded_lsp_registry: EmbeddedLspRegistry,
    /// Recovery state at snapshot time.
    recovered: bool,
    /// Memoization keys for active parsers.
    active_parsers: HashSet<MemoKey>,
    /// Stack of permitted left-recursion roots.
    left_recursion_roots: Vec<ParserId>,
    /// Number of recovery attempts already run.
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
    /// Rule stack for metadata.
    meta_rule_stack: Vec<ParserId>,
    /// Observed tokens.
    observed_tokens: Vec<ObservedToken>,
    /// CST builder, if enabled.
    cst_builder: Option<CstBuilder>,
}
impl ParseState {
    /// Saves the current state in a snapshot.
    fn before_snapshot(&self) -> BeforeSnapshot {
        BeforeSnapshot {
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
    fn before_restore(&mut self, snapshot: &BeforeSnapshot) {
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

fn describe(snapshot: &BeforeSnapshot) -> Vec<String> {
    let mut active: Vec<_> = snapshot.active_parsers.iter().copied().collect();
    active.sort_by_key(|(id, offset)| (id.as_u32(), *offset));
    vec![
        format!("{:?}", snapshot.input),
        format!("{:?}", snapshot.diagnostics),
        format!("{:?}", snapshot.dsl_stack),
        format!("{:?}", snapshot.context_bridge),
        format!("{:?}", snapshot.embedded_parent_dsl_stack),
        format!("{:?}", snapshot.embedded_lsp_registry),
        format!("{:?}", snapshot.recovered),
        format!("{active:?}"),
        format!("{:?}", snapshot.left_recursion_roots),
        format!("{:?}", snapshot.recoveries),
        format!("{:?}", snapshot.recover_resync_bytes),
        format!("{:?}", snapshot.space),
        format!("{:?}", snapshot.layout_profile),
        format!("{:?}", snapshot.layout_pending),
        format!("{:?}", snapshot.layout_stack),
        format!("{:?}", snapshot.identifier_profile),
        format!("{:?}", snapshot.meta_registry),
        format!("{:?}", snapshot.meta_rule_stack),
        format!("{:?}", snapshot.observed_tokens),
        format!("{:?}", snapshot.cst_builder),
    ]
}

fn fill(state: &mut ParseState, id: ParserId, phase: usize) {
    state.input = Input::new(if phase == 0 { "aβ\n" } else { "新入力" });
    let pos = state.input.position();
    state.diagnostics = vec![ParseError::new(format!("診断{phase}"), pos)];
    state.dsl_stack = vec![format!("dsl{phase}")];
    state.context_bridge = Some(ContextBridge::Custom(Arc::new(|| {})));
    state.embedded_parent_dsl_stack = vec![format!("parent{phase}")];
    state.embedded_lsp_registry = EmbeddedLspRegistry::default();
    state.embedded_lsp_registry.register_route(
        Span::new(pos, pos),
        format!("child{phase}"),
        crate::lsp::LspServer::new(),
    );
    state.recovered = phase == 0;
    state.active_parsers = [(id, phase)].into_iter().collect();
    state.left_recursion_roots = vec![id];
    state.recoveries = phase + 2;
    state.recover_resync_bytes = phase + 5;
    state.space = Some(Parser::with_id(id, |state| Reply::Err {
        error: ParseError::new("固定space", state.input().position()),
        consumed: false,
        committed: false,
    }));
    state.layout_profile = Some(LayoutProfile {
        indent_token: format!("indent{phase}"),
        ..LayoutProfile::default()
    });
    state.layout_pending = [format!("pending{phase}")].into_iter().collect();
    state.layout_stack = vec![phase, phase + 1];
    state.identifier_profile = if phase == 0 {
        IdentifierProfile::Unicode
    } else {
        IdentifierProfile::AsciiCompat
    };
    state.meta_registry = ParseMetaRegistry::default();
    state
        .meta_registry
        .register(id, ParserMetaKind::Rule, format!("rule{phase}"), None);
    state.meta_rule_stack = vec![id];
    state.observed_tokens = vec![ObservedToken {
        kind: format!("token{phase}"),
        span: Span::new(pos, pos),
    }];
    let mut cst = CstBuilder::new(pos);
    cst.push_token(super::super::CstToken {
        kind: crate::text::String::from_slice("token"),
        text: crate::text::String::from_slice("β"),
        span: Span::new(pos, pos),
    });
    state.cst_builder = Some(cst);
}

#[test]
fn snapshot_restores_twenty_fields_in_order_and_preserves_ten_execution_wide_fields() {
    let id = ParserId::fresh();
    let mut state = ParseState::new("", RunConfig::default());
    fill(&mut state, id, 0);
    let original = state.before_snapshot();
    let current = state.snapshot();
    let expected = describe(&original);
    for phase in 1..=4 {
        fill(&mut state, id, phase);
        state.run_config.require_eof = true;
        state.memo.clear();
        state.memo.insert((id, phase), Box::new(phase));
        state.observer = Some(ParseObserver::new(true, None));
        state.observer.as_mut().unwrap().record_packrat_hit();
        state.left_recursion_auto_roots = [id].into_iter().collect();
        state.left_recursion_memo_keys = vec![(id, phase)];
        state.left_recursion_memo_marks = vec![phase];
        state.recover_config = RecoverConfig {
            max_recoveries: Some(phase),
            ..RecoverConfig::default()
        };
        state.parser_invocations = phase + 7;
        state.backtrack_count = phase + 9;
        state.budget_error = Some(ParseError::new("除外budget", state.input().position()));
        let excluded_before = format!(
            "{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}",
            state.observer,
            state.recover_config,
            state.left_recursion_memo_keys,
            state.left_recursion_memo_marks,
            state.parser_invocations,
            state.backtrack_count,
            state.budget_error
        );
        if phase % 2 == 0 {
            state.before_restore(&original);
        } else {
            state.restore(&current);
        }
        assert_eq!(describe(&state.before_snapshot()), expected);
        assert!(state.run_config.require_eof);
        assert_eq!(
            state
                .memo
                .get(&(id, phase))
                .and_then(|entry| entry.downcast_ref::<usize>()),
            Some(&phase)
        );
        assert!(state.left_recursion_auto_roots.contains(&id));
        let excluded_after = format!(
            "{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}",
            state.observer,
            state.recover_config,
            state.left_recursion_memo_keys,
            state.left_recursion_memo_marks,
            state.parser_invocations,
            state.backtrack_count,
            state.budget_error
        );
        assert_eq!(excluded_after, excluded_before);
    }
}
