//! Sorts and summarizes expected tokens for recovery diagnostics.
//!
//! Serializes keywords first, then tokens, classes, rules, and the remaining kinds.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

use super::{EXPECTED_EMPTY_HUMANIZED, PARSE_EXPECTED_EMPTY_KEY, PARSE_EXPECTED_KEY};

/// Kind of expected item shown during recovery.
///
/// Provides a display kind and sort priority for expected-token lists.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::recover::ExpectedToken;
/// let token = ExpectedToken::keyword("fn");
/// assert_eq!(token.raw_label(), "fn");
/// assert_eq!(token.kind_label(), "keyword");
/// ```
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExpectedToken {
    /// An expected keyword.
    Keyword(String),
    /// An expected token.
    Token(String),
    /// An expected token class.
    Class(String),
    /// An expected grammar rule.
    Rule(String),
    /// An expected end of input.
    Eof,
    /// A negated expectation.
    Not(String),
    /// A custom expectation.
    Custom(String),
    /// An expected type.
    TypeExpected(String),
    /// An expected trait bound.
    TraitBound(String),
}

impl ExpectedToken {
    /// Creates a keyword expectation.
    pub fn keyword(value: impl Into<String>) -> Self {
        Self::Keyword(value.into())
    }

    /// Creates a token expectation.
    pub fn token(value: impl Into<String>) -> Self {
        Self::Token(value.into())
    }

    /// Creates a token class expectation.
    pub fn class(value: impl Into<String>) -> Self {
        Self::Class(value.into())
    }

    /// Creates a grammar rule expectation.
    pub fn rule(value: impl Into<String>) -> Self {
        Self::Rule(value.into())
    }

    /// Creates a custom expectation.
    pub fn custom(value: impl Into<String>) -> Self {
        Self::Custom(value.into())
    }

    /// Creates an end-of-input expectation.
    pub fn eof() -> Self {
        Self::Eof
    }

    /// Creates a negated expectation.
    pub fn not(value: impl Into<String>) -> Self {
        Self::Not(value.into())
    }

    /// Creates a type expectation.
    pub fn type_expected(value: impl Into<String>) -> Self {
        Self::TypeExpected(value.into())
    }

    /// Creates a trait bound expectation.
    pub fn trait_bound(value: impl Into<String>) -> Self {
        Self::TraitBound(value.into())
    }

    /// Returns the sort priority.
    fn priority(&self) -> u8 {
        match self {
            ExpectedToken::Keyword(_) => 0,
            ExpectedToken::Token(_) | ExpectedToken::Eof => 1,
            ExpectedToken::Class(_) | ExpectedToken::TypeExpected(_) => 2,
            ExpectedToken::Rule(_) | ExpectedToken::TraitBound(_) => 3,
            ExpectedToken::Not(_) => 4,
            ExpectedToken::Custom(_) => 5,
        }
    }

    /// Returns the unformatted expectation label.
    pub fn raw_label(&self) -> &str {
        match self {
            ExpectedToken::Keyword(value)
            | ExpectedToken::Token(value)
            | ExpectedToken::Class(value)
            | ExpectedToken::Rule(value)
            | ExpectedToken::Not(value)
            | ExpectedToken::Custom(value)
            | ExpectedToken::TypeExpected(value)
            | ExpectedToken::TraitBound(value) => value.as_str(),
            ExpectedToken::Eof => "EOF",
        }
    }

    /// Returns the label quoted for display.
    fn quoted_label(&self) -> String {
        match self {
            ExpectedToken::Keyword(value) | ExpectedToken::Token(value) => {
                format!("`{value}`")
            }
            ExpectedToken::Eof => "入力終端".to_string(),
            ExpectedToken::Class(value) | ExpectedToken::Rule(value) => value.clone(),
            ExpectedToken::Not(value) => format!("{value}以外"),
            ExpectedToken::Custom(value) => value.clone(),
            ExpectedToken::TypeExpected(ty) => format!("型 {ty}"),
            ExpectedToken::TraitBound(trait_bound) => format!("{trait_bound} 境界"),
        }
    }

