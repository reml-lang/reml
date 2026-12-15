//! `std.parse` declarative lexer specification and fail-closed verifier.

use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

pub const LEXER_FORMAT_VERSION: u16 = 1;
pub const LEXER_CONTRACT_SCHEMA: &str = "reml.std-parse-lexer-contract/1";
const LEXER_CONTRACT_JSON: &str = include_str!("../data/lexer_contract_v1.json");

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerContractManifest {
    pub schema: String,
    pub format_version: u16,
    pub selection: Vec<String>,
    pub channels: Vec<String>,
    pub mode_actions: Vec<String>,
    pub pattern_kinds: Vec<String>,
    pub position: BTreeMap<String, String>,
    pub diagnostics: Vec<String>,
}

pub fn lexer_contract_manifest() -> Result<LexerContractManifest, serde_json::Error> {
    serde_json::from_str(LEXER_CONTRACT_JSON)
}

/// Decodes the lexer specification wire format through one entry point,
/// including brace escapes that frontend MIR retains in their original spelling.
pub fn decode_lexer_spec(encoded: &str) -> Result<LexerSpec, serde_json::Error> {
    serde_json::from_str(encoded).or_else(|original| {
        if encoded.contains("\\u007B") || encoded.contains("\\u007D") {
            serde_json::from_str(&encoded.replace("\\u007B", "{").replace("\\u007D", "}"))
        } else {
            Err(original)
        }
    })
}

pub fn validate_lexer_contract_manifest(manifest: &LexerContractManifest) -> Result<(), String> {
    if manifest.schema != LEXER_CONTRACT_SCHEMA || manifest.format_version != LEXER_FORMAT_VERSION {
        return Err("parse.lexer.contract.version_drift".into());
    }
    if manifest.selection != ["longest_match", "higher_priority", "ambiguity_rejected"] {
        return Err("parse.lexer.contract.selection_drift".into());
    }
    if manifest.channels != ["main", "trivia", "hidden", "named"] {
        return Err("parse.lexer.contract.channel_drift".into());
    }
    if manifest.mode_actions != ["stay", "push", "pop", "replace"] {
        return Err("parse.lexer.contract.mode_action_drift".into());
    }
    if manifest.pattern_kinds
        != [
            "empty",
            "literal",
            "any_char",
            "char_class",
            "unicode_property",
            "sequence",
            "choice",
            "repeat",
        ]
    {
        return Err("parse.lexer.contract.pattern_drift".into());
    }
    let expected_position = BTreeMap::from([
        ("byte_offset".into(), "zero_based_utf8".into()),
        ("column".into(), "one_based_unicode_scalar".into()),
        ("crlf".into(), "one_line_break".into()),
        ("line".into(), "one_based".into()),
        ("span".into(), "half_open".into()),
    ]);
    if manifest.position != expected_position {
        return Err("parse.lexer.contract.position_drift".into());
    }
    let expected_diagnostics = lexer_diagnostic_codes();
    if manifest.diagnostics != expected_diagnostics {
        return Err("parse.lexer.contract.diagnostic_drift".into());
    }
    Ok(())
}

