use serde::Serialize;
use std::collections::{HashMap, HashSet};

use crate::parse::{ObservedToken, ParseMetaRegistry, Parser, ParserMetaKind, Span};
use crate::run_config::RunConfig;

use super::{position, LspCapabilities, LspServer, Range};

/// Model of derived LSP information.
///
/// Groups completion items, outlines, semantic tokens, and hover information
/// collected from the parser.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::{CompletionItem, DeriveModel};
///
/// let mut model = DeriveModel::default();
/// model.completions.push(CompletionItem {
///     label: "let".to_string(),
///     kind: "keyword".to_string(),
/// });
/// assert_eq!(model.completions.len(), 1);
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DeriveModel {
    /// Completion items.
    pub completions: Vec<CompletionItem>,
    /// Document outline.
    pub outline: Vec<OutlineNode>,
    /// Semantic tokens.
    pub semantic_tokens: Vec<SemanticToken>,
    /// Hover information.
    pub hovers: Vec<HoverEntry>,
}

/// Completion item.
///
/// Holds the display label and kind name for a completion candidate.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::CompletionItem;
///
/// let item = CompletionItem {
///     label: "fn".to_string(),
///     kind: "keyword".to_string(),
/// };
/// assert_eq!(item.kind, "keyword");
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Serialize)]
pub struct CompletionItem {
    /// Display label.
    pub label: String,
    /// Kind name.
    pub kind: String,
}

/// Outline node.
///
/// Represents one node in the hierarchy of parser rules.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::OutlineNode;
///
/// let node = OutlineNode {
///     name: "expr".to_string(),
///     kind: "rule".to_string(),
///     children: Vec::new(),
/// };
/// assert!(node.children.is_empty());
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Serialize)]
pub struct OutlineNode {
    /// Node name.
    pub name: String,
    /// Node kind.
    pub kind: String,
    /// Child nodes.
    pub children: Vec<OutlineNode>,
}

/// Semantic token information.
///
/// Holds the kind name and source range for the language server.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::SemanticToken;
/// use reml_runtime::lsp::range;
///
/// let token = SemanticToken {
///     kind: "keyword".to_string(),
///     range: range(0, 0, 0, 3),
/// };
/// assert_eq!(token.range.start.line, 0);
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Serialize)]
pub struct SemanticToken {
    /// The token kind.
    pub kind: String,
    /// Source range.
    pub range: Range,
}

/// Hover information.
///
/// Holds the target name and documentation text to display.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::HoverEntry;
///
/// let entry = HoverEntry {
///     name: "expr".to_string(),
///     doc: "Expression".to_string(),
/// };
/// assert!(entry.doc.contains("Expression"));
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Serialize)]
pub struct HoverEntry {
    /// Target name.
    pub name: String,
    /// Documentation text.
    pub doc: String,
}

/// Envelope for derived LSP information.
///
/// Combines metadata and derived information for JSON output.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::{DeriveModel, LspDeriveEnvelope};
///
/// let model = DeriveModel::default();
/// let env = LspDeriveEnvelope::from_model("source", &model);
/// assert_eq!(env.format, "lsp-derive");
/// ```
///
/// # Notes
///
/// - The result takes ownership of each field from the caller.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone, Serialize)]
pub struct LspDeriveEnvelope {
    /// Format name.
    pub format: String,
    /// Format version.
    pub version: i64,
    /// Original source.
    pub source: String,
    /// Available capabilities.
    pub capabilities: LspCapabilities,
    /// Completion items.
    pub completions: Vec<CompletionItem>,
    /// Document outline.
    pub outline: Vec<OutlineNode>,
    /// Semantic tokens.
    pub semantic_tokens: Vec<SemanticToken>,
    /// Hover information.
    pub hovers: Vec<HoverEntry>,
}