    /// Compares expectations by priority and label.
    fn cmp_for_sort(&self, other: &Self) -> Ordering {
        match self.priority().cmp(&other.priority()) {
            Ordering::Equal => self.raw_label().cmp(other.raw_label()),
            ordering => ordering,
        }
    }

    /// Returns the expectation kind label.
    pub fn kind_label(&self) -> &'static str {
        match self {
            ExpectedToken::Keyword(_) => "keyword",
            ExpectedToken::Token(_) => "token",
            ExpectedToken::Class(_) => "class",
            ExpectedToken::Rule(_) => "rule",
            ExpectedToken::Eof => "eof",
            ExpectedToken::Not(_) => "not",
            ExpectedToken::Custom(_) => "custom",
            ExpectedToken::TypeExpected(_) => "type",
            ExpectedToken::TraitBound(_) => "trait",
        }
    }
}

/// Sorts and deduplicates Menhir-compatible expected tokens.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::recover::{ExpectedToken, ExpectedTokenCollector};
/// let mut collector = ExpectedTokenCollector::new();
/// collector.push(ExpectedToken::keyword("fn"));
/// collector.push(ExpectedToken::class("identifier"));
/// let summary = collector.summarize();
/// assert!(summary.has_alternatives());
/// ```
#[derive(Debug, Default, Clone)]
pub struct ExpectedTokenCollector {
    /// The collected expectations.
    entries: Vec<ExpectedToken>,
}

impl ExpectedTokenCollector {
    /// Creates an empty collector.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Creates a collector with the given initial capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
        }
    }

    /// Adds an expectation.
    pub fn push(&mut self, token: ExpectedToken) {
        self.entries.push(token);
    }

    /// Adds a keyword expectation.
    pub fn push_keyword(&mut self, keyword: impl Into<String>) {
        self.push(ExpectedToken::keyword(keyword));
    }

    /// Adds a token expectation.
    pub fn push_token(&mut self, token: impl Into<String>) {
        self.push(ExpectedToken::token(token));
    }

    /// Adds a token class expectation.
    pub fn push_class(&mut self, class_name: impl Into<String>) {
        self.push(ExpectedToken::class(class_name));
    }

    /// Adds a grammar rule expectation.
    pub fn push_rule(&mut self, rule_name: impl Into<String>) {
        self.push(ExpectedToken::rule(rule_name));
    }

    /// Adds a custom expectation.
    pub fn push_custom(&mut self, text: impl Into<String>) {
        self.push(ExpectedToken::custom(text));
    }

    /// Adds a negated expectation.
    pub fn push_not(&mut self, text: impl Into<String>) {
        self.push(ExpectedToken::not(text));
    }

    /// Adds a type expectation.
    pub fn push_type_expected(&mut self, text: impl Into<String>) {
        self.push(ExpectedToken::type_expected(text));
    }

    /// Adds a trait bound expectation.
    pub fn push_trait_bound(&mut self, text: impl Into<String>) {
        self.push(ExpectedToken::trait_bound(text));
    }

    /// Adds multiple expectations.
    pub fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = ExpectedToken>,
    {
        self.entries.extend(iter);
    }

    /// Returns whether the collector is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of expectations.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Removes all expectations.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Summarizes the expected tokens without a context note.
    pub fn summarize(&self) -> ExpectedTokensSummary {
        self.summarize_with_context(None)
    }

    /// Summarizes the expected tokens with a context note.
    pub fn summarize_with_context(&self, context_note: Option<String>) -> ExpectedTokensSummary {
        let normalized = self.normalized();
        let locale_args = normalized
            .iter()
            .map(|token| token.raw_label().to_string())
            .collect::<Vec<_>>();
        let (message_key, humanized) = if normalized.is_empty() {
            (
                Some(PARSE_EXPECTED_EMPTY_KEY.to_string()),
                Some(EXPECTED_EMPTY_HUMANIZED.to_string()),
            )
        } else {
            (Some(PARSE_EXPECTED_KEY.to_string()), humanize(&normalized))
        };

        ExpectedTokensSummary {
            message_key,
            locale_args,
            humanized,
            context_note,
            alternatives: normalized,
        }
    }

    /// Returns the sorted and deduplicated expectations.
    fn normalized(&self) -> Vec<ExpectedToken> {
        let mut normalized = self.entries.clone();
        normalized.sort_by(|a, b| a.cmp_for_sort(b));
        normalized.dedup();
        normalized
    }
}

