//! Shared lexer engine for the G4 [`LexerSpec`].

use crate::lexer::{
    verify_lexer_spec, LexToken, LexemeSpan, LexerDiagnostic, LexerPattern, LexerRule, LexerSpec,
    ModeAction, ScalarRange, SourcePosition, SourceSpan, TokenChannel,
};
use regex_syntax::hir::{Class, HirKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct CompiledLexer {
    spec: LexerSpec,
    rules: Vec<CompiledRule>,
}

impl PartialEq for CompiledLexer {
    fn eq(&self, other: &Self) -> bool {
        self.spec == other.spec
    }
}

impl Eq for CompiledLexer {}

#[derive(Clone, Debug)]
struct CompiledRule {
    rule: LexerRule,
    name: Arc<String>,
    channel: Arc<TokenChannel>,
    nfa: Nfa,
}

#[derive(Clone, Debug)]
struct Nfa {
    states: Vec<NfaState>,
    start: usize,
    epsilon_closures: Vec<Vec<usize>>,
}

#[derive(Clone, Debug, Default)]
struct NfaState {
    epsilon: Vec<usize>,
    transitions: Vec<(CharMatcher, usize)>,
    accepting: bool,
}

#[derive(Clone, Debug)]
enum CharMatcher {
    Exact(char),
    Any,
    Ranges(Vec<ScalarRange>),
    Unicode(UnicodeMatcher),
}

#[derive(Clone, Debug)]
struct UnicodeMatcher {
    /// Generated for a single scalar from the Unicode 16.0.0 tables in `regex-syntax 0.8.8`.
    ranges: Vec<ScalarRange>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MatchOutcome {
    NoMatch,
    Matched(usize),
    TokenTooLarge,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerOutput {
    pub source_id: String,
    /// Original text for projecting token values. Omitted from the public JSON projection.
    #[serde(rename = "_source")]
    source: Arc<String>,
    /// All tokens produced by the matcher, including `hidden` tokens for auditing.
    pub tokens: Arc<Vec<LexToken>>,
    pub diagnostics: Vec<LexerDiagnostic>,
    /// Whether lexing finished without a resource failure, mode failure, or runtime ambiguity.
    pub complete: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerMemoryAttribution {
    pub token_count: u64,
    pub token_capacity: u64,
    pub token_vector_bytes: u64,
    pub embedded_span_bytes: u64,
    pub source_bytes: u64,
    pub source_id_bytes: u64,
    pub unique_rule_label_bytes: u64,
    pub unique_mode_label_bytes: u64,
    pub unique_named_channel_bytes: u64,
    pub diagnostic_owned_bytes: u64,
    pub estimated_owned_bytes: u64,
    pub estimated_bytes_per_token_milli: u64,
}

impl LexerOutput {
    fn tokens_mut(&mut self) -> &mut Vec<LexToken> {
        Arc::get_mut(&mut self.tokens).expect("lexer output tokens are unique while tokenizing")
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Returns main and invalid tokens consumed by ordinary token parsers.
    pub fn semantic_tokens(&self) -> impl Iterator<Item = &LexToken> {
        self.tokens.iter().filter(|token| {
            token.token_kind().is_none() || matches!(token.channel(), TokenChannel::Main)
        })
    }

    /// Includes trivia and named channels. Only explicitly hidden tokens are omitted.
    pub fn lossless_tokens(&self) -> impl Iterator<Item = &LexToken> {
        self.tokens
            .iter()
            .filter(|token| !matches!(token.channel(), TokenChannel::Hidden))
    }

    pub fn named_tokens<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a LexToken> {
        self.tokens.iter().filter(
            move |token| matches!(token.channel(), TokenChannel::Named(channel) if channel == name),
        )
    }

    pub fn memory_attribution(&self) -> LexerMemoryAttribution {
        let rules = self
            .tokens
            .iter()
            .filter_map(LexToken::rule)
            .collect::<BTreeSet<_>>();
        let modes = self
            .tokens
            .iter()
            .map(LexToken::mode)
            .collect::<BTreeSet<_>>();
        let named_channels = self
            .tokens
            .iter()
            .filter_map(|token| match token.channel() {
                TokenChannel::Named(name) => Some(name.as_str()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let sum_lengths =
            |values: &BTreeSet<&str>| values.iter().map(|value| value.len() as u64).sum::<u64>();
        let diagnostic_owned_bytes = self
            .diagnostics
            .iter()
            .map(|diagnostic| {
                diagnostic.code.len() as u64
                    + diagnostic
                        .rule
                        .as_deref()
                        .map_or(0, |value| value.len() as u64)
                    + diagnostic
                        .related_rule
                        .as_deref()
                        .map_or(0, |value| value.len() as u64)
                    + diagnostic
                        .mode
                        .as_deref()
                        .map_or(0, |value| value.len() as u64)
            })
            .sum::<u64>();
        let token_count = self.tokens.len() as u64;
        let token_capacity = self.tokens.capacity() as u64;
        let token_vector_bytes =
            token_capacity.saturating_mul(std::mem::size_of::<LexToken>() as u64);
        let embedded_span_bytes =
            token_count.saturating_mul((6 * std::mem::size_of::<u32>()) as u64);
        let source_bytes = self.source.len() as u64;
        let source_id_bytes = self.source_id.len() as u64;
        let unique_rule_label_bytes = sum_lengths(&rules);
        let unique_mode_label_bytes = sum_lengths(&modes);
        let unique_named_channel_bytes = sum_lengths(&named_channels);
        let estimated_owned_bytes = token_vector_bytes
            .saturating_add(source_bytes)
            .saturating_add(source_id_bytes)
            .saturating_add(unique_rule_label_bytes)
            .saturating_add(unique_mode_label_bytes)
            .saturating_add(unique_named_channel_bytes)
            .saturating_add(diagnostic_owned_bytes);
        LexerMemoryAttribution {
            token_count,
            token_capacity,
            token_vector_bytes,
            embedded_span_bytes,
            source_bytes,
            source_id_bytes,
            unique_rule_label_bytes,
            unique_mode_label_bytes,
            unique_named_channel_bytes,
            diagnostic_owned_bytes,
            estimated_owned_bytes,
            estimated_bytes_per_token_milli: estimated_owned_bytes
                .saturating_mul(1_000)
                .checked_div(token_count)
                .unwrap_or(0),
        }
    }

    pub fn projected_json(&self, lossless: bool) -> Result<String, serde_json::Error> {
        let tokens: Vec<_> = if lossless {
            self.lossless_tokens().cloned().collect()
        } else {
            self.semantic_tokens().cloned().collect()
        };
        serde_json::to_string(&serde_json::json!({
            "source_id": self.source_id,
            "tokens": tokens,
            "diagnostics": self.diagnostics,
            "complete": self.complete,
        }))
    }
}

impl CompiledLexer {
    pub fn compile(spec: LexerSpec) -> Result<Self, Vec<LexerDiagnostic>> {
        verify_lexer_spec(&spec)?;
        let mut rules = Vec::with_capacity(spec.rules.len());
        let mut used_states = 0usize;
        let mut diagnostics = Vec::new();
        for rule in &spec.rules {
            let remaining = spec.limits.max_pattern_states.saturating_sub(used_states);
            match Nfa::compile(&rule.pattern, remaining) {
                Ok(nfa) => {
                    used_states = used_states.saturating_add(nfa.states.len());
                    rules.push(CompiledRule {
                        rule: rule.clone(),
                        name: Arc::new(rule.name.clone()),
                        channel: Arc::new(rule.channel.clone()),
                        nfa,
                    });
                }
                Err(CompileFailure::PatternTooLarge) => diagnostics.push(diagnostic_for_rule(
                    "parse.lexer.pattern_too_large",
                    &rule.name,
                )),
                Err(CompileFailure::UnicodePropertyUnknown) => diagnostics.push(
                    diagnostic_for_rule("parse.lexer.unicode_property_unknown", &rule.name),
                ),
            }
        }
        if diagnostics.is_empty() {
            Ok(Self { spec, rules })
        } else {
            sort_diagnostics(&mut diagnostics);
            Err(diagnostics)
        }
    }

    pub fn tokenize(&self, source_id: impl Into<String>, source: &str) -> LexerOutput {
        self.tokenize_shared(source_id.into(), Arc::new(source.to_owned()))
    }

    pub fn tokenize_owned(&self, source_id: impl Into<String>, source: String) -> LexerOutput {
        self.tokenize_shared(source_id.into(), Arc::new(source))
    }

    pub fn tokenize_shared_source(
        &self,
        source_id: impl Into<String>,
        source: Arc<String>,
    ) -> LexerOutput {
        self.tokenize_shared(source_id.into(), source)
    }

    fn tokenize_shared(&self, source_id: String, shared_source: Arc<String>) -> LexerOutput {
        let source = shared_source.as_str();
        let shared_source_id = Arc::new(source_id.clone());
        let mut output = LexerOutput {
            source_id: source_id.clone(),
            source: Arc::clone(&shared_source),
            // With dense token streams, normal `Vec` doubling can leave capacity at
            // 1.5 times the final token count or more. Start small and observe a prefix
            // before using the density estimate below to reserve close to the actual count.
            tokens: Arc::new(Vec::with_capacity(source.len().min(4_096))),
            diagnostics: Vec::new(),
            complete: true,
        };
        if source.len() >= u32::MAX as usize {
            output.diagnostics.push(runtime_diagnostic(
                "parse.lexer.source_too_large",
                None,
                None,
                Some(self.spec.initial_mode.clone()),
                SourceSpan {
                    source_id: shared_source_id,
                    start: SourcePosition {
                        byte: 0,
                        line: 1,
                        column: 1,
                    },
                    end: SourcePosition {
                        byte: 0,
                        line: 1,
                        column: 1,
                    },
                },
            ));
            output.complete = false;
            return output;
        }
        let main_channel = Arc::new(TokenChannel::Main);
        let rule_metadata: Vec<Vec<_>> = self
            .rules
            .iter()
            .map(|compiled| {
                compiled
                    .rule
                    .active_modes
                    .iter()
                    .map(|mode| {
                        let mode = Arc::new(mode.clone());
                        (
                            Arc::clone(&mode),
                            LexToken::metadata(
                                Arc::clone(&shared_source_id),
                                Some(Arc::clone(&compiled.name)),
                                Arc::clone(&compiled.channel),
                                mode,
                            ),
                        )
                    })
                    .collect()
            })
            .collect();
        let mut invalid_metadata = BTreeMap::<String, Arc<_>>::new();
        let mut cursor = 0usize;
        let mut position = SourcePosition {
            byte: 0,
            line: 1,
            column: 1,
        };
        let mut modes = vec![ModeFrame {
            mode: Arc::new(self.spec.initial_mode.clone()),
            entered_at: 0,
            entered_position: position,
        }];
        let mut match_scratch: Vec<_> = self
            .rules
            .iter()
            .map(|compiled| NfaScratch::new(compiled.nfa.states.len()))
            .collect();
        let mut candidates = Vec::with_capacity(self.rules.len());
        let mut token_capacity_forecasted = false;

        while cursor < source.len() {
            let current_mode = modes
                .last()
                .expect("initial mode frame exists")
                .mode
                .clone();
            candidates.clear();
            let mut oversized_rule = None;
            for (index, compiled) in self.rules.iter().enumerate() {
                if !compiled
                    .rule
                    .active_modes
                    .iter()
                    .any(|mode| mode == current_mode.as_ref())
                {
                    continue;
                }
                match compiled.nfa.match_prefix(
                    &source[cursor..],
                    self.spec.limits.max_token_bytes,
                    &mut match_scratch[index],
                ) {
                    MatchOutcome::Matched(length) => candidates.push(Candidate {
                        rule_index: index,
                        length,
                        priority: compiled.rule.priority,
                        compiled,
                    }),
                    MatchOutcome::TokenTooLarge => {
                        oversized_rule = Some(compiled.rule.name.clone());
                        break;
                    }
                    MatchOutcome::NoMatch => {}
                }
            }

            if let Some(rule) = oversized_rule {
                let end = next_scalar_end(source, cursor);
                output.diagnostics.push(runtime_diagnostic(
                    "parse.lexer.token_too_large",
                    Some(rule),
                    None,
                    Some(current_mode.to_string()),
                    make_span(&source_id, source, cursor, end, position),
                ));
                output.complete = false;
                break;
            }

            if candidates.is_empty() {
                let end = next_scalar_end(source, cursor);
                let end_position = advance_position(source, cursor, end, position);
                let span = SourceSpan {
                    source_id: Arc::clone(&shared_source_id),
                    start: position,
                    end: end_position,
                };
                output.diagnostics.push(runtime_diagnostic(
                    "parse.lexer.invalid_character",
                    None,
                    None,
                    Some(current_mode.to_string()),
                    span.clone(),
                ));
                let metadata = Arc::clone(
                    invalid_metadata
                        .entry(current_mode.to_string())
                        .or_insert_with(|| {
                            LexToken::metadata(
                                Arc::clone(&shared_source_id),
                                None,
                                Arc::clone(&main_channel),
                                Arc::clone(&current_mode),
                            )
                        }),
                );
                output.tokens_mut().push(
                    LexToken::new_shared(
                        None,
                        LexemeSpan { start: cursor, end },
                        span.start,
                        span.end,
                        metadata,
                    )
                    .expect("source size was checked against compact token range"),
                );
                reserve_token_capacity_from_density(
                    output.tokens_mut(),
                    source.len(),
                    end,
                    &mut token_capacity_forecasted,
                );
                cursor = end;
                position = end_position;
                continue;
            }

            candidates.sort_by(|left, right| {
                right
                    .length
                    .cmp(&left.length)
                    .then_with(|| right.priority.cmp(&left.priority))
                    .then_with(|| left.compiled.rule.name.cmp(&right.compiled.rule.name))
            });
            let winner = &candidates[0];
            let tied = candidates.get(1).filter(|candidate| {
                candidate.length == winner.length && candidate.priority == winner.priority
            });
            if let Some(tied) = tied {
                let end = cursor + winner.length;
                output.diagnostics.push(runtime_diagnostic(
                    "parse.lexer.rule_ambiguous",
                    Some(winner.compiled.rule.name.clone()),
                    Some(tied.compiled.rule.name.clone()),
                    Some(current_mode.to_string()),
                    make_span(&source_id, source, cursor, end, position),
                ));
                output.complete = false;
                break;
            }

            let rule = &winner.compiled.rule;
            let end = cursor + winner.length;
            let end_position = advance_position(source, cursor, end, position);
            let metadata = rule_metadata[winner.rule_index]
                .iter()
                .find(|(mode, _)| mode.as_str() == current_mode.as_str())
                .map(|(_, metadata)| Arc::clone(metadata))
                .expect("active rule mode has prebuilt token metadata");
            output.tokens_mut().push(
                LexToken::new_shared(
                    Some(rule.token_kind),
                    LexemeSpan { start: cursor, end },
                    position,
                    end_position,
                    metadata,
                )
                .expect("source size was checked against compact token range"),
            );
            reserve_token_capacity_from_density(
                output.tokens_mut(),
                source.len(),
                end,
                &mut token_capacity_forecasted,
            );
            cursor = end;
            position = end_position;

            match &rule.mode_action {
                ModeAction::Stay => {}
                ModeAction::Push(mode) => {
                    if modes.len() >= self.spec.limits.max_mode_depth {
                        output.diagnostics.push(runtime_diagnostic(
                            "parse.lexer.mode_stack_overflow",
                            Some(rule.name.clone()),
                            None,
                            Some(mode.clone()),
                            output
                                .tokens
                                .last()
                                .expect("token was emitted")
                                .source_span(),
                        ));
                        output.complete = false;
                        break;
                    }
                    modes.push(ModeFrame {
                        mode: Arc::new(mode.clone()),
                        entered_at: cursor,
                        entered_position: position,
                    });
                }
                ModeAction::Pop => {
                    if modes.len() == 1 {
                        output.diagnostics.push(runtime_diagnostic(
                            "parse.lexer.mode_stack_underflow",
                            Some(rule.name.clone()),
                            None,
                            Some(current_mode.to_string()),
                            output
                                .tokens
                                .last()
                                .expect("token was emitted")
                                .source_span(),
                        ));
                        output.complete = false;
                        break;
                    }
                    modes.pop();
                }
                ModeAction::Replace(mode) => {
                    let frame = modes.last_mut().expect("mode frame exists");
                    frame.mode = Arc::new(mode.clone());
                    frame.entered_at = cursor;
                    frame.entered_position = position;
                }
            }
        }

        if output.complete {
            let frame = modes.last().expect("initial mode frame exists");
            if modes.len() > 1 || frame.mode.as_str() != self.spec.initial_mode {
                output.diagnostics.push(runtime_diagnostic(
                    "parse.lexer.unterminated_token",
                    None,
                    None,
                    Some(frame.mode.to_string()),
                    SourceSpan {
                        source_id: shared_source_id,
                        start: frame.entered_position,
                        end: position,
                    },
                ));
                output.complete = false;
            }
        }
        sort_diagnostics(&mut output.diagnostics);
        output
    }

    pub fn tokenize_bytes(&self, source_id: impl Into<String>, source: &[u8]) -> LexerOutput {
        let source_id = source_id.into();
        match std::str::from_utf8(source) {
            Ok(text) => self.tokenize(source_id, text),
            Err(error) => {
                let valid = error.valid_up_to();
                let valid_text = std::str::from_utf8(&source[..valid]).unwrap_or("");
                let start = advance_position(
                    valid_text,
                    0,
                    valid_text.len(),
                    SourcePosition {
                        byte: 0,
                        line: 1,
                        column: 1,
                    },
                );
                let invalid_len = error.error_len().unwrap_or(1);
                let end_byte = valid.saturating_add(invalid_len).min(source.len());
                let mut end = start;
                end.byte = end_byte;
                LexerOutput {
                    source_id: source_id.clone(),
                    source: Arc::new(valid_text.to_owned()),
                    tokens: Arc::new(Vec::new()),
                    diagnostics: vec![runtime_diagnostic(
                        "parse.lexer.invalid_utf8",
                        None,
                        None,
                        None,
                        SourceSpan {
                            source_id: Arc::new(source_id.clone()),
                            start,
                            end,
                        },
                    )],
                    complete: false,
                }
            }
        }
    }
}

/// Estimates token density from a prefix of at least 64 KiB and calls
/// `reserve_exact` for the expected total. A 65/64 margin and re-estimation
/// when capacity is exhausted account for density changes without normal `Vec` doubling.
fn reserve_token_capacity_from_density(
    tokens: &mut Vec<LexToken>,
    source_len: usize,
    consumed_bytes: usize,
    forecasted: &mut bool,
) {
    const SAMPLE_BYTES: usize = 64 * 1024;
    if consumed_bytes < SAMPLE_BYTES
        || tokens.is_empty()
        || (*forecasted && tokens.len() < tokens.capacity())
    {
        return;
    }
    *forecasted = true;
    let projected = (source_len as u128)
        .saturating_mul(tokens.len() as u128)
        .saturating_add(consumed_bytes as u128 - 1)
        / consumed_bytes as u128;
    let with_margin = projected.saturating_mul(65).saturating_add(63) / 64;
    let target = usize::try_from(with_margin)
        .unwrap_or(usize::MAX)
        // Each token consumes at least one nonempty scalar, so the byte count is an upper bound.
        .min(source_len)
        .max(tokens.len());
    if target > tokens.capacity() {
        tokens.reserve_exact(target - tokens.len());
    }
}

#[derive(Clone, Debug)]
struct ModeFrame {
    mode: Arc<String>,
    entered_at: usize,
    entered_position: SourcePosition,
}

#[derive(Clone, Debug)]
struct Candidate<'a> {
    rule_index: usize,
    length: usize,
    priority: i32,
    compiled: &'a CompiledRule,
}

#[derive(Clone, Debug)]
struct NfaScratch {
    active: Vec<usize>,
    next: Vec<usize>,
    marks: Vec<u32>,
    generation: u32,
}

impl NfaScratch {
    fn new(states: usize) -> Self {
        Self {
            active: Vec::with_capacity(states),
            next: Vec::with_capacity(states),
            marks: vec![0; states],
            generation: 0,
        }
    }

    fn begin_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.marks.fill(0);
            self.generation = 1;
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum CompileFailure {
    PatternTooLarge,
    UnicodePropertyUnknown,
}

impl Nfa {
    fn compile(pattern: &LexerPattern, max_states: usize) -> Result<Self, CompileFailure> {
        let mut builder = NfaBuilder {
            states: Vec::new(),
            max_states,
        };
        let (start, end) = builder.compile_pattern(pattern)?;
        builder.states[end].accepting = true;
        let epsilon_closures = (0..builder.states.len())
            .map(|state| epsilon_closure_for(&builder.states, state))
            .collect();
        Ok(Self {
            states: builder.states,
            start,
            epsilon_closures,
        })
    }

    fn match_prefix(
        &self,
        input: &str,
        max_token_bytes: usize,
        scratch: &mut NfaScratch,
    ) -> MatchOutcome {
        scratch.active.clear();
        scratch
            .active
            .extend_from_slice(&self.epsilon_closures[self.start]);
        let mut best = scratch
            .active
            .iter()
            .any(|state| self.states[*state].accepting)
            .then_some(0usize);
        for (offset, ch) in input.char_indices() {
            let end = offset + ch.len_utf8();
            scratch.next.clear();
            scratch.begin_generation();
            for state in &scratch.active {
                for (matcher, target) in &self.states[*state].transitions {
                    if matcher.matches(ch) {
                        for closure_state in &self.epsilon_closures[*target] {
                            if scratch.marks[*closure_state] != scratch.generation {
                                scratch.marks[*closure_state] = scratch.generation;
                                scratch.next.push(*closure_state);
                            }
                        }
                    }
                }
            }
            if scratch.next.is_empty() {
                break;
            }
            if end > max_token_bytes {
                return MatchOutcome::TokenTooLarge;
            }
            std::mem::swap(&mut scratch.active, &mut scratch.next);
            if scratch
                .active
                .iter()
                .any(|state| self.states[*state].accepting)
            {
                best = Some(end);
            }
        }
        match best {
            Some(0) | None => MatchOutcome::NoMatch,
            Some(end) => MatchOutcome::Matched(end),
        }
    }
}

fn epsilon_closure_for(states: &[NfaState], seed: usize) -> Vec<usize> {
    let mut seen = vec![false; states.len()];
    let mut closure = Vec::new();
    let mut stack = vec![seed];
    while let Some(state) = stack.pop() {
        if !seen[state] {
            seen[state] = true;
            closure.push(state);
            stack.extend(states[state].epsilon.iter().copied());
        }
    }
    closure.sort_unstable();
    closure
}

struct NfaBuilder {
    states: Vec<NfaState>,
    max_states: usize,
}

impl NfaBuilder {
    fn state(&mut self) -> Result<usize, CompileFailure> {
        if self.states.len() >= self.max_states {
            return Err(CompileFailure::PatternTooLarge);
        }
        let id = self.states.len();
        self.states.push(NfaState::default());
        Ok(id)
    }

    fn epsilon_fragment(&mut self) -> Result<(usize, usize), CompileFailure> {
        let start = self.state()?;
        let end = self.state()?;
        self.states[start].epsilon.push(end);
        Ok((start, end))
    }

    fn matcher_fragment(&mut self, matcher: CharMatcher) -> Result<(usize, usize), CompileFailure> {
        let start = self.state()?;
        let end = self.state()?;
        self.states[start].transitions.push((matcher, end));
        Ok((start, end))
    }

    fn compile_pattern(
        &mut self,
        pattern: &LexerPattern,
    ) -> Result<(usize, usize), CompileFailure> {
        match pattern {
            LexerPattern::Empty => self.epsilon_fragment(),
            LexerPattern::Literal { text } => {
                let start = self.state()?;
                let mut cursor = start;
                for ch in text.chars() {
                    let next = self.state()?;
                    self.states[cursor]
                        .transitions
                        .push((CharMatcher::Exact(ch), next));
                    cursor = next;
                }
                Ok((start, cursor))
            }
            LexerPattern::AnyChar => self.matcher_fragment(CharMatcher::Any),
            LexerPattern::CharClass { ranges } => {
                self.matcher_fragment(CharMatcher::Ranges(ranges.clone()))
            }
            LexerPattern::UnicodeProperty { property, value } => self.matcher_fragment(
                CharMatcher::Unicode(UnicodeMatcher::compile(property, value)?),
            ),
            LexerPattern::Sequence { parts } => {
                let start = self.state()?;
                let mut cursor = start;
                for part in parts {
                    let (part_start, part_end) = self.compile_pattern(part)?;
                    self.states[cursor].epsilon.push(part_start);
                    cursor = part_end;
                }
                Ok((start, cursor))
            }
            LexerPattern::Choice { alternatives } => {
                let start = self.state()?;
                let end = self.state()?;
                for alternative in alternatives {
                    let (alternative_start, alternative_end) = self.compile_pattern(alternative)?;
                    self.states[start].epsilon.push(alternative_start);
                    self.states[alternative_end].epsilon.push(end);
                }
                Ok((start, end))
            }
            LexerPattern::Repeat { child, min, max } => {
                let start = self.state()?;
                let mut cursor = start;
                for _ in 0..*min {
                    let (child_start, child_end) = self.compile_pattern(child)?;
                    self.states[cursor].epsilon.push(child_start);
                    cursor = child_end;
                }
                let end = self.state()?;
                match max {
                    None => {
                        let (child_start, child_end) = self.compile_pattern(child)?;
                        self.states[cursor].epsilon.extend([end, child_start]);
                        self.states[child_end].epsilon.extend([end, child_start]);
                    }
                    Some(max) => {
                        for _ in *min..*max {
                            self.states[cursor].epsilon.push(end);
                            let (child_start, child_end) = self.compile_pattern(child)?;
                            self.states[cursor].epsilon.push(child_start);
                            cursor = child_end;
                        }
                        self.states[cursor].epsilon.push(end);
                    }
                }
                Ok((start, end))
            }
            LexerPattern::Unknown => Err(CompileFailure::PatternTooLarge),
        }
    }
}

impl CharMatcher {
    fn matches(&self, ch: char) -> bool {
        match self {
            Self::Exact(expected) => ch == *expected,
            Self::Any => true,
            Self::Ranges(ranges) => ranges
                .iter()
                .any(|range| range.start <= ch as u32 && ch as u32 <= range.end),
            Self::Unicode(property) => property.matches(ch),
        }
    }
}

impl UnicodeMatcher {
    fn compile(property: &str, value: &str) -> Result<Self, CompileFailure> {
        if !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == ' ')
        {
            return Err(CompileFailure::UnicodePropertyUnknown);
        }
        let class = match property {
            "general_category" => format!(r"\p{{gc={value}}}"),
            "script" => format!(r"\p{{sc={value}}}"),
            "binary" => format!(r"\p{{{value}}}"),
            _ => return Err(CompileFailure::UnicodePropertyUnknown),
        };
        let hir = regex_syntax::Parser::new()
            .parse(&class)
            .map_err(|_| CompileFailure::UnicodePropertyUnknown)?;
        let HirKind::Class(Class::Unicode(unicode)) = hir.kind() else {
            return Err(CompileFailure::UnicodePropertyUnknown);
        };
        let ranges = unicode
            .iter()
            .map(|range| ScalarRange {
                start: range.start() as u32,
                end: range.end() as u32,
            })
            .collect();
        Ok(Self { ranges })
    }

    fn matches(&self, ch: char) -> bool {
        let scalar = ch as u32;
        self.ranges
            .binary_search_by(|range| {
                if range.end < scalar {
                    std::cmp::Ordering::Less
                } else if range.start > scalar {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }
}

pub fn canonical_unicode_ranges(property: &str, value: &str) -> Option<Vec<ScalarRange>> {
    UnicodeMatcher::compile(property, value)
        .map(|matcher| matcher.ranges)
        .ok()
}

fn next_scalar_end(source: &str, cursor: usize) -> usize {
    cursor
        + source[cursor..]
            .chars()
            .next()
            .expect("cursor is before EOF")
            .len_utf8()
}

fn advance_position(
    source: &str,
    start: usize,
    end: usize,
    position: SourcePosition,
) -> SourcePosition {
    let previous_was_cr = start > 0 && source.as_bytes()[start - 1] == b'\r';
    position.advance(&source[start..end], previous_was_cr)
}

fn make_span(
    source_id: &str,
    source: &str,
    start: usize,
    end: usize,
    start_position: SourcePosition,
) -> SourceSpan {
    SourceSpan {
        source_id: Arc::new(source_id.to_owned()),
        start: start_position,
        end: advance_position(source, start, end, start_position),
    }
}

fn diagnostic_for_rule(code: &str, rule: &str) -> LexerDiagnostic {
    LexerDiagnostic {
        code: code.into(),
        rule: Some(rule.into()),
        related_rule: None,
        mode: None,
        span: None,
    }
}

fn runtime_diagnostic(
    code: &str,
    rule: Option<String>,
    related_rule: Option<String>,
    mode: Option<String>,
    span: SourceSpan,
) -> LexerDiagnostic {
    LexerDiagnostic {
        code: code.into(),
        rule,
        related_rule,
        mode,
        span: Some(span),
    }
}

fn sort_diagnostics(diagnostics: &mut Vec<LexerDiagnostic>) {
    diagnostics.sort_by(|left, right| {
        (
            left.span.as_ref().map(|span| span.start.byte),
            &left.code,
            &left.mode,
            &left.rule,
            &left.related_rule,
        )
            .cmp(&(
                right.span.as_ref().map(|span| span.start.byte),
                &right.code,
                &right.mode,
                &right.rule,
                &right.related_rule,
            ))
    });
    diagnostics.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::{LexerLimits, LEXER_FORMAT_VERSION};
    use std::collections::BTreeMap;

    fn literal_rule(
        name: &str,
        kind: u32,
        text: &str,
        priority: i32,
        channel: TokenChannel,
        mode: &str,
        action: ModeAction,
    ) -> LexerRule {
        LexerRule {
            name: name.into(),
            token_kind: kind,
            pattern: LexerPattern::Literal { text: text.into() },
            priority,
            channel,
            active_modes: vec![mode.into()],
            mode_action: action,
        }
    }

    fn spec(modes: &[&str], rules: Vec<LexerRule>) -> LexerSpec {
        LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: modes.iter().map(|mode| (*mode).into()).collect(),
            rules,
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        }
    }

    fn repeat(child: LexerPattern, min: u32) -> LexerPattern {
        LexerPattern::Repeat {
            child: Box::new(child),
            min,
            max: None,
        }
    }

    #[test]
    fn lexer_resolves_keywords_identifiers_and_operators_by_longest_match_then_priority() {
        let identifier = LexerRule {
            name: "identifier".into(),
            token_kind: 2,
            pattern: LexerPattern::Sequence {
                parts: vec![
                    LexerPattern::Choice {
                        alternatives: vec![
                            LexerPattern::Literal { text: "_".into() },
                            LexerPattern::UnicodeProperty {
                                property: "binary".into(),
                                value: "XID_Start".into(),
                            },
                        ],
                    },
                    repeat(
                        LexerPattern::UnicodeProperty {
                            property: "binary".into(),
                            value: "XID_Continue".into(),
                        },
                        0,
                    ),
                ],
            },
            priority: 10,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let whitespace = LexerRule {
            name: "whitespace".into(),
            token_kind: 3,
            pattern: repeat(
                LexerPattern::UnicodeProperty {
                    property: "binary".into(),
                    value: "White_Space".into(),
                },
                1,
            ),
            priority: 0,
            channel: TokenChannel::Trivia,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let lexer = CompiledLexer::compile(spec(
            &["default"],
            vec![
                literal_rule(
                    "keyword_if",
                    1,
                    "if",
                    20,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Stay,
                ),
                identifier,
                whitespace,
                literal_rule(
                    "equal",
                    4,
                    "=",
                    0,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Stay,
                ),
                literal_rule(
                    "equal_equal",
                    5,
                    "==",
                    0,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Stay,
                ),
            ],
        ))
        .unwrap();
        let output = lexer.tokenize("unicode", "if ifx λ == =");
        assert!(output.complete);
        assert!(output.diagnostics.is_empty());
        let kinds: Vec<_> = output.semantic_tokens().map(LexToken::token_kind).collect();
        assert_eq!(kinds, [Some(1), Some(2), Some(2), Some(5), Some(4)]);
        assert!(output.lossless_tokens().count() > output.semantic_tokens().count());
        let memory = output.memory_attribution();
        assert_eq!(memory.token_count, output.tokens.len() as u64);
        assert!(memory.token_capacity >= memory.token_count);
        assert_eq!(memory.source_bytes, "if ifx λ == =".len() as u64);
        assert!(memory.token_vector_bytes >= memory.embedded_span_bytes);
        assert!(memory.unique_rule_label_bytes > 0);
        assert!(memory.unique_mode_label_bytes > 0);
        assert!(memory.estimated_owned_bytes >= memory.token_vector_bytes);
        assert_eq!(
            memory.estimated_bytes_per_token_milli,
            memory.estimated_owned_bytes * 1_000 / memory.token_count
        );
        let empty = lexer.tokenize("empty", "").memory_attribution();
        assert_eq!(empty.token_count, 0);
        assert_eq!(empty.estimated_bytes_per_token_milli, 0);
    }

    #[test]
    fn dense_tokens_avoid_capacity_doubling_and_fat_pointer_regressions() {
        assert!(
            std::mem::size_of::<LexToken>() <= 32,
            "LexToken must remain compact enough for the fixed lexer memory budget"
        );
        let lexer = CompiledLexer::compile(spec(
            &["default"],
            vec![literal_rule(
                "a",
                1,
                "a",
                0,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            )],
        ))
        .unwrap();
        let source = "a".repeat(128 * 1024);
        let output = lexer.tokenize("dense", &source);
        let memory = output.memory_attribution();
        assert!(output.complete);
        assert_eq!(memory.token_count, source.len() as u64);
        assert!(memory.token_capacity <= memory.token_count + 4_096);
        assert!(memory.estimated_bytes_per_token_milli <= 125_000);
    }

    #[test]
    fn lexer_preserves_nested_comments_and_unterminated_modes_losslessly() {
        let trivia = TokenChannel::Trivia;
        let lexer = CompiledLexer::compile(spec(
            &["default", "comment"],
            vec![
                literal_rule(
                    "comment_open",
                    1,
                    "/*",
                    10,
                    trivia.clone(),
                    "default",
                    ModeAction::Push("comment".into()),
                ),
                literal_rule(
                    "comment_nested",
                    1,
                    "/*",
                    10,
                    trivia.clone(),
                    "comment",
                    ModeAction::Push("comment".into()),
                ),
                literal_rule(
                    "comment_close",
                    1,
                    "*/",
                    10,
                    trivia.clone(),
                    "comment",
                    ModeAction::Pop,
                ),
                LexerRule {
                    name: "comment_body".into(),
                    token_kind: 1,
                    pattern: LexerPattern::AnyChar,
                    priority: 0,
                    channel: trivia,
                    active_modes: vec!["comment".into()],
                    mode_action: ModeAction::Stay,
                },
            ],
        ))
        .unwrap();
        let complete = lexer.tokenize("comment", "/* a /* b */ c */");
        assert!(complete.complete);
        assert_eq!(complete.semantic_tokens().count(), 0);
        assert_eq!(complete.lossless_tokens().count(), complete.tokens.len());

        let incomplete = lexer.tokenize("comment", "/* a /* b */");
        assert!(!incomplete.complete);
        assert_eq!(incomplete.diagnostics.len(), 1);
        assert_eq!(
            incomplete.diagnostics[0].code,
            "parse.lexer.unterminated_token"
        );
        assert_eq!(
            incomplete.diagnostics[0].span.as_ref().unwrap().end.byte,
            12
        );
    }

    #[test]
    fn lexer_spans_preserve_crlf_and_unicode_scalar_columns() {
        let lexer = CompiledLexer::compile(spec(
            &["default"],
            vec![LexerRule {
                name: "scalar".into(),
                token_kind: 1,
                pattern: LexerPattern::AnyChar,
                priority: 0,
                channel: TokenChannel::Main,
                active_modes: vec!["default".into()],
                mode_action: ModeAction::Stay,
            }],
        ))
        .unwrap();
        let output = lexer.tokenize("position", "😀x\r\ny");
        assert!(output.complete);
        let spans: Vec<_> = output
            .tokens
            .iter()
            .map(|token| {
                (
                    token.source_span().end.byte,
                    token.source_span().end.line,
                    token.source_span().end.column,
                )
            })
            .collect();
        assert_eq!(
            spans,
            [(4, 1, 2), (5, 1, 3), (6, 2, 1), (7, 2, 1), (8, 2, 2)]
        );
    }

    #[test]
    fn lexer_rejects_runtime_ambiguity_invalid_utf8_and_resource_limit_violations() {
        let sequence_a = LexerRule {
            name: "sequence_a".into(),
            token_kind: 2,
            pattern: LexerPattern::Sequence {
                parts: vec![LexerPattern::Literal { text: "a".into() }],
            },
            priority: 0,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let lexer = CompiledLexer::compile(spec(
            &["default"],
            vec![
                literal_rule(
                    "literal_a",
                    1,
                    "a",
                    0,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Stay,
                ),
                sequence_a,
            ],
        ))
        .unwrap();
        let ambiguous = lexer.tokenize("ambiguous", "a");
        assert!(!ambiguous.complete);
        assert_eq!(ambiguous.diagnostics[0].code, "parse.lexer.rule_ambiguous");

        let invalid = lexer.tokenize_bytes("bytes", &[b'a', 0xFF, b'b']);
        assert!(!invalid.complete);
        assert_eq!(invalid.diagnostics[0].code, "parse.lexer.invalid_utf8");
        assert_eq!(invalid.diagnostics[0].span.as_ref().unwrap().start.byte, 1);

        let mut identifier = literal_rule(
            "long",
            1,
            "a",
            0,
            TokenChannel::Main,
            "default",
            ModeAction::Stay,
        );
        identifier.pattern = repeat(LexerPattern::Literal { text: "a".into() }, 1);
        let mut limited_spec = spec(&["default"], vec![identifier]);
        limited_spec.limits.max_token_bytes = 3;
        let limited = CompiledLexer::compile(limited_spec)
            .unwrap()
            .tokenize("limit", "aaaa");
        assert!(!limited.complete);
        assert_eq!(limited.diagnostics[0].code, "parse.lexer.token_too_large");
    }

    #[test]
    fn lexer_compilation_rejects_pattern_state_budget_and_unknown_unicode_values() {
        let mut large = literal_rule(
            "large",
            1,
            "abcdefgh",
            0,
            TokenChannel::Main,
            "default",
            ModeAction::Stay,
        );
        let mut large_spec = spec(&["default"], vec![large.clone()]);
        large_spec.limits.max_pattern_states = 2;
        assert_eq!(
            CompiledLexer::compile(large_spec).unwrap_err()[0].code,
            "parse.lexer.pattern_too_large"
        );

        large.pattern = LexerPattern::UnicodeProperty {
            property: "script".into(),
            value: "Future_Script".into(),
        };
        let error = CompiledLexer::compile(spec(&["default"], vec![large])).unwrap_err();
        assert_eq!(error[0].code, "parse.lexer.unicode_property_unknown");
    }

    #[test]
    fn lexer_executes_template_and_string_escape_mode_transitions() {
        let lexer = CompiledLexer::compile(spec(
            &["default", "template", "string"],
            vec![
                literal_rule(
                    "template_open",
                    1,
                    "{{",
                    20,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Push("template".into()),
                ),
                literal_rule(
                    "text",
                    2,
                    "x",
                    0,
                    TokenChannel::Main,
                    "default",
                    ModeAction::Stay,
                ),
                literal_rule(
                    "quote_open",
                    3,
                    "\"",
                    20,
                    TokenChannel::Main,
                    "template",
                    ModeAction::Push("string".into()),
                ),
                literal_rule(
                    "template_close",
                    4,
                    "}}",
                    20,
                    TokenChannel::Main,
                    "template",
                    ModeAction::Pop,
                ),
                literal_rule(
                    "escape_quote",
                    5,
                    "\\\"",
                    20,
                    TokenChannel::Main,
                    "string",
                    ModeAction::Stay,
                ),
                literal_rule(
                    "quote_close",
                    6,
                    "\"",
                    10,
                    TokenChannel::Main,
                    "string",
                    ModeAction::Pop,
                ),
                LexerRule {
                    name: "string_scalar".into(),
                    token_kind: 7,
                    pattern: LexerPattern::AnyChar,
                    priority: 0,
                    channel: TokenChannel::Main,
                    active_modes: vec!["string".into()],
                    mode_action: ModeAction::Stay,
                },
            ],
        ))
        .unwrap();
        let source = "x{{\"a\\\"b\"}}x";
        let output = lexer.tokenize("template", source);
        assert!(output.complete, "{:?}", output.diagnostics);
        assert_eq!(
            output
                .tokens
                .iter()
                .map(|token| &source[token.lexeme_span().start..token.lexeme_span().end])
                .collect::<Vec<_>>(),
            ["x", "{{", "\"", "a", "\\\"", "b", "\"", "}}", "x"]
        );
    }

    #[test]
    fn unicode_16_properties_distinguish_categories_and_script_extensions() {
        let decimal = LexerRule {
            name: "decimal".into(),
            token_kind: 1,
            pattern: LexerPattern::UnicodeProperty {
                property: "general_category".into(),
                value: "Nd".into(),
            },
            priority: 0,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let decimal_lexer = CompiledLexer::compile(spec(&["default"], vec![decimal])).unwrap();
        assert!(decimal_lexer.tokenize("nd", "٣").complete);
        assert_eq!(
            decimal_lexer.tokenize("nd", "²").diagnostics[0].code,
            "parse.lexer.invalid_character"
        );

        let han = LexerRule {
            name: "han".into(),
            token_kind: 2,
            pattern: LexerPattern::UnicodeProperty {
                property: "script".into(),
                value: "Han".into(),
            },
            priority: 0,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let han_output = CompiledLexer::compile(spec(&["default"], vec![han]))
            .unwrap()
            .tokenize("han-extension-h", "\u{31350}");
        assert!(han_output.complete, "{:?}", han_output.diagnostics);
    }

    #[test]
    fn lexer_enforces_mode_limits_and_repeated_runs_are_deterministic() {
        let mut limited_spec = spec(
            &["default"],
            vec![literal_rule(
                "push",
                1,
                "(",
                0,
                TokenChannel::Main,
                "default",
                ModeAction::Push("default".into()),
            )],
        );
        limited_spec.limits.max_mode_depth = 2;
        let lexer = CompiledLexer::compile(limited_spec).unwrap();
        let first = lexer.tokenize("mode", "((");
        assert!(!first.complete);
        assert_eq!(first.diagnostics[0].code, "parse.lexer.mode_stack_overflow");
        for _ in 0..32 {
            assert_eq!(lexer.tokenize("mode", "(("), first);
        }
    }

    #[test]
    fn lexer_tokenizes_json_subset_unicode_escapes_and_numbers_losslessly() {
        let mut rules = vec![
            literal_rule(
                "left_brace",
                1,
                "{",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "right_brace",
                2,
                "}",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "colon",
                3,
                ":",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "comma",
                4,
                ",",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "minus",
                5,
                "-",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "dot",
                6,
                ".",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "plus",
                7,
                "+",
                10,
                TokenChannel::Main,
                "default",
                ModeAction::Stay,
            ),
            literal_rule(
                "quote_open",
                8,
                "\"",
                20,
                TokenChannel::Main,
                "default",
                ModeAction::Push("string".into()),
            ),
            literal_rule(
                "unicode_escape",
                9,
                "\\u03bb",
                20,
                TokenChannel::Main,
                "string",
                ModeAction::Stay,
            ),
            literal_rule(
                "quote_close",
                10,
                "\"",
                10,
                TokenChannel::Main,
                "string",
                ModeAction::Pop,
            ),
            LexerRule {
                name: "string_scalar".into(),
                token_kind: 11,
                pattern: LexerPattern::AnyChar,
                priority: 0,
                channel: TokenChannel::Main,
                active_modes: vec!["string".into()],
                mode_action: ModeAction::Stay,
            },
            LexerRule {
                name: "digits".into(),
                token_kind: 12,
                pattern: repeat(
                    LexerPattern::CharClass {
                        ranges: vec![ScalarRange {
                            start: '0' as u32,
                            end: '9' as u32,
                        }],
                    },
                    1,
                ),
                priority: 0,
                channel: TokenChannel::Main,
                active_modes: vec!["default".into()],
                mode_action: ModeAction::Stay,
            },
        ];
        rules.push(literal_rule(
            "exponent",
            13,
            "e",
            10,
            TokenChannel::Main,
            "default",
            ModeAction::Stay,
        ));
        let lexer = CompiledLexer::compile(spec(&["default", "string"], rules)).unwrap();
        let source = "{\"λ\":\"\\u03bb\",\"n\":-12.5e+2}";
        let output = lexer.tokenize("json", source);
        assert!(output.complete, "{:?}", output.diagnostics);
        assert_eq!(
            output
                .tokens
                .iter()
                .find(|token| token.rule() == Some("unicode_escape"))
                .map(|token| &source[token.lexeme_span().start..token.lexeme_span().end]),
            Some("\\u03bb")
        );
        assert_eq!(output.lossless_tokens().count(), output.tokens.len());
    }
}