impl LspDeriveEnvelope {
    /// Builds an envelope from the model.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::derive::{DeriveModel, LspDeriveEnvelope};
    ///
    /// let model = DeriveModel::default();
    /// let env = LspDeriveEnvelope::from_model("source", &model);
    /// assert_eq!(env.version, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Converts `source` to an owned string.
    /// - Access through shared references is thread-safe.
    pub fn from_model(source: impl Into<String>, model: &DeriveModel) -> Self {
        let capabilities = Derive::standard_capabilities(model);
        Self {
            format: "lsp-derive".to_string(),
            version: 1,
            source: source.into(),
            capabilities,
            completions: model.completions.clone(),
            outline: model.outline.clone(),
            semantic_tokens: model.semantic_tokens.clone(),
            hovers: model.hovers.clone(),
        }
    }
}

/// Utility for collecting derived LSP information.
///
/// Extracts parser metadata and converts it into a model for LSP integration.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::derive::{Derive, DeriveModel};
///
/// let caps = Derive::standard_capabilities(&DeriveModel::default());
/// assert!(!caps.hover);
/// ```
///
/// # Notes
///
/// - This type is stateless.
/// - Access through shared references is thread-safe.
pub struct Derive;

impl Derive {
    /// Collects derived information from the parser alone.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::derive::Derive;
    /// use reml_runtime::parse::ok;
    ///
    /// let parser = ok(());
    /// let model = Derive::collect(parser);
    /// assert!(model.semantic_tokens.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Takes `parser` by value and clones its internal reference.
    /// - Access through shared references is thread-safe.
    pub fn collect<T>(parser: Parser<T>) -> DeriveModel
    where
        T: Clone + Send + Sync + 'static,
    {
        Self::collect_with_source(&parser, "", &RunConfig::default())
    }

    /// Collects derived information with source text and settings.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::derive::Derive;
    /// use reml_runtime::parse::ok;
    /// use reml_runtime::run_config::RunConfig;
    ///
    /// let parser = ok(());
    /// let cfg = RunConfig::default();
    /// let model = Derive::collect_with_source(&parser, "let x = 1;", &cfg);
    /// let _ = model;
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Borrows `parser` and `cfg`, copying values as needed.
    /// - Access through shared references is thread-safe.
    pub fn collect_with_source<T>(parser: &Parser<T>, source: &str, cfg: &RunConfig) -> DeriveModel
    where
        T: Clone + Send + Sync + 'static,
    {
        let mut state = crate::parse::ParseState::new(source, cfg.clone());
        let _ = parser.parse(&mut state);
        build_model(state.meta_registry(), state.observed_tokens())
    }

    /// Builds the standard capability set from the model.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::derive::{CompletionItem, Derive, DeriveModel};
    ///
    /// let mut model = DeriveModel::default();
    /// model.completions.push(CompletionItem {
    ///     label: "let".to_string(),
    ///     kind: "keyword".to_string(),
    /// });
    /// let caps = Derive::standard_capabilities(&model);
    /// assert!(caps.completion);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Borrows the model for reads.
    /// - Access through shared references is thread-safe.
    pub fn standard_capabilities(model: &DeriveModel) -> LspCapabilities {
        LspCapabilities {
            completion: !model.completions.is_empty(),
            outline: !model.outline.is_empty(),
            semantic_tokens: !model.semantic_tokens.is_empty(),
            hover: !model.hovers.is_empty(),
        }
    }

    /// Applies the standard capability set to the server.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::derive::{Derive, DeriveModel};
    /// use reml_runtime::lsp::LspServer;
    ///
    /// let model = DeriveModel::default();
    /// let server = Derive::apply_standard_capabilities(&model, LspServer::new());
    /// assert!(!server.capabilities().completion);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Takes the server by value and replaces its capability set.
    /// - Access through shared references is thread-safe.
    pub fn apply_standard_capabilities(model: &DeriveModel, server: LspServer) -> LspServer {
        server.with_capabilities(Self::standard_capabilities(model))
    }
}