/// Serialized summary stored in `Diagnostic.expectation`.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::recover::ExpectedTokenCollector;
/// let mut collector = ExpectedTokenCollector::new();
/// collector.push_keyword("let");
/// let summary = collector.summarize();
/// assert_eq!(summary.tokens(), vec!["let".to_string()]);
/// ```
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedTokensSummary {
    /// The localization message key.
    pub message_key: Option<String>,
    /// The localization arguments.
    pub locale_args: Vec<String>,
    /// The human-readable message.
    pub humanized: Option<String>,
    /// The context notes.
    pub context_note: Option<String>,
    /// The alternative expectations.
    pub alternatives: Vec<ExpectedToken>,
}

impl ExpectedTokensSummary {
    /// Returns the labels of the expected tokens.
    pub fn tokens(&self) -> Vec<String> {
        self.alternatives
            .iter()
            .map(|token| token.raw_label().to_string())
            .collect()
    }

    /// Returns whether there are any alternatives.
    pub fn has_alternatives(&self) -> bool {
        !self.alternatives.is_empty()
    }

    /// Merges another summary into this one.
    pub fn merge_with(&mut self, other: &ExpectedTokensSummary) {
        if self.alternatives.is_empty() {
            self.alternatives = other.alternatives.clone();
            self.locale_args = other.locale_args.clone();
        } else if !other.alternatives.is_empty() {
            merge_alternatives(&mut self.alternatives, &other.alternatives);
            self.locale_args = rebuild_locale_args(&self.alternatives);
        }

        if self.humanized.is_none() && other.humanized.is_some() {
            self.humanized = other.humanized.clone();
        }
        if self.context_note.is_none() && other.context_note.is_some() {
            self.context_note = other.context_note.clone();
        }
        if self.message_key.is_none() {
            self.message_key = other.message_key.clone();
        }
        if self.locale_args.is_empty() && !other.locale_args.is_empty() {
            self.locale_args = other.locale_args.clone();
        }
    }
}

/// Returns the default expected-token summary for streaming parsing.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::recover::streaming_expression_summary;
/// let summary = streaming_expression_summary();
/// assert!(summary.has_alternatives());
/// ```
pub fn streaming_expression_summary() -> ExpectedTokensSummary {
    use ExpectedToken as ET;
    let mut collector = ExpectedTokenCollector::new();
    collector.extend([
        ET::keyword("continue"),
        ET::keyword("defer"),
        ET::keyword("do"),
        ET::keyword("false"),
        ET::keyword("for"),
        ET::keyword("handle"),
        ET::keyword("if"),
        ET::keyword("loop"),
        ET::keyword("match"),
        ET::keyword("perform"),
        ET::keyword("return"),
        ET::keyword("self"),
        ET::keyword("true"),
        ET::keyword("unsafe"),
        ET::keyword("while"),
        ET::token("!"),
        ET::token("("),
        ET::token("-"),
        ET::token("["),
        ET::token("{"),
        ET::token("|"),
        ET::class("char-literal"),
        ET::class("float-literal"),
        ET::class("identifier"),
        ET::class("integer-literal"),
        ET::class("string-literal"),
        ET::class("upper-identifier"),
    ]);
    collector.summarize()
}