fn lexer_diagnostic_codes() -> Vec<String> {
    [
        "parse.lexer.version_unsupported",
        "parse.lexer.limit_invalid",
        "parse.lexer.rule_limit",
        "parse.lexer.mode_duplicate",
        "parse.lexer.initial_mode_unknown",
        "parse.lexer.rule_name_duplicate",
        "parse.lexer.rule_has_no_mode",
        "parse.lexer.rule_mode_unknown",
        "parse.lexer.mode_target_unknown",
        "parse.lexer.char_class_empty",
        "parse.lexer.scalar_range_invalid",
        "parse.lexer.unicode_property_invalid",
        "parse.lexer.sequence_empty",
        "parse.lexer.choice_empty",
        "parse.lexer.repeat_bounds_invalid",
        "parse.lexer.zero_width_loop",
        "parse.lexer.zero_width_rule",
        "parse.lexer.rule_ambiguous",
        "parse.lexer.rule_unreachable",
        "parse.lexer.mode_unreachable",
        "parse.lexer.rule_unreachable_mode",
        "parse.lexer.pattern_unknown",
        "parse.lexer.pattern_too_large",
        "parse.lexer.unicode_property_unknown",
        "parse.lexer.invalid_character",
        "parse.lexer.unterminated_token",
        "parse.lexer.mode_stack_overflow",
        "parse.lexer.mode_stack_underflow",
        "parse.lexer.token_too_large",
        "parse.lexer.source_too_large",
        "parse.lexer.invalid_utf8",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerSpec {
    pub version: u16,
    pub initial_mode: String,
    pub modes: Vec<String>,
    pub rules: Vec<LexerRule>,
    pub limits: LexerLimits,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerLimits {
    pub max_mode_depth: usize,
    pub max_token_bytes: usize,
    pub max_rules: usize,
    #[serde(default = "default_max_pattern_states")]
    pub max_pattern_states: usize,
}

const fn default_max_pattern_states() -> usize {
    65_536
}

impl Default for LexerLimits {
    fn default() -> Self {
        Self {
            max_mode_depth: 64,
            max_token_bytes: 16 * 1024 * 1024,
            max_rules: 4_096,
            max_pattern_states: default_max_pattern_states(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerRule {
    pub name: String,
    pub token_kind: u32,
    pub pattern: LexerPattern,
    pub priority: i32,
    pub channel: TokenChannel,
    pub active_modes: Vec<String>,
    pub mode_action: ModeAction,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexemeSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SourcePosition {
    pub byte: usize,
    pub line: usize,
    pub column: usize,
}

impl SourcePosition {
    pub const START: Self = Self {
        byte: 0,
        line: 1,
        column: 1,
    };

    /// UTF-8上の位置を元のバイト位置と1始まりの行・スカラ列に投影する。
    pub fn at(source: &str, byte: usize) -> Self {
        let byte = byte.min(source.len());
        let mut boundary = byte;
        while !source.is_char_boundary(boundary) {
            boundary -= 1;
        }
        Self {
            byte,
            ..Self::START.advance(&source[..boundary], false)
        }
    }

    /// 直前のCRを引き継ぎ、境界をまたぐCRLFも一つの改行として数える。
    pub fn advance(mut self, text: &str, mut previous_was_cr: bool) -> Self {
        for ch in text.chars() {
            match ch {
                '\n' if previous_was_cr => {}
                '\r' | '\n' => {
                    self.line += 1;
                    self.column = 1;
                }
                _ => self.column += 1,
            }
            previous_was_cr = ch == '\r';
        }
        self.byte += text.len();
        self
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SourceSpan {
    pub source_id: Arc<String>,
    pub start: SourcePosition,
    pub end: SourcePosition,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LexToken {
    metadata: Arc<LexTokenMetadata>,
    token_kind: u32,
    lexeme_start: u32,
    lexeme_end: u32,
    start_line: u32,
    start_column: u16,
    end_line_delta: u16,
    end_column: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LexTokenMetadata {
    source_id: Arc<String>,
    rule: Option<Arc<String>>,
    channel: Arc<TokenChannel>,
    mode: Arc<String>,
    wide: Option<WideTokenData>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct WideTokenData {
    token_kind: Option<u32>,
    start: SourcePosition,
    end: SourcePosition,
}

#[derive(Deserialize, Serialize)]
struct LexTokenWire {
    token_kind: Option<u32>,
    rule: Option<Arc<String>>,
    lexeme_span: LexemeSpan,
    source_span: SourceSpan,
    channel: TokenChannel,
    mode: Arc<String>,
}

impl LexToken {
    pub(crate) fn new(
        token_kind: Option<u32>,
        rule: Option<Arc<String>>,
        lexeme_span: LexemeSpan,
        source_span: SourceSpan,
        channel: Arc<TokenChannel>,
        mode: Arc<String>,
    ) -> Option<Self> {
        Self::new_shared(
            token_kind,
            lexeme_span,
            source_span.start,
            source_span.end,
            Arc::new(LexTokenMetadata {
                source_id: source_span.source_id,
                rule,
                channel,
                mode,
                wide: None,
            }),
        )
    }

    pub(crate) fn new_shared(
        token_kind: Option<u32>,
        lexeme_span: LexemeSpan,
        start: SourcePosition,
        end: SourcePosition,
        metadata: Arc<LexTokenMetadata>,
    ) -> Option<Self> {
        let lexeme_start = u32::try_from(lexeme_span.start).ok()?;
        let lexeme_end = u32::try_from(lexeme_span.end).ok()?;
        let start_line = u32::try_from(start.line).ok()?;
        let end_line_delta = end.line.checked_sub(start.line);
        let compact = token_kind != Some(u32::MAX)
            && start.column <= u16::MAX as usize
            && end.column <= u16::MAX as usize
            && end_line_delta.is_some_and(|value| value <= u16::MAX as usize);
        let metadata = if compact {
            metadata
        } else {
            Arc::new(LexTokenMetadata {
                source_id: Arc::clone(&metadata.source_id),
                rule: metadata.rule.clone(),
                channel: Arc::clone(&metadata.channel),
                mode: Arc::clone(&metadata.mode),
                wide: Some(WideTokenData {
                    token_kind,
                    start,
                    end,
                }),
            })
        };
        Some(Self {
            metadata,
            token_kind: token_kind.unwrap_or(u32::MAX),
            lexeme_start,
            lexeme_end,
            start_line,
            start_column: u16::try_from(start.column).unwrap_or(0),
            end_line_delta: u16::try_from(end_line_delta.unwrap_or(0)).unwrap_or(0),
            end_column: u16::try_from(end.column).unwrap_or(0),
        })
    }

    pub(crate) fn metadata(
        source_id: Arc<String>,
        rule: Option<Arc<String>>,
        channel: Arc<TokenChannel>,
        mode: Arc<String>,
    ) -> Arc<LexTokenMetadata> {
        Arc::new(LexTokenMetadata {
            source_id,
            rule,
            channel,
            mode,
            wide: None,
        })
    }

    pub fn token_kind(&self) -> Option<u32> {
        self.metadata.wide.as_ref().map_or_else(
            || (self.token_kind != u32::MAX).then_some(self.token_kind),
            |wide| wide.token_kind,
        )
    }

    pub fn rule(&self) -> Option<&str> {
        self.metadata.rule.as_deref().map(String::as_str)
    }

    pub fn lexeme_span(&self) -> LexemeSpan {
        LexemeSpan {
            start: self.lexeme_start as usize,
            end: self.lexeme_end as usize,
        }
    }

    pub fn source_span(&self) -> SourceSpan {
        let (start, end) = self.metadata.wide.as_ref().map_or_else(
            || {
                (
                    SourcePosition {
                        byte: self.lexeme_start as usize,
                        line: self.start_line as usize,
                        column: self.start_column as usize,
                    },
                    SourcePosition {
                        byte: self.lexeme_end as usize,
                        line: self.start_line as usize + self.end_line_delta as usize,
                        column: self.end_column as usize,
                    },
                )
            },
            |wide| (wide.start, wide.end),
        );
        SourceSpan {
            source_id: Arc::clone(&self.metadata.source_id),
            start,
            end,
        }
    }

    pub fn channel(&self) -> &TokenChannel {
        &self.metadata.channel
    }

    pub fn mode(&self) -> &str {
        self.metadata.mode.as_str()
    }
}

impl Serialize for LexToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        LexTokenWire {
            token_kind: self.token_kind(),
            rule: self.metadata.rule.clone(),
            lexeme_span: self.lexeme_span(),
            source_span: self.source_span(),
            channel: self.metadata.channel.as_ref().clone(),
            mode: Arc::clone(&self.metadata.mode),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LexToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = LexTokenWire::deserialize(deserializer)?;
        Self::new(
            wire.token_kind,
            wire.rule,
            wire.lexeme_span,
            wire.source_span,
            Arc::new(wire.channel),
            wire.mode,
        )
        .ok_or_else(|| D::Error::custom("lexer token position exceeds compact u32 range"))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LexerPattern {
    Empty,
    Literal {
        text: String,
    },
    AnyChar,
    CharClass {
        ranges: Vec<ScalarRange>,
    },
    UnicodeProperty {
        property: String,
        value: String,
    },
    Sequence {
        parts: Vec<LexerPattern>,
    },
    Choice {
        alternatives: Vec<LexerPattern>,
    },
    Repeat {
        child: Box<LexerPattern>,
        min: u32,
        max: Option<u32>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ScalarRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenChannel {
    Main,
    Trivia,
    Hidden,
    Named(String),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "mode", rename_all = "snake_case")]
pub enum ModeAction {
    Stay,
    Push(String),
    Pop,
    Replace(String),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LexerDiagnostic {
    pub code: String,
    pub rule: Option<String>,
    pub related_rule: Option<String>,
    pub mode: Option<String>,
    #[serde(default)]
    pub span: Option<SourceSpan>,
}

impl LexerDiagnostic {
    fn new(code: &str) -> Self {
        Self {
            code: code.into(),
            rule: None,
            related_rule: None,
            mode: None,
            span: None,
        }
    }

    fn for_rule(code: &str, rule: &str) -> Self {
        Self {
            code: code.into(),
            rule: Some(rule.into()),
            related_rule: None,
            mode: None,
            span: None,
        }
    }
}

pub fn verify_lexer_spec(spec: &LexerSpec) -> Result<(), Vec<LexerDiagnostic>> {
    let mut diagnostics = Vec::new();
    if spec.version != LEXER_FORMAT_VERSION {
        diagnostics.push(LexerDiagnostic::new("parse.lexer.version_unsupported"));
    }
    if spec.limits.max_mode_depth == 0
        || spec.limits.max_token_bytes == 0
        || spec.limits.max_rules == 0
        || spec.limits.max_pattern_states == 0
    {
        diagnostics.push(LexerDiagnostic::new("parse.lexer.limit_invalid"));
    }
    if spec.rules.len() > spec.limits.max_rules {
        diagnostics.push(LexerDiagnostic::new("parse.lexer.rule_limit"));
    }

    let mut modes = BTreeSet::new();
    for mode in &spec.modes {
        if mode.is_empty() || !modes.insert(mode.as_str()) {
            let mut diagnostic = LexerDiagnostic::new("parse.lexer.mode_duplicate");
            diagnostic.mode = Some(mode.clone());
            diagnostics.push(diagnostic);
        }
    }
    if !modes.contains(spec.initial_mode.as_str()) {
        let mut diagnostic = LexerDiagnostic::new("parse.lexer.initial_mode_unknown");
        diagnostic.mode = Some(spec.initial_mode.clone());
        diagnostics.push(diagnostic);
    }

    let mut names = BTreeSet::new();
    for rule in &spec.rules {
        if rule.name.is_empty() || !names.insert(rule.name.as_str()) {
            diagnostics.push(LexerDiagnostic::for_rule(
                "parse.lexer.rule_name_duplicate",
                &rule.name,
            ));
        }
        if rule.active_modes.is_empty() {
            diagnostics.push(LexerDiagnostic::for_rule(
                "parse.lexer.rule_has_no_mode",
                &rule.name,
            ));
        }
        for mode in &rule.active_modes {
            if !modes.contains(mode.as_str()) {
                let mut diagnostic =
                    LexerDiagnostic::for_rule("parse.lexer.rule_mode_unknown", &rule.name);
                diagnostic.mode = Some(mode.clone());
                diagnostics.push(diagnostic);
            }
        }
        if let Some(target) = rule.mode_action.target() {
            if !modes.contains(target) {
                let mut diagnostic =
                    LexerDiagnostic::for_rule("parse.lexer.mode_target_unknown", &rule.name);
                diagnostic.mode = Some(target.into());
                diagnostics.push(diagnostic);
            }
        }
        validate_pattern(&rule.pattern, &rule.name, &mut diagnostics);
        if rule.pattern.minimum_codepoints() == Some(0) {
            diagnostics.push(LexerDiagnostic::for_rule(
                "parse.lexer.zero_width_rule",
                &rule.name,
            ));
        }
    }

    validate_rule_precedence(spec, &mut diagnostics);
    validate_mode_reachability(spec, &modes, &mut diagnostics);
    diagnostics.sort_by(|left, right| {
        (&left.code, &left.mode, &left.rule, &left.related_rule).cmp(&(
            &right.code,
            &right.mode,
            &right.rule,
            &right.related_rule,
        ))
    });
    diagnostics.dedup_by(|left, right| left == right);
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

impl ModeAction {
    fn target(&self) -> Option<&str> {
        match self {
            Self::Push(mode) | Self::Replace(mode) => Some(mode),
            Self::Stay | Self::Pop => None,
        }
    }
}

impl LexerPattern {
    pub fn minimum_codepoints(&self) -> Option<u64> {
        match self {
            Self::Empty => Some(0),
            Self::Literal { text } => Some(text.chars().count() as u64),
            Self::AnyChar | Self::CharClass { .. } | Self::UnicodeProperty { .. } => Some(1),
            Self::Sequence { parts } => parts.iter().try_fold(0u64, |total, part| {
                total.checked_add(part.minimum_codepoints()?)
            }),
            Self::Choice { alternatives } => alternatives
                .iter()
                .filter_map(Self::minimum_codepoints)
                .min(),
            Self::Repeat { child, min, .. } => child
                .minimum_codepoints()
                .and_then(|width| width.checked_mul(u64::from(*min))),
            Self::Unknown => None,
        }
    }
}

fn validate_pattern(pattern: &LexerPattern, rule: &str, diagnostics: &mut Vec<LexerDiagnostic>) {
    match pattern {
        LexerPattern::CharClass { ranges } => {
            if ranges.is_empty() {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.char_class_empty",
                    rule,
                ));
            }
            for range in ranges {
                if range.start > range.end
                    || !is_scalar(range.start)
                    || !is_scalar(range.end)
                    || (range.start < 0xD800 && range.end > 0xDFFF)
                {
                    diagnostics.push(LexerDiagnostic::for_rule(
                        "parse.lexer.scalar_range_invalid",
                        rule,
                    ));
                }
            }
        }
        LexerPattern::UnicodeProperty { property, value } => {
            if property.is_empty() || value.is_empty() {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.unicode_property_invalid",
                    rule,
                ));
            } else if !matches!(property.as_str(), "general_category" | "script" | "binary") {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.unicode_property_unknown",
                    rule,
                ));
            }
        }
        LexerPattern::Sequence { parts } => {
            if parts.is_empty() {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.sequence_empty",
                    rule,
                ));
            }
            for part in parts {
                validate_pattern(part, rule, diagnostics);
            }
        }
        LexerPattern::Choice { alternatives } => {
            if alternatives.is_empty() {
                diagnostics.push(LexerDiagnostic::for_rule("parse.lexer.choice_empty", rule));
            }
            for alternative in alternatives {
                validate_pattern(alternative, rule, diagnostics);
            }
        }
        LexerPattern::Repeat { child, min, max } => {
            if max.is_some_and(|max| max < *min) {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.repeat_bounds_invalid",
                    rule,
                ));
            }
            validate_pattern(child, rule, diagnostics);
            if child.minimum_codepoints() == Some(0) && max != &Some(0) {
                diagnostics.push(LexerDiagnostic::for_rule(
                    "parse.lexer.zero_width_loop",
                    rule,
                ));
            }
        }
        LexerPattern::Unknown => diagnostics.push(LexerDiagnostic::for_rule(
            "parse.lexer.pattern_unknown",
            rule,
        )),
        LexerPattern::Empty | LexerPattern::Literal { .. } | LexerPattern::AnyChar => {}
    }
}

fn is_scalar(value: u32) -> bool {
    value <= 0x10FFFF && !(0xD800..=0xDFFF).contains(&value)
}

fn validate_rule_precedence(spec: &LexerSpec, diagnostics: &mut Vec<LexerDiagnostic>) {
    for (index, left) in spec.rules.iter().enumerate() {
        for right in &spec.rules[index + 1..] {
            let shared_modes = left
                .active_modes
                .iter()
                .any(|mode| right.active_modes.contains(mode));
            if !shared_modes {
                continue;
            }
            if left.pattern == right.pattern {
                let (code, rule, related) = if left.priority == right.priority {
                    ("parse.lexer.rule_ambiguous", &left.name, &right.name)
                } else if left.priority > right.priority {
                    ("parse.lexer.rule_unreachable", &right.name, &left.name)
                } else {
                    ("parse.lexer.rule_unreachable", &left.name, &right.name)
                };
                let mut diagnostic = LexerDiagnostic::for_rule(code, rule);
                diagnostic.related_rule = Some(related.clone());
                diagnostics.push(diagnostic);
            } else if single_scalar_patterns_overlap(&left.pattern, &right.pattern) {
                let (code, rule, related) = if left.priority == right.priority {
                    ("parse.lexer.rule_ambiguous", &left.name, &right.name)
                } else if left.priority > right.priority
                    && single_scalar_pattern_contains(&left.pattern, &right.pattern)
                {
                    ("parse.lexer.rule_unreachable", &right.name, &left.name)
                } else if right.priority > left.priority
                    && single_scalar_pattern_contains(&right.pattern, &left.pattern)
                {
                    ("parse.lexer.rule_unreachable", &left.name, &right.name)
                } else {
                    continue;
                };
                let mut diagnostic = LexerDiagnostic::for_rule(code, rule);
                diagnostic.related_rule = Some(related.clone());
                diagnostics.push(diagnostic);
            }
        }
    }
}

fn single_scalar_pattern_contains(container: &LexerPattern, contained: &LexerPattern) -> bool {
    match (container, contained) {
        (LexerPattern::AnyChar, pattern) => pattern.minimum_codepoints() == Some(1),
        (LexerPattern::CharClass { ranges }, LexerPattern::Literal { text }) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => ranges
                    .iter()
                    .any(|range| range.start <= ch as u32 && ch as u32 <= range.end),
                _ => false,
            }
        }
        (
            LexerPattern::CharClass { ranges: container },
            LexerPattern::CharClass { ranges: contained },
        ) => contained.iter().all(|inner| {
            container
                .iter()
                .any(|outer| outer.start <= inner.start && inner.end <= outer.end)
        }),
        (LexerPattern::Choice { alternatives }, pattern) => alternatives
            .iter()
            .any(|alternative| single_scalar_pattern_contains(alternative, pattern)),
        (left, right) => left == right,
    }
}

fn single_scalar_patterns_overlap(left: &LexerPattern, right: &LexerPattern) -> bool {
    match (left, right) {
        (LexerPattern::AnyChar, pattern) | (pattern, LexerPattern::AnyChar) => {
            pattern.minimum_codepoints() == Some(1)
        }
        (LexerPattern::CharClass { ranges: left }, LexerPattern::CharClass { ranges: right }) => {
            left.iter()
                .any(|a| right.iter().any(|b| a.start <= b.end && b.start <= a.end))
        }
        (LexerPattern::Literal { text }, LexerPattern::CharClass { ranges })
        | (LexerPattern::CharClass { ranges }, LexerPattern::Literal { text }) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => ranges
                    .iter()
                    .any(|range| range.start <= ch as u32 && ch as u32 <= range.end),
                _ => false,
            }
        }
        (LexerPattern::UnicodeProperty { .. }, pattern)
        | (pattern, LexerPattern::UnicodeProperty { .. }) => {
            pattern.minimum_codepoints() == Some(1)
        }
        (LexerPattern::Choice { alternatives }, pattern)
        | (pattern, LexerPattern::Choice { alternatives }) => alternatives
            .iter()
            .any(|alternative| single_scalar_patterns_overlap(alternative, pattern)),
        _ => false,
    }
}

fn validate_mode_reachability(
    spec: &LexerSpec,
    modes: &BTreeSet<&str>,
    diagnostics: &mut Vec<LexerDiagnostic>,
) {
    if !modes.contains(spec.initial_mode.as_str()) {
        return;
    }
    let mut reachable = BTreeSet::from([spec.initial_mode.as_str()]);
    let mut queue = VecDeque::from([spec.initial_mode.as_str()]);
    while let Some(mode) = queue.pop_front() {
        for rule in spec
            .rules
            .iter()
            .filter(|rule| rule.active_modes.iter().any(|active| active == mode))
        {
            if let Some(target) = rule.mode_action.target() {
                if modes.contains(target) && reachable.insert(target) {
                    queue.push_back(target);
                }
            }
        }
    }
    for mode in modes {
        if !reachable.contains(mode) {
            let mut diagnostic = LexerDiagnostic::new("parse.lexer.mode_unreachable");
            diagnostic.mode = Some((*mode).into());
            diagnostics.push(diagnostic);
        }
    }
    for rule in &spec.rules {
        if !rule
            .active_modes
            .iter()
            .any(|mode| reachable.contains(mode.as_str()))
        {
            diagnostics.push(LexerDiagnostic::for_rule(
                "parse.lexer.rule_unreachable_mode",
                &rule.name,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, token_kind: u32, text: &str, priority: i32) -> LexerRule {
        LexerRule {
            name: name.into(),
            token_kind,
            pattern: LexerPattern::Literal { text: text.into() },
            priority,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        }
    }

    fn codes(spec: &LexerSpec) -> BTreeSet<String> {
        verify_lexer_spec(spec)
            .expect_err("fixture must be rejected")
            .into_iter()
            .map(|diagnostic| diagnostic.code)
            .collect()
    }

    #[test]
    fn template_lexer_modes_validate_deterministically() {
        let mut open = rule("template_open", 1, "{{", 20);
        open.mode_action = ModeAction::Push("template".into());
        let close = LexerRule {
            name: "template_close".into(),
            token_kind: 2,
            pattern: LexerPattern::Literal { text: "}}".into() },
            priority: 20,
            channel: TokenChannel::Main,
            active_modes: vec!["template".into()],
            mode_action: ModeAction::Pop,
        };
        let spec = LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into(), "template".into()],
            rules: vec![open, close],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        };
        assert_eq!(verify_lexer_spec(&spec), Ok(()));
        assert_eq!(
            serde_json::from_slice::<LexerSpec>(&serde_json::to_vec(&spec).unwrap()).unwrap(),
            spec
        );
        let manifest = lexer_contract_manifest().unwrap();
        assert_eq!(validate_lexer_contract_manifest(&manifest), Ok(()));
    }

    #[test]
    fn lexer_validation_rejects_ambiguous_unreachable_and_zero_width_patterns() {
        let mut zero = rule("zero", 3, "", 1);
        zero.pattern = LexerPattern::Repeat {
            child: Box::new(LexerPattern::Empty),
            min: 0,
            max: None,
        };
        let spec = LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into()],
            rules: vec![
                rule("identifier", 1, "if", 10),
                rule("keyword_same_priority", 2, "if", 10),
                zero,
            ],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        };
        let diagnostic_codes = codes(&spec);
        assert!(diagnostic_codes.contains("parse.lexer.rule_ambiguous"));
        assert!(diagnostic_codes.contains("parse.lexer.zero_width_loop"));
        assert!(diagnostic_codes.contains("parse.lexer.zero_width_rule"));

        let spec = LexerSpec {
            rules: vec![rule("winner", 1, "if", 20), rule("shadowed", 2, "if", 10)],
            ..spec
        };
        assert!(codes(&spec).contains("parse.lexer.rule_unreachable"));

        let broad = LexerRule {
            name: "all_ascii".into(),
            token_kind: 4,
            pattern: LexerPattern::CharClass {
                ranges: vec![ScalarRange { start: 0, end: 127 }],
            },
            priority: 20,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let spec = LexerSpec {
            rules: vec![broad, rule("shadowed_a", 5, "a", 10)],
            ..spec
        };
        assert!(codes(&spec).contains("parse.lexer.rule_unreachable"));
    }

    #[test]
    fn lexer_validation_rejects_invalid_mode_graphs_and_scalar_ranges() {
        let bad = LexerRule {
            name: "bad".into(),
            token_kind: 1,
            pattern: LexerPattern::CharClass {
                ranges: vec![ScalarRange {
                    start: 0xD800,
                    end: 0xDFFF,
                }],
            },
            priority: 0,
            channel: TokenChannel::Main,
            active_modes: vec!["dead".into()],
            mode_action: ModeAction::Push("missing".into()),
        };
        let spec = LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into(), "dead".into()],
            rules: vec![bad],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        };
        let codes = codes(&spec);
        assert!(codes.contains("parse.lexer.scalar_range_invalid"));
        assert!(codes.contains("parse.lexer.mode_target_unknown"));
        assert!(codes.contains("parse.lexer.mode_unreachable"));
        assert!(codes.contains("parse.lexer.rule_unreachable_mode"));
    }

    #[test]
    fn lexer_decoding_reports_future_pattern_tags_as_structured_diagnostics() {
        let encoded = serde_json::json!({
            "version": 1,
            "initial_mode": "default",
            "modes": ["default"],
            "rules": [{
                "name": "future",
                "token_kind": 1,
                "pattern": {"kind": "future_dfa"},
                "priority": 0,
                "channel": "main",
                "active_modes": ["default"],
                "mode_action": {"kind": "stay"}
            }],
            "limits": {"max_mode_depth": 64, "max_token_bytes": 1024, "max_rules": 10}
        });
        let spec: LexerSpec = serde_json::from_value(encoded).unwrap();
        assert!(codes(&spec).contains("parse.lexer.pattern_unknown"));
        let escaped = serde_json::to_string(&spec)
            .unwrap()
            .replace('{', "\\u007B")
            .replace('}', "\\u007D");
        assert_eq!(decode_lexer_spec(&escaped).unwrap(), spec);

        let token = LexToken::new(
            Some(1),
            Some(Arc::new("identifier".to_owned())),
            LexemeSpan { start: 0, end: 3 },
            SourceSpan {
                source_id: Arc::new("fixture".to_owned()),
                start: SourcePosition {
                    byte: 0,
                    line: 1,
                    column: 1,
                },
                end: SourcePosition {
                    byte: 3,
                    line: 1,
                    column: 4,
                },
            },
            Arc::new(TokenChannel::Trivia),
            Arc::new("default".to_owned()),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_slice::<LexToken>(&serde_json::to_vec(&token).unwrap()).unwrap(),
            token
        );

        let wide = LexToken::new(
            Some(u32::MAX),
            None,
            LexemeSpan {
                start: 70_000,
                end: 70_001,
            },
            SourceSpan {
                source_id: Arc::new("wide".to_owned()),
                start: SourcePosition {
                    byte: 70_000,
                    line: 1,
                    column: 70_001,
                },
                end: SourcePosition {
                    byte: 70_001,
                    line: 1,
                    column: 70_002,
                },
            },
            Arc::new(TokenChannel::Main),
            Arc::new("default".to_owned()),
        )
        .unwrap();
        assert_eq!(wide.token_kind(), Some(u32::MAX));
        assert_eq!(wide.source_span().end.column, 70_002);
        assert_eq!(
            serde_json::from_slice::<LexToken>(&serde_json::to_vec(&wide).unwrap()).unwrap(),
            wide
        );
    }
}