/// Builds the model from parser metadata and observed tokens.
fn build_model(registry: &ParseMetaRegistry, tokens: &[ObservedToken]) -> DeriveModel {
    let completions = collect_completions(registry);
    let outline = collect_outline(registry);
    let hovers = collect_hovers(registry);
    let semantic_tokens = tokens
        .iter()
        .map(|token| SemanticToken {
            kind: token.kind.clone(),
            range: range_from_span(&token.span),
        })
        .collect();
    DeriveModel {
        completions,
        outline,
        semantic_tokens,
        hovers,
    }
}

fn collect_completions(registry: &ParseMetaRegistry) -> Vec<CompletionItem> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for meta in registry.values() {
        let kind = match meta.kind {
            ParserMetaKind::Keyword => "keyword",
            ParserMetaKind::Symbol => "symbol",
            _ => continue,
        };
        let key = (meta.name.clone(), kind.to_string());
        if seen.insert(key.clone()) {
            items.push(CompletionItem {
                label: key.0,
                kind: key.1,
            });
        }
    }
    items.sort_by(|a, b| a.label.cmp(&b.label).then(a.kind.cmp(&b.kind)));
    items
}

/// Collects a parser rule outline.
fn collect_outline(registry: &ParseMetaRegistry) -> Vec<OutlineNode> {
    let rules: HashMap<_, _> = registry
        .values()
        .filter(|meta| matches!(meta.kind, ParserMetaKind::Rule))
        .map(|meta| (meta.id, meta))
        .collect();
    if rules.is_empty() {
        return Vec::new();
    }
    let mut child_ids = HashSet::new();
    for meta in rules.values() {
        for child in &meta.children {
            if rules.contains_key(child) {
                child_ids.insert(*child);
            }
        }
    }
    let mut roots: Vec<_> = rules
        .keys()
        .filter(|id| !child_ids.contains(id))
        .copied()
        .collect();
    roots.sort_by(|a, b| {
        let left = rules.get(a).map(|meta| meta.name.as_str()).unwrap_or("");
        let right = rules.get(b).map(|meta| meta.name.as_str()).unwrap_or("");
        left.cmp(right)
    });
    let mut visiting = HashSet::new();
    roots
        .into_iter()
        .filter_map(|id| build_outline_node(id, &rules, &mut visiting))
        .collect()
}

/// Builds an outline node recursively.
fn build_outline_node(
    id: crate::parse::ParserId,
    rules: &HashMap<crate::parse::ParserId, &crate::parse::ParserMeta>,
    visiting: &mut HashSet<crate::parse::ParserId>,
) -> Option<OutlineNode> {
    let meta = rules.get(&id)?;
    if visiting.contains(&id) {
        return Some(OutlineNode {
            name: meta.name.clone(),
            kind: "rule".to_string(),
            children: Vec::new(),
        });
    }
    visiting.insert(id);
    let mut children: Vec<_> = meta
        .children
        .iter()
        .filter_map(|child| build_outline_node(*child, rules, visiting))
        .collect();
    visiting.remove(&id);
    children.sort_by(|a, b| a.name.cmp(&b.name));
    Some(OutlineNode {
        name: meta.name.clone(),
        kind: "rule".to_string(),
        children,
    })
}

/// Collects rule and token documentation for hover.
fn collect_hovers(registry: &ParseMetaRegistry) -> Vec<HoverEntry> {
    let mut entries = Vec::new();
    for meta in registry.values() {
        if !matches!(meta.kind, ParserMetaKind::Rule | ParserMetaKind::Token) {
            continue;
        }
        let doc = match meta.doc.as_ref() {
            Some(doc) if !doc.trim().is_empty() => doc.clone(),
            _ => continue,
        };
        entries.push(HoverEntry {
            name: meta.name.clone(),
            doc,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

/// Converts a one-based `Span` to a zero-based `Range`.
fn range_from_span(span: &Span) -> Range {
    let start_line = span.start.line.saturating_sub(1) as i64;
    let start_col = span.start.column.saturating_sub(1) as i64;
    let end_line = span.end.line.saturating_sub(1) as i64;
    let end_col = span.end.column.saturating_sub(1) as i64;
    Range {
        start: position(start_line, start_col),
        end: position(end_line, end_col),
    }
}