/// Formats a short human-readable message from the expected tokens.
fn humanize(expectations: &[ExpectedToken]) -> Option<String> {
    match expectations {
        [] => None,
        [single] => Some(format!("ここで{}が必要です", single.quoted_label())),
        _ => {
            let mut labels: Vec<String> = expectations
                .iter()
                .map(ExpectedToken::quoted_label)
                .collect();
            if let Some(last) = labels.pop() {
                if labels.is_empty() {
                    Some(format!("ここで{last}のいずれかが必要です"))
                } else {
                    let body = format!("{} または {last}", labels.join("、"));
                    Some(format!("ここで{body}のいずれかが必要です"))
                }
            } else {
                None
            }
        }
    }
}

/// Combines alternatives, then sorts and deduplicates them.
fn merge_alternatives(existing: &mut Vec<ExpectedToken>, additions: &[ExpectedToken]) {
    existing.extend_from_slice(additions);
    existing.sort_by(|a, b| a.cmp_for_sort(b));
    existing.dedup();
}

/// Rebuilds the localization arguments from the alternatives.
fn rebuild_locale_args(tokens: &[ExpectedToken]) -> Vec<String> {
    tokens
        .iter()
        .map(|token| token.raw_label().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ExpectedToken, ExpectedTokenCollector};

    #[test]
    fn dedup_and_sort_respects_priority() {
        let mut collector = ExpectedTokenCollector::new();
        collector.push_rule("expression");
        collector.push_keyword("let");
        collector.push_token(";");
        collector.push_class("identifier");
        collector.push_keyword("fn");
        collector.push_keyword("fn");

        let summary = collector.summarize();
        let tokens = summary.tokens();

        assert_eq!(
            tokens,
            vec![
                "fn".to_string(),
                "let".to_string(),
                ";".to_string(),
                "identifier".to_string(),
                "expression".to_string()
            ]
        );
    }

    #[test]
    fn humanize_handles_single_and_multiple() {
        let mut single = ExpectedTokenCollector::new();
        single.push(ExpectedToken::keyword("fn"));
        let summary_single = single.summarize();
        assert_eq!(
            summary_single.humanized,
            Some("ここで`fn`が必要です".to_string())
        );

        let mut multiple = ExpectedTokenCollector::new();
        multiple.push(ExpectedToken::keyword("fn"));
        multiple.push(ExpectedToken::class("identifier"));
        multiple.push(ExpectedToken::rule("expression"));
        let summary_multiple = multiple.summarize();
        assert_eq!(
            summary_multiple.humanized,
            Some("ここで`fn`、identifier または expressionのいずれかが必要です".to_string())
        );
    }

    #[test]
    fn empty_summary_uses_placeholder_messages() {
        let collector = ExpectedTokenCollector::new();
        let summary = collector.summarize();
        assert_eq!(summary.tokens(), Vec::<String>::new());
        assert_eq!(
            summary.message_key.as_deref(),
            Some(super::PARSE_EXPECTED_EMPTY_KEY)
        );
        assert_eq!(
            summary.humanized.as_deref(),
            Some(super::EXPECTED_EMPTY_HUMANIZED)
        );
    }

    #[test]
    fn merge_with_combines_tokens_and_metadata() {
        let mut collector_a = ExpectedTokenCollector::new();
        collector_a.push_keyword("fn");
        let summary_a = collector_a.summarize();

        let mut collector_b = ExpectedTokenCollector::new();
        collector_b.push_keyword("if");
        collector_b.push_rule("expression");
        let summary_b = collector_b.summarize();

        let mut merged = summary_a.clone();
        merged.merge_with(&summary_b);

        assert_eq!(
            merged.tokens(),
            vec!["fn".to_string(), "if".to_string(), "expression".to_string()]
        );
        // Ensure merge keeps base message key when present.
        assert_eq!(merged.message_key, summary_a.message_key);
    }
}
