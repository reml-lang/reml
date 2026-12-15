//! Additive Green v2 representation independent of absolute offsets.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::green::{GreenElement, GreenLimits, GreenNode, GreenTokenText, GreenTree, SyntaxKind};
use crate::incremental::{apply_canonical_edit, CanonicalEdit, EditLimits};
use crate::{ByteSpan, PlanDiagnostic, RecoveryAction};

pub const RELATIVE_GREEN_FORMAT_VERSION: u32 = 2;
pub const RELATIVE_GREEN_CONTRACT_SCHEMA: &str = "reml.std-parse-green-contract/2";
const RELATIVE_GREEN_CONTRACT_JSON: &str = include_str!("../data/green_tree_contract_v2.json");

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct RelativeGreenContractManifest {
    pub schema: String,
    pub format_version: u32,
    pub semantics_owner: String,
    pub source_projection: String,
    pub node_offsets: String,
    pub absolute_projection: String,
    pub source_token: Vec<String>,
    pub synthetic_token: Vec<String>,
    pub reuse_identity: Vec<String>,
    pub reuse_excludes: Vec<String>,
    pub required_failures: Vec<String>,
    pub limits: Vec<String>,
    pub availability: String,
}

pub fn relative_green_contract_manifest() -> RelativeGreenContractManifest {
    serde_json::from_str(RELATIVE_GREEN_CONTRACT_JSON)
        .expect("checked-in relative green contract must decode")
}

pub fn validate_relative_green_contract(
    contract: &RelativeGreenContractManifest,
) -> Result<(), RelativeGreenError> {
    if contract.schema != RELATIVE_GREEN_CONTRACT_SCHEMA
        || contract.format_version != RELATIVE_GREEN_FORMAT_VERSION
        || contract.source_projection != "green_tree_to_relative_offsets"
        || contract.node_offsets != "child_relative_text_length"
        || contract.absolute_projection != "red_generation_path_prefix_sum"
        || contract.availability != "internal_experimental"
    {
        return Err(RelativeGreenError {
            code: "parse.incremental.contract_drift",
        });
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RelativeGreenTokenText {
    Source {
        text_len: usize,
        content_sha256: [u8; 32],
    },
    Synthetic(String),
}

impl RelativeGreenTokenText {
    fn source_len(&self) -> usize {
        match self {
            Self::Source { text_len, .. } => *text_len,
            Self::Synthetic(_) => 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelativeGreenToken {
    pub kind: SyntaxKind,
    pub text: RelativeGreenTokenText,
    pub trivia: bool,
    pub synthetic: bool,
    pub error: bool,
    pub identity: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RelativeGreenElement {
    Node(Arc<RelativeGreenNode>),
    Token(RelativeGreenToken),
}

impl RelativeGreenElement {
    pub fn text_len(&self) -> usize {
        match self {
            Self::Node(node) => node.text_len,
            Self::Token(token) => token.text.source_len(),
        }
    }

    fn identity(&self) -> &str {
        match self {
            Self::Node(node) => &node.identity,
            Self::Token(token) => &token.identity,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelativeGreenNode {
    pub kind: SyntaxKind,
    pub text_len: usize,
    pub children: Arc<[RelativeGreenElement]>,
    pub synthetic: bool,
    pub error: bool,
    pub identity: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelativeGreenTree {
    pub version: u32,
    pub source_id: String,
    pub source: Arc<str>,
    pub root: Arc<RelativeGreenNode>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RelativeGreenError {
    pub code: &'static str,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RelativeReuseMetrics {
    pub reused_nodes: usize,
    pub reused_bytes: usize,
}

impl RelativeGreenTree {
    pub fn from_green_tree(
        tree: &GreenTree,
        limits: GreenLimits,
    ) -> Result<Self, RelativeGreenError> {
        let mut state = ConversionState {
            cursor: 0,
            nodes: 0,
            synthetic_bytes: 0,
        };
        let root = convert_node(&tree.root, &tree.source, limits, 0, &mut state)?;
        if state.cursor != tree.source.len() || root.text_len != tree.source.len() {
            return Err(RelativeGreenError {
                code: "parse.incremental.source_coverage_mismatch",
            });
        }
        Ok(Self {
            version: RELATIVE_GREEN_FORMAT_VERSION,
            source_id: tree.source_id.clone(),
            source: Arc::clone(&tree.source),
            root,
            metadata: BTreeMap::from([
                ("incremental".into(), "relative-green-v2".into()),
                ("source_projection".into(), "green-tree".into()),
            ]),
        })
    }

    pub fn render_lossless(&self) -> Result<String, RelativeGreenError> {
        self.validate_lengths()?;
        let mut cursor = 0usize;
        let mut output = String::with_capacity(self.source.len());
        render_node(&self.root, &self.source, &mut cursor, &mut output)?;
        if cursor != self.source.len() {
            return Err(RelativeGreenError {
                code: "parse.incremental.source_coverage_mismatch",
            });
        }
        Ok(output)
    }

    /// Builds a lossless editor tree with lines as conservative reparse roots.
    pub fn from_lossless_lines(source_id: impl Into<String>, source: Arc<str>) -> Self {
        let children = build_line_nodes(&source);
        Self {
            version: RELATIVE_GREEN_FORMAT_VERSION,
            source_id: source_id.into(),
            source: Arc::clone(&source),
            root: make_node(SyntaxKind::ROOT, source.len(), children, false, false),
            metadata: BTreeMap::from([
                ("incremental".into(), "relative-green-v2".into()),
                ("source_projection".into(), "lossless-lines".into()),
                ("shape".into(), "lossless-lines".into()),
            ]),
        }
    }

    pub fn validate_lengths(&self) -> Result<(), RelativeGreenError> {
        let total = validate_node_lengths(&self.root)?;
        if total != self.source.len() {
            return Err(RelativeGreenError {
                code: "parse.incremental.source_coverage_mismatch",
            });
        }
        Ok(())
    }
}

fn build_line_nodes(source: &str) -> Vec<RelativeGreenElement> {
    let line_kind = SyntaxKind::named("std.parse.cst", "line");
    source
        .split_inclusive('\n')
        .map(|line| {
            let token = make_token(
                SyntaxKind::SOURCE,
                RelativeGreenTokenText::Source {
                    text_len: line.len(),
                    content_sha256: Sha256::digest(line.as_bytes()).into(),
                },
                false,
                false,
                false,
            );
            RelativeGreenElement::Node(make_node(
                line_kind,
                line.len(),
                vec![RelativeGreenElement::Token(token)],
                false,
                false,
            ))
        })
        .collect()
}

fn validate_node_lengths(node: &RelativeGreenNode) -> Result<usize, RelativeGreenError> {
    let mut total = 0usize;
    for child in node.children.iter() {
        let len = match child {
            RelativeGreenElement::Node(node) => validate_node_lengths(node)?,
            RelativeGreenElement::Token(token) => token.text.source_len(),
        };
        total = total.checked_add(len).ok_or(RelativeGreenError {
            code: "parse.incremental.relative_length_overflow",
        })?;
    }
    if total != node.text_len {
        return Err(RelativeGreenError {
            code: "parse.incremental.source_coverage_mismatch",
        });
    }
    Ok(total)
}

/// Attaches an old subtree to the v2 tree built by the full oracle when their offset-independent identities match.
pub fn reuse_relative_subtrees(
    old: &RelativeGreenTree,
    mut oracle: RelativeGreenTree,
) -> Result<(RelativeGreenTree, RelativeReuseMetrics), RelativeGreenError> {
    let mut metrics = RelativeReuseMetrics::default();
    oracle.root = reuse_node(&old.root, &oracle.root, &mut metrics);
    oracle.render_lossless()?;
    Ok((oracle, metrics))
}

fn reuse_node(
    old: &Arc<RelativeGreenNode>,
    oracle: &Arc<RelativeGreenNode>,
    metrics: &mut RelativeReuseMetrics,
) -> Arc<RelativeGreenNode> {
    if reusable_node(old, oracle) {
        metrics.reused_nodes = metrics
            .reused_nodes
            .saturating_add(count_relative_nodes(old));
        metrics.reused_bytes = metrics.reused_bytes.saturating_add(old.text_len);
        return Arc::clone(old);
    }
    if old.kind != oracle.kind {
        return Arc::clone(oracle);
    }

    let mut children = oracle.children.to_vec();
    let shared = old.children.len().min(oracle.children.len());
    let mut prefix = 0usize;
    while prefix < shared && old.children[prefix].identity() == oracle.children[prefix].identity() {
        reuse_element(&old.children[prefix], &mut children[prefix], metrics);
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < shared.saturating_sub(prefix)
        && old.children[old.children.len() - 1 - suffix].identity()
            == oracle.children[oracle.children.len() - 1 - suffix].identity()
    {
        let old_index = old.children.len() - 1 - suffix;
        let new_index = oracle.children.len() - 1 - suffix;
        reuse_element(&old.children[old_index], &mut children[new_index], metrics);
        suffix += 1;
    }
    for (index, child) in children
        .iter_mut()
        .enumerate()
        .take(shared.saturating_sub(suffix))
        .skip(prefix)
    {
        if let (RelativeGreenElement::Node(old_child), RelativeGreenElement::Node(oracle_child)) =
            (&old.children[index], &oracle.children[index])
        {
            *child = RelativeGreenElement::Node(reuse_node(old_child, oracle_child, metrics));
        }
    }

    Arc::new(RelativeGreenNode {
        kind: oracle.kind,
        text_len: oracle.text_len,
        children: children.into(),
        synthetic: oracle.synthetic,
        error: oracle.error,
        identity: oracle.identity.clone(),
    })
}

fn reusable_node(old: &RelativeGreenNode, oracle: &RelativeGreenNode) -> bool {
    !old.synthetic
        && !old.error
        && !oracle.synthetic
        && !oracle.error
        && old.identity == oracle.identity
}

fn reuse_element(
    old: &RelativeGreenElement,
    oracle: &mut RelativeGreenElement,
    metrics: &mut RelativeReuseMetrics,
) {
    if let (RelativeGreenElement::Node(old), RelativeGreenElement::Node(new)) = (old, oracle) {
        *new = reuse_node(old, new, metrics);
    }
}

fn count_relative_nodes(node: &RelativeGreenNode) -> usize {
    1 + node
        .children
        .iter()
        .filter_map(|child| match child {
            RelativeGreenElement::Node(node) => Some(count_relative_nodes(node)),
            RelativeGreenElement::Token(_) => None,
        })
        .sum::<usize>()
}

struct ConversionState {
    cursor: usize,
    nodes: usize,
    synthetic_bytes: usize,
}

fn convert_node(
    node: &GreenNode,
    source: &str,
    limits: GreenLimits,
    depth: usize,
    state: &mut ConversionState,
) -> Result<Arc<RelativeGreenNode>, RelativeGreenError> {
    if depth >= limits.max_depth {
        return Err(RelativeGreenError {
            code: "parse.green.depth_limit",
        });
    }
    state.nodes = state.nodes.saturating_add(1);
    if state.nodes > limits.max_nodes {
        return Err(RelativeGreenError {
            code: "parse.green.node_limit",
        });
    }
    let start = state.cursor;
    let mut children = Vec::with_capacity(node.children.len());
    for child in node.children.iter() {
        children.push(match child {
            GreenElement::Node(child) => {
                RelativeGreenElement::Node(convert_node(child, source, limits, depth + 1, state)?)
            }
            GreenElement::Token(token) => {
                let text = match &token.text {
                    GreenTokenText::Source(span) => {
                        if span.start != state.cursor
                            || span.end < span.start
                            || span.end > source.len()
                            || !source.is_char_boundary(span.start)
                            || !source.is_char_boundary(span.end)
                        {
                            return Err(RelativeGreenError {
                                code: "parse.incremental.source_coverage_mismatch",
                            });
                        }
                        let bytes = &source.as_bytes()[span.start..span.end];
                        state.cursor = span.end;
                        RelativeGreenTokenText::Source {
                            text_len: bytes.len(),
                            content_sha256: Sha256::digest(bytes).into(),
                        }
                    }
                    GreenTokenText::Synthetic(text) => {
                        state.synthetic_bytes = state.synthetic_bytes.saturating_add(text.len());
                        if state.synthetic_bytes > limits.max_synthetic_bytes {
                            return Err(RelativeGreenError {
                                code: "parse.green.synthetic_limit",
                            });
                        }
                        RelativeGreenTokenText::Synthetic(text.clone())
                    }
                };
                RelativeGreenElement::Token(make_token(
                    token.kind,
                    text,
                    token.trivia,
                    token.synthetic,
                    token.error,
                ))
            }
        });
    }
    let text_len = state.cursor.checked_sub(start).ok_or(RelativeGreenError {
        code: "parse.incremental.relative_length_overflow",
    })?;
    Ok(make_node(
        node.kind,
        text_len,
        children,
        node.synthetic,
        node.error,
    ))
}

fn make_token(
    kind: SyntaxKind,
    text: RelativeGreenTokenText,
    trivia: bool,
    synthetic: bool,
    error: bool,
) -> RelativeGreenToken {
    let mut hasher = Sha256::new();
    hasher.update(RELATIVE_GREEN_FORMAT_VERSION.to_be_bytes());
    hasher.update(kind.0.to_be_bytes());
    hasher.update([u8::from(trivia), u8::from(synthetic), u8::from(error)]);
    match &text {
        RelativeGreenTokenText::Source {
            text_len,
            content_sha256,
        } => {
            hasher.update([0]);
            hasher.update(text_len.to_be_bytes());
            hasher.update(content_sha256);
        }
        RelativeGreenTokenText::Synthetic(text) => {
            hasher.update([1]);
            hasher.update(text.as_bytes());
        }
    }
    RelativeGreenToken {
        kind,
        text,
        trivia,
        synthetic,
        error,
        identity: format!("sha256:{:x}", hasher.finalize()),
    }
}

fn make_node(
    kind: SyntaxKind,
    text_len: usize,
    children: Vec<RelativeGreenElement>,
    synthetic: bool,
    error: bool,
) -> Arc<RelativeGreenNode> {
    let children: Arc<[RelativeGreenElement]> = children.into();
    let mut hasher = Sha256::new();
    hasher.update(RELATIVE_GREEN_FORMAT_VERSION.to_be_bytes());
    hasher.update(kind.0.to_be_bytes());
    hasher.update(text_len.to_be_bytes());
    hasher.update([u8::from(synthetic), u8::from(error)]);
    for child in children.iter() {
        hasher.update(child.identity().as_bytes());
    }
    Arc::new(RelativeGreenNode {
        kind,
        text_len,
        children,
        synthetic,
        error,
        identity: format!("sha256:{:x}", hasher.finalize()),
    })
}

fn render_node(
    node: &RelativeGreenNode,
    source: &str,
    cursor: &mut usize,
    output: &mut String,
) -> Result<(), RelativeGreenError> {
    let start = *cursor;
    for child in node.children.iter() {
        match child {
            RelativeGreenElement::Node(child) => render_node(child, source, cursor, output)?,
            RelativeGreenElement::Token(token) => match &token.text {
                RelativeGreenTokenText::Source {
                    text_len,
                    content_sha256,
                } => {
                    let end = cursor.checked_add(*text_len).ok_or(RelativeGreenError {
                        code: "parse.incremental.relative_length_overflow",
                    })?;
                    let bytes = source
                        .as_bytes()
                        .get(*cursor..end)
                        .ok_or(RelativeGreenError {
                            code: "parse.incremental.source_coverage_mismatch",
                        })?;
                    if <[u8; 32]>::from(Sha256::digest(bytes)) != *content_sha256 {
                        return Err(RelativeGreenError {
                            code: "parse.incremental.identity_mismatch",
                        });
                    }
                    output.push_str(source.get(*cursor..end).ok_or(RelativeGreenError {
                        code: "parse.incremental.source_coverage_mismatch",
                    })?);
                    *cursor = end;
                }
                RelativeGreenTokenText::Synthetic(_) => {}
            },
        }
    }
    if cursor.saturating_sub(start) != node.text_len {
        return Err(RelativeGreenError {
            code: "parse.incremental.source_coverage_mismatch",
        });
    }
    Ok(())
}

static NEXT_RELATIVE_GENERATION: AtomicU64 = AtomicU64::new(1);

struct RelativeRedState {
    generation: AtomicU64,
    document: Mutex<RelativeDocumentState>,
}

#[derive(Clone)]
struct RelativeDocumentState {
    tree: Arc<RelativeGreenTree>,
    diagnostics: Vec<PlanDiagnostic>,
    caches: Vec<ConsumerCacheEntry>,
}

#[derive(Clone)]
pub struct RelativeRedSession {
    state: Arc<RelativeRedState>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativeEditRoute {
    IncrementalLine,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelativeEditOutcome {
    pub generation: u64,
    pub route: RelativeEditRoute,
    pub reparsed_range: ByteSpan,
    pub reparsed_bytes: usize,
    pub reused_nodes: usize,
    pub reused_bytes: usize,
    pub debug_oracle_checked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelativeDocumentEditOutcome {
    pub edit: RelativeEditOutcome,
    pub diagnostic_update: DiagnosticUpdate,
    pub cache_update: ConsumerCacheUpdate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticUpdate {
    pub diagnostics: Vec<PlanDiagnostic>,
    pub preserved_prefix: usize,
    pub shifted_suffix: usize,
    pub regenerated: usize,
    pub invalidated: usize,
    pub offset_delta: isize,
    pub invalidated_old_range: ByteSpan,
    pub invalidated_new_range: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsumerCacheKind {
    Diagnostic,
    SemanticToken,
    Formatter,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsumerCacheEntry {
    pub key: String,
    pub kind: ConsumerCacheKind,
    pub range: ByteSpan,
    pub generation: u64,
    pub shift_safe: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsumerCacheUpdate {
    pub entries: Vec<ConsumerCacheEntry>,
    pub preserved_prefix: usize,
    pub shifted_suffix: usize,
    pub invalidated: Vec<String>,
}

pub fn update_consumer_caches(
    old: &[ConsumerCacheEntry],
    old_range: ByteSpan,
    new_range: ByteSpan,
    new_generation: u64,
) -> Result<ConsumerCacheUpdate, RelativeGreenError> {
    if old_range.start > old_range.end || new_range.start > new_range.end {
        return Err(RelativeGreenError {
            code: "parse.incremental.invalid_edit_range",
        });
    }
    let delta = isize::try_from(new_range.end - new_range.start)
        .ok()
        .and_then(|new_len| {
            isize::try_from(old_range.end - old_range.start)
                .ok()
                .and_then(|old_len| new_len.checked_sub(old_len))
        })
        .ok_or(RelativeGreenError {
            code: "parse.incremental.relative_length_overflow",
        })?;
    let mut entries = Vec::new();
    let mut invalidated = Vec::new();
    let mut preserved_prefix = 0usize;
    let mut shifted_suffix = 0usize;
    for entry in old {
        if entry.range.end <= old_range.start {
            let mut entry = entry.clone();
            entry.generation = new_generation;
            entries.push(entry);
            preserved_prefix += 1;
        } else if entry.range.start >= old_range.end && entry.shift_safe {
            let mut entry = entry.clone();
            entry.range = shift_span(&entry.range, delta)?;
            entry.generation = new_generation;
            entries.push(entry);
            shifted_suffix += 1;
        } else {
            invalidated.push(entry.key.clone());
        }
    }
    entries.sort_by(|left, right| {
        (left.range.start, left.range.end, left.key.as_str()).cmp(&(
            right.range.start,
            right.range.end,
            right.key.as_str(),
        ))
    });
    invalidated.sort();
    Ok(ConsumerCacheUpdate {
        entries,
        preserved_prefix,
        shifted_suffix,
        invalidated,
    })
}

/// Updates the diagnostic sidecar deterministically from the changed root.
pub fn update_diagnostics(
    old: &[PlanDiagnostic],
    old_range: ByteSpan,
    new_range: ByteSpan,
    local_new: &[PlanDiagnostic],
    max_diagnostics: usize,
) -> Result<DiagnosticUpdate, RelativeGreenError> {
    if old_range.start > old_range.end || new_range.start > new_range.end {
        return Err(RelativeGreenError {
            code: "parse.incremental.invalid_edit_range",
        });
    }
    let delta = isize::try_from(new_range.end - new_range.start)
        .ok()
        .and_then(|new_len| {
            isize::try_from(old_range.end - old_range.start)
                .ok()
                .and_then(|old_len| new_len.checked_sub(old_len))
        })
        .ok_or(RelativeGreenError {
            code: "parse.incremental.relative_length_overflow",
        })?;
    let mut diagnostics = Vec::new();
    let mut preserved_prefix = 0usize;
    let mut shifted_suffix = 0usize;
    let mut invalidated = 0usize;
    for diagnostic in old {
        let spans = diagnostic_spans(diagnostic);
        if spans.is_empty() {
            invalidated += 1;
        } else if spans.iter().all(|span| span.end <= old_range.start) {
            diagnostics.push(diagnostic.clone());
            preserved_prefix += 1;
        } else if spans.iter().all(|span| span.start >= old_range.end) {
            diagnostics.push(shift_diagnostic(diagnostic, delta)?);
            shifted_suffix += 1;
        } else {
            invalidated += 1;
        }
    }
    let new_len = new_range.end - new_range.start;
    for diagnostic in local_new {
        if diagnostic_spans(diagnostic)
            .iter()
            .any(|span| span.start > span.end || span.end > new_len)
        {
            return Err(RelativeGreenError {
                code: "parse.incremental.diagnostic_span_out_of_root",
            });
        }
        diagnostics.push(shift_diagnostic(
            diagnostic,
            isize::try_from(new_range.start).map_err(|_| RelativeGreenError {
                code: "parse.incremental.relative_length_overflow",
            })?,
        )?);
    }
    diagnostics.sort_by(|left, right| {
        let left_span = left.primary_span.as_ref();
        let right_span = right.primary_span.as_ref();
        left_span
            .map(|span| (span.start, span.end))
            .cmp(&right_span.map(|span| (span.start, span.end)))
            .then_with(|| left.code.cmp(&right.code))
    });
    if diagnostics.len() > max_diagnostics {
        return Err(RelativeGreenError {
            code: "parse.incremental.diagnostic_limit",
        });
    }
    Ok(DiagnosticUpdate {
        regenerated: local_new.len(),
        diagnostics,
        preserved_prefix,
        shifted_suffix,
        invalidated,
        offset_delta: delta,
        invalidated_old_range: old_range,
        invalidated_new_range: new_range,
    })
}

fn diagnostic_spans(diagnostic: &PlanDiagnostic) -> Vec<&ByteSpan> {
    let mut spans = Vec::new();
    if let Some(span) = &diagnostic.primary_span {
        spans.push(span);
    }
    spans.extend(diagnostic.secondary_spans.iter().map(|span| &span.span));
    if let Some(action) = &diagnostic.action {
        match action {
            RecoveryAction::Delete { span } | RecoveryAction::Skip { span, .. } => spans.push(span),
            RecoveryAction::Default { .. } | RecoveryAction::Insert { .. } => {}
        }
    }
    if let Some(fix) = &diagnostic.fix {
        spans.push(&fix.span);
    }
    spans
}

fn shift_diagnostic(
    diagnostic: &PlanDiagnostic,
    delta: isize,
) -> Result<PlanDiagnostic, RelativeGreenError> {
    let mut shifted = diagnostic.clone();
    if let Some(span) = &mut shifted.primary_span {
        *span = shift_span(span, delta)?;
    }
    for secondary in &mut shifted.secondary_spans {
        secondary.span = shift_span(&secondary.span, delta)?;
    }
    if let Some(action) = &mut shifted.action {
        match action {
            RecoveryAction::Delete { span } | RecoveryAction::Skip { span, .. } => {
                *span = shift_span(span, delta)?;
            }
            RecoveryAction::Default { .. } | RecoveryAction::Insert { .. } => {}
        }
    }
    if let Some(fix) = &mut shifted.fix {
        fix.span = shift_span(&fix.span, delta)?;
    }
    Ok(shifted)
}

fn shift_span(span: &ByteSpan, delta: isize) -> Result<ByteSpan, RelativeGreenError> {
    Ok(ByteSpan {
        start: span
            .start
            .checked_add_signed(delta)
            .ok_or(RelativeGreenError {
                code: "parse.incremental.relative_length_overflow",
            })?,
        end: span
            .end
            .checked_add_signed(delta)
            .ok_or(RelativeGreenError {
                code: "parse.incremental.relative_length_overflow",
            })?,
    })
}

impl RelativeRedSession {
    pub fn new(tree: Arc<RelativeGreenTree>) -> Result<Self, RelativeGreenError> {
        Self::new_with_sidecars(tree, Vec::new(), Vec::new())
    }

    pub fn new_with_sidecars(
        tree: Arc<RelativeGreenTree>,
        diagnostics: Vec<PlanDiagnostic>,
        caches: Vec<ConsumerCacheEntry>,
    ) -> Result<Self, RelativeGreenError> {
        tree.render_lossless()?;
        let source_len = tree.source.len();
        if diagnostics
            .iter()
            .flat_map(diagnostic_spans)
            .any(|span| span.start > span.end || span.end > source_len)
            || caches
                .iter()
                .any(|entry| entry.range.start > entry.range.end || entry.range.end > source_len)
        {
            return Err(RelativeGreenError {
                code: "parse.incremental.sidecar_span_out_of_source",
            });
        }
        Ok(Self {
            state: Arc::new(RelativeRedState {
                generation: AtomicU64::new(1),
                document: Mutex::new(RelativeDocumentState {
                    tree,
                    diagnostics,
                    caches,
                }),
            }),
        })
    }

    pub fn generation(&self) -> u64 {
        self.state.generation.load(Ordering::Acquire)
    }

    pub fn from_lossless_lines(source_id: impl Into<String>, source: Arc<str>) -> Self {
        Self::new(Arc::new(RelativeGreenTree::from_lossless_lines(
            source_id, source,
        )))
        .expect("lossless line tree must validate")
    }

    pub fn source(&self) -> Arc<str> {
        Arc::clone(
            &self
                .state
                .document
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .tree
                .source,
        )
    }

    pub fn tree_snapshot(&self) -> Arc<RelativeGreenTree> {
        self.state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .tree
            .clone()
    }

    pub fn diagnostics_snapshot(&self) -> Vec<PlanDiagnostic> {
        self.state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .diagnostics
            .clone()
    }

    pub fn caches_snapshot(&self) -> Vec<ConsumerCacheEntry> {
        self.state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .caches
            .clone()
    }

    pub fn root(&self) -> RelativeRedNode {
        let generation = self.generation();
        let tree = self
            .state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .tree
            .clone();
        RelativeRedNode {
            state: Some(Arc::downgrade(&self.state)),
            tree,
            generation,
            path: Arc::from([]),
        }
    }

    pub fn replace_tree(&self, tree: Arc<RelativeGreenTree>) -> Result<u64, RelativeGreenError> {
        tree.render_lossless()?;
        let mut current = self
            .state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        current.tree = tree;
        current.diagnostics.clear();
        current.caches.clear();
        let generation = self
            .state
            .generation
            .load(Ordering::Acquire)
            .checked_add(1)
            .ok_or(RelativeGreenError {
                code: "parse.incremental.generation_overflow",
            })?;
        self.state.generation.store(generation, Ordering::Release);
        Ok(generation)
    }

    /// Candidate production path that rebuilds only changed lines under the lossless line shape.
    pub fn apply_line_edit(
        &self,
        edit: &CanonicalEdit,
        limits: EditLimits,
        debug_full_oracle: bool,
    ) -> Result<RelativeEditOutcome, RelativeGreenError> {
        Ok(self
            .apply_line_edit_with_sidecars(edit, limits, debug_full_oracle, &[], usize::MAX)?
            .edit)
    }

    /// Publishes the tree, diagnostics, and consumer cache atomically as one generation.
    pub fn apply_line_edit_with_sidecars(
        &self,
        edit: &CanonicalEdit,
        limits: EditLimits,
        debug_full_oracle: bool,
        local_new_diagnostics: &[PlanDiagnostic],
        max_diagnostics: usize,
    ) -> Result<RelativeDocumentEditOutcome, RelativeGreenError> {
        let (expected_generation, old) = {
            let current = self
                .state
                .document
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                self.state.generation.load(Ordering::Acquire),
                current.clone(),
            )
        };
        if old.tree.metadata.get("shape").map(String::as_str) != Some("lossless-lines") {
            return Err(RelativeGreenError {
                code: "parse.incremental.unsupported_reparse_root",
            });
        }
        let edited = apply_canonical_edit(&old.tree.source, edit, limits)
            .map_err(|error| RelativeGreenError { code: error.code })?;
        let old_start = line_start(&old.tree.source, edit.range.start);
        let old_end = line_end(&old.tree.source, edit.range.end);
        let removed = edit.range.end - edit.range.start;
        let new_end = old_end
            .checked_sub(removed)
            .and_then(|end| end.checked_add(edit.replacement.len()))
            .ok_or(RelativeGreenError {
                code: "parse.incremental.relative_length_overflow",
            })?;

        let mut offset = 0usize;
        let mut prefix = Vec::new();
        let mut suffix = Vec::new();
        for child in old.tree.root.children.iter() {
            let end = offset
                .checked_add(child.text_len())
                .ok_or(RelativeGreenError {
                    code: "parse.incremental.relative_length_overflow",
                })?;
            if end <= old_start {
                prefix.push(child.clone());
            } else if offset >= old_end {
                suffix.push(child.clone());
            }
            offset = end;
        }
        let reused_nodes = prefix
            .iter()
            .chain(suffix.iter())
            .map(count_element_nodes)
            .sum();
        let reused_bytes = prefix
            .iter()
            .chain(suffix.iter())
            .map(RelativeGreenElement::text_len)
            .sum();
        let region = edited.get(old_start..new_end).ok_or(RelativeGreenError {
            code: "parse.incremental.source_coverage_mismatch",
        })?;
        let mut children = prefix;
        children.extend(build_line_nodes(region));
        children.extend(suffix);
        let candidate = RelativeGreenTree {
            version: RELATIVE_GREEN_FORMAT_VERSION,
            source_id: old.tree.source_id.clone(),
            source: Arc::clone(&edited),
            root: make_node(SyntaxKind::ROOT, edited.len(), children, false, false),
            metadata: old.tree.metadata.clone(),
        };
        candidate.render_lossless()?;
        if debug_full_oracle {
            let oracle = RelativeGreenTree::from_lossless_lines(
                old.tree.source_id.clone(),
                Arc::clone(&edited),
            );
            if candidate.root.as_ref() != oracle.root.as_ref()
                || candidate.render_lossless()? != oracle.render_lossless()?
            {
                return Err(RelativeGreenError {
                    code: "parse.incremental.full_reparse_oracle_mismatch",
                });
            }
        }

        let new_generation = expected_generation
            .checked_add(1)
            .ok_or(RelativeGreenError {
                code: "parse.incremental.generation_overflow",
            })?;
        let old_range = ByteSpan {
            start: old_start,
            end: old_end,
        };
        let new_range = ByteSpan {
            start: old_start,
            end: new_end,
        };
        let diagnostic_update = update_diagnostics(
            &old.diagnostics,
            old_range.clone(),
            new_range.clone(),
            local_new_diagnostics,
            max_diagnostics,
        )?;
        let cache_update =
            update_consumer_caches(&old.caches, old_range, new_range.clone(), new_generation)?;

        let mut current = self
            .state
            .document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.state.generation.load(Ordering::Acquire) != expected_generation {
            return Err(RelativeGreenError {
                code: "parse.incremental.concurrent_edit",
            });
        }
        current.tree = Arc::new(candidate);
        current.diagnostics = diagnostic_update.diagnostics.clone();
        current.caches = cache_update.entries.clone();
        self.state
            .generation
            .store(new_generation, Ordering::Release);
        Ok(RelativeDocumentEditOutcome {
            edit: RelativeEditOutcome {
                generation: new_generation,
                route: RelativeEditRoute::IncrementalLine,
                reparsed_range: new_range,
                reparsed_bytes: new_end - old_start,
                reused_nodes,
                reused_bytes,
                debug_oracle_checked: debug_full_oracle,
            },
            diagnostic_update,
            cache_update,
        })
    }
}

fn line_start(source: &str, offset: usize) -> usize {
    source[..offset]
        .rfind('\n')
        .map_or(0, |newline| newline + 1)
}

fn line_end(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |newline| offset + newline + 1)
}

fn count_element_nodes(element: &RelativeGreenElement) -> usize {
    match element {
        RelativeGreenElement::Node(node) => count_relative_nodes(node),
        RelativeGreenElement::Token(_) => 0,
    }
}

#[derive(Clone)]
pub struct RelativeRedTree {
    tree: Arc<RelativeGreenTree>,
    generation: u64,
}

impl RelativeRedTree {
    pub fn new(tree: Arc<RelativeGreenTree>) -> Self {
        Self {
            tree,
            generation: NEXT_RELATIVE_GENERATION.fetch_add(1, Ordering::Relaxed),
        }
    }

    pub fn root(&self) -> RelativeRedNode {
        RelativeRedNode {
            state: None,
            tree: Arc::clone(&self.tree),
            generation: self.generation,
            path: Arc::from([]),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RelativeRedNode {
    state: Option<Weak<RelativeRedState>>,
    tree: Arc<RelativeGreenTree>,
    generation: u64,
    path: Arc<[usize]>,
}

impl RelativeRedNode {
    fn ensure_live(&self) -> Result<(), RelativeGreenError> {
        let Some(state) = &self.state else {
            return Ok(());
        };
        let Some(state) = state.upgrade() else {
            return Err(RelativeGreenError {
                code: "parse.incremental.stale_red_node",
            });
        };
        if state.generation.load(Ordering::Acquire) != self.generation {
            return Err(RelativeGreenError {
                code: "parse.incremental.stale_red_node",
            });
        }
        Ok(())
    }

    fn resolve(&self) -> Result<Arc<RelativeGreenNode>, RelativeGreenError> {
        self.ensure_live()?;
        let mut node = Arc::clone(&self.tree.root);
        for &index in self.path.iter() {
            let Some(RelativeGreenElement::Node(child)) = node.children.get(index) else {
                return Err(RelativeGreenError {
                    code: "parse.incremental.invalid_red_path",
                });
            };
            node = Arc::clone(child);
        }
        Ok(node)
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn range(&self) -> Result<ByteSpan, RelativeGreenError> {
        self.ensure_live()?;
        let mut node = Arc::clone(&self.tree.root);
        let mut start = 0usize;
        for &index in self.path.iter() {
            for sibling in node.children.iter().take(index) {
                start = start
                    .checked_add(sibling.text_len())
                    .ok_or(RelativeGreenError {
                        code: "parse.incremental.relative_length_overflow",
                    })?;
            }
            let Some(RelativeGreenElement::Node(child)) = node.children.get(index) else {
                return Err(RelativeGreenError {
                    code: "parse.incremental.invalid_red_path",
                });
            };
            node = Arc::clone(child);
        }
        Ok(ByteSpan {
            start,
            end: start.checked_add(node.text_len).ok_or(RelativeGreenError {
                code: "parse.incremental.relative_length_overflow",
            })?,
        })
    }

    pub fn children(&self) -> Result<Vec<Self>, RelativeGreenError> {
        let node = self.resolve()?;
        Ok(node
            .children
            .iter()
            .enumerate()
            .filter_map(|(index, child)| match child {
                RelativeGreenElement::Node(_) => {
                    let mut path = self.path.to_vec();
                    path.push(index);
                    Some(Self {
                        state: self.state.clone(),
                        tree: Arc::clone(&self.tree),
                        generation: self.generation,
                        path: path.into(),
                    })
                }
                RelativeGreenElement::Token(_) => None,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::green::{build_green_tree, GreenEvent, GreenToken, GreenTokenText};

    fn line_tree(source: &str) -> GreenTree {
        GreenTree::from_source_and_diagnostics(
            "relative",
            Arc::from(source),
            &[],
            GreenLimits::default(),
        )
        .unwrap()
    }

    fn diagnostic(value: serde_json::Value) -> PlanDiagnostic {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn relative_green_contract_matches_required_semantics() {
        let contract = relative_green_contract_manifest();
        validate_relative_green_contract(&contract).unwrap();
        assert_eq!(contract.source_token.len(), 2);
        assert_eq!(contract.required_failures.len(), 4);
    }

    #[test]
    fn green_v1_conversion_is_lossless_and_projects_absolute_ranges_by_prefix_sum() {
        let v1 = line_tree("a\n日本\n");
        let v2 = Arc::new(RelativeGreenTree::from_green_tree(&v1, GreenLimits::default()).unwrap());
        assert_eq!(v2.render_lossless().unwrap(), v1.render_lossless().unwrap());
        let children = RelativeRedTree::new(v2).root().children().unwrap();
        assert_eq!(children[0].range().unwrap(), ByteSpan { start: 0, end: 2 });
        assert_eq!(children[1].range().unwrap(), ByteSpan { start: 2, end: 9 });
    }

    #[test]
    fn identical_subtrees_share_relative_identity_at_different_offsets() {
        let first =
            RelativeGreenTree::from_green_tree(&line_tree("x\n"), GreenLimits::default()).unwrap();
        let shifted =
            RelativeGreenTree::from_green_tree(&line_tree("prefix\nx\n"), GreenLimits::default())
                .unwrap();
        let RelativeGreenElement::Node(first_line) = &first.root.children[0] else {
            panic!("line")
        };
        let RelativeGreenElement::Node(shifted_line) = &shifted.root.children[1] else {
            panic!("line")
        };
        assert_eq!(first_line.identity, shifted_line.identity);
        assert_ne!(
            line_tree("x\n").root.identity,
            line_tree("prefix\nx\n").root.identity
        );
    }

    #[test]
    fn relative_green_conversion_rejects_source_coverage_gaps() {
        let source: Arc<str> = Arc::from("ab");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::SOURCE,
                text: GreenTokenText::Source(ByteSpan { start: 1, end: 2 }),
                span: ByteSpan { start: 1, end: 2 },
                trivia: false,
                synthetic: false,
                error: false,
            }),
            GreenEvent::Finish { end: 2 },
        ];
        let v1 = build_green_tree("gap", source, &events, GreenLimits::default()).unwrap();
        assert_eq!(
            RelativeGreenTree::from_green_tree(&v1, GreenLimits::default())
                .unwrap_err()
                .code,
            "parse.incremental.source_coverage_mismatch"
        );
    }

    #[test]
    fn relative_green_projects_absolute_ranges_for_duplicates_and_zero_width_synthetic_nodes() {
        let source: Arc<str> = Arc::from("aa");
        let leaf = SyntaxKind::named("relative", "leaf");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: true,
            },
            GreenEvent::Start {
                kind: leaf,
                start: 0,
                synthetic: false,
                error: false,
            },
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::SOURCE,
                text: GreenTokenText::Source(ByteSpan { start: 0, end: 1 }),
                span: ByteSpan { start: 0, end: 1 },
                trivia: false,
                synthetic: false,
                error: false,
            }),
            GreenEvent::Finish { end: 1 },
            GreenEvent::Start {
                kind: SyntaxKind::MISSING,
                start: 1,
                synthetic: true,
                error: true,
            },
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::MISSING,
                text: GreenTokenText::Synthetic("}".into()),
                span: ByteSpan { start: 1, end: 1 },
                trivia: false,
                synthetic: true,
                error: true,
            }),
            GreenEvent::Finish { end: 1 },
            GreenEvent::Start {
                kind: leaf,
                start: 1,
                synthetic: false,
                error: false,
            },
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::SOURCE,
                text: GreenTokenText::Source(ByteSpan { start: 1, end: 2 }),
                span: ByteSpan { start: 1, end: 2 },
                trivia: false,
                synthetic: false,
                error: false,
            }),
            GreenEvent::Finish { end: 2 },
            GreenEvent::Finish { end: 2 },
        ];
        let v1 = build_green_tree("relative", source, &events, GreenLimits::default()).unwrap();
        let v2 = Arc::new(RelativeGreenTree::from_green_tree(&v1, GreenLimits::default()).unwrap());
        let children = RelativeRedTree::new(Arc::clone(&v2))
            .root()
            .children()
            .unwrap();
        assert_eq!(children[0].range().unwrap(), ByteSpan { start: 0, end: 1 });
        assert_eq!(children[1].range().unwrap(), ByteSpan { start: 1, end: 1 });
        assert_eq!(children[2].range().unwrap(), ByteSpan { start: 1, end: 2 });
        let RelativeGreenElement::Node(first) = &v2.root.children[0] else {
            panic!("leaf")
        };
        let RelativeGreenElement::Node(second) = &v2.root.children[2] else {
            panic!("leaf")
        };
        assert_eq!(first.identity, second.identity);
        assert_eq!(v2.render_lossless().unwrap(), "aa");
    }

    #[test]
    fn insertion_shares_suffix_subtrees_even_when_offsets_shift() {
        let old = RelativeGreenTree::from_green_tree(&line_tree("a\nb\n"), GreenLimits::default())
            .unwrap();
        let old_suffix = match &old.root.children[1] {
            RelativeGreenElement::Node(node) => Arc::clone(node),
            _ => panic!("line"),
        };
        let oracle =
            RelativeGreenTree::from_green_tree(&line_tree("a\nx\nb\n"), GreenLimits::default())
                .unwrap();
        let (patched, metrics) = reuse_relative_subtrees(&old, oracle).unwrap();
        let new_suffix = match &patched.root.children[2] {
            RelativeGreenElement::Node(node) => node,
            _ => panic!("line"),
        };
        assert!(Arc::ptr_eq(&old_suffix, new_suffix));
        assert!(metrics.reused_nodes >= 2);
        assert!(metrics.reused_bytes >= 4);
        assert_eq!(patched.render_lossless().unwrap(), "a\nx\nb\n");
        let ranges = RelativeRedTree::new(Arc::new(patched))
            .root()
            .children()
            .unwrap();
        assert_eq!(ranges[2].range().unwrap(), ByteSpan { start: 4, end: 6 });
    }

    #[test]
    fn deletion_shares_suffix_subtrees_even_when_offsets_shift() {
        let old =
            RelativeGreenTree::from_green_tree(&line_tree("a\nx\nb\n"), GreenLimits::default())
                .unwrap();
        let old_suffix = match &old.root.children[2] {
            RelativeGreenElement::Node(node) => Arc::clone(node),
            _ => panic!("line"),
        };
        let oracle =
            RelativeGreenTree::from_green_tree(&line_tree("a\nb\n"), GreenLimits::default())
                .unwrap();
        let (patched, _) = reuse_relative_subtrees(&old, oracle).unwrap();
        let new_suffix = match &patched.root.children[1] {
            RelativeGreenElement::Node(node) => node,
            _ => panic!("line"),
        };
        assert!(Arc::ptr_eq(&old_suffix, new_suffix));
        assert_eq!(patched.render_lossless().unwrap(), "a\nb\n");
        let ranges = RelativeRedTree::new(Arc::new(patched))
            .root()
            .children()
            .unwrap();
        assert_eq!(ranges[1].range().unwrap(), ByteSpan { start: 2, end: 4 });
    }

    #[test]
    fn relative_validator_rejects_overflow_and_identity_mismatches() {
        let huge_token = RelativeGreenToken {
            kind: SyntaxKind::SOURCE,
            text: RelativeGreenTokenText::Source {
                text_len: usize::MAX,
                content_sha256: [0; 32],
            },
            trivia: false,
            synthetic: false,
            error: false,
            identity: "huge".into(),
        };
        let one_token = RelativeGreenToken {
            kind: SyntaxKind::SOURCE,
            text: RelativeGreenTokenText::Source {
                text_len: 1,
                content_sha256: [0; 32],
            },
            trivia: false,
            synthetic: false,
            error: false,
            identity: "one".into(),
        };
        let huge = Arc::new(RelativeGreenNode {
            kind: SyntaxKind::SOURCE,
            text_len: usize::MAX,
            children: Arc::from([RelativeGreenElement::Token(huge_token)]),
            synthetic: false,
            error: false,
            identity: "huge-node".into(),
        });
        let one = Arc::new(RelativeGreenNode {
            kind: SyntaxKind::SOURCE,
            text_len: 1,
            children: Arc::from([RelativeGreenElement::Token(one_token)]),
            synthetic: false,
            error: false,
            identity: "one-node".into(),
        });
        let overflow = RelativeGreenTree {
            version: 2,
            source_id: "overflow".into(),
            source: Arc::from(""),
            root: Arc::new(RelativeGreenNode {
                kind: SyntaxKind::ROOT,
                text_len: usize::MAX,
                children: Arc::from([
                    RelativeGreenElement::Node(huge),
                    RelativeGreenElement::Node(one),
                ]),
                synthetic: false,
                error: false,
                identity: "root".into(),
            }),
            metadata: BTreeMap::new(),
        };
        assert_eq!(
            overflow.validate_lengths().unwrap_err().code,
            "parse.incremental.relative_length_overflow"
        );

        let mismatch = RelativeGreenTree {
            version: 2,
            source_id: "mismatch".into(),
            source: Arc::from("a"),
            root: Arc::new(RelativeGreenNode {
                kind: SyntaxKind::ROOT,
                text_len: 1,
                children: Arc::from([RelativeGreenElement::Token(RelativeGreenToken {
                    kind: SyntaxKind::SOURCE,
                    text: RelativeGreenTokenText::Source {
                        text_len: 1,
                        content_sha256: [0; 32],
                    },
                    trivia: false,
                    synthetic: false,
                    error: false,
                    identity: "bad".into(),
                })]),
                synthetic: false,
                error: false,
                identity: "bad-root".into(),
            }),
            metadata: BTreeMap::new(),
        };
        assert_eq!(
            mismatch.render_lossless().unwrap_err().code,
            "parse.incremental.identity_mismatch"
        );
    }

    #[test]
    fn relative_red_session_rejects_stale_generations_after_tree_replacement() {
        let first = Arc::new(
            RelativeGreenTree::from_green_tree(&line_tree("a\n"), GreenLimits::default()).unwrap(),
        );
        let session = RelativeRedSession::new(first).unwrap();
        let old_root = session.root();
        let second = Arc::new(
            RelativeGreenTree::from_green_tree(&line_tree("b\n"), GreenLimits::default()).unwrap(),
        );
        assert_eq!(session.replace_tree(second).unwrap(), 2);
        assert_eq!(
            old_root.range().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
        assert_eq!(
            session.root().range().unwrap(),
            ByteSpan { start: 0, end: 2 }
        );
    }

    #[test]
    fn line_edits_rebuild_only_changed_lines_share_suffixes_and_match_full_oracle() {
        let source = (0..100)
            .map(|index| format!("line-{index:03}\n"))
            .collect::<String>();
        let target = source.find("line-050").unwrap();
        let session = RelativeRedSession::from_lossless_lines("editor", Arc::from(source));
        let old_suffix = {
            let tree = session.tree_snapshot();
            match tree.root.children.last().unwrap() {
                RelativeGreenElement::Node(node) => Arc::clone(node),
                _ => panic!("line node"),
            }
        };
        let old_root = session.root();
        let outcome = session
            .apply_line_edit(
                &CanonicalEdit {
                    range: ByteSpan {
                        start: target,
                        end: target + "line-050".len(),
                    },
                    replacement: "changed\ninserted".into(),
                },
                EditLimits::default(),
                true,
            )
            .unwrap();
        assert_eq!(outcome.route, RelativeEditRoute::IncrementalLine);
        assert!(outcome.debug_oracle_checked);
        assert!(outcome.reparsed_bytes < session.source().len() / 10);
        assert!(outcome.reused_nodes >= 99);
        assert!(outcome.reused_bytes > session.source().len() * 9 / 10);
        let new_suffix = {
            let tree = session.tree_snapshot();
            assert_eq!(tree.render_lossless().unwrap(), tree.source.as_ref());
            match tree.root.children.last().unwrap() {
                RelativeGreenElement::Node(node) => Arc::clone(node),
                _ => panic!("line node"),
            }
        };
        assert!(Arc::ptr_eq(&old_suffix, &new_suffix));
        assert_eq!(
            old_root.range().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
    }

    #[test]
    fn non_line_shapes_report_fallback_instead_of_incremental_success() {
        let v1 = line_tree("a\n");
        let v2 = Arc::new(RelativeGreenTree::from_green_tree(&v1, GreenLimits::default()).unwrap());
        let session = RelativeRedSession::new(v2).unwrap();
        let error = session
            .apply_line_edit(
                &CanonicalEdit {
                    range: ByteSpan { start: 0, end: 1 },
                    replacement: "b".into(),
                },
                EditLimits::default(),
                true,
            )
            .unwrap_err();
        assert_eq!(error.code, "parse.incremental.unsupported_reparse_root");
        assert_eq!(session.generation(), 1);
        assert_eq!(session.source().as_ref(), "a\n");
    }

    #[test]
    fn diagnostic_sidecar_preserves_prefix_rebuilds_root_and_shifts_all_suffix_spans() {
        let old = vec![
            diagnostic(serde_json::json!({
                "code":"prefix", "primary_span":{"start":1,"end":2}
            })),
            diagnostic(serde_json::json!({
                "code":"cross", "primary_span":{"start":4,"end":6}
            })),
            diagnostic(serde_json::json!({"code":"spanless"})),
            diagnostic(serde_json::json!({
                "code":"suffix",
                "primary_span":{"start":12,"end":13},
                "secondary_spans":[{"span":{"start":13,"end":14},"label":"s"}],
                "action":{"kind":"delete","span":{"start":12,"end":13}},
                "fix":{"span":{"start":12,"end":13},"replacement":"x","applicable":true}
            })),
        ];
        let local = vec![diagnostic(serde_json::json!({
            "code":"local", "primary_span":{"start":2,"end":3}
        }))];
        let update = update_diagnostics(
            &old,
            ByteSpan { start: 5, end: 10 },
            ByteSpan { start: 5, end: 12 },
            &local,
            16,
        )
        .unwrap();
        assert_eq!(update.preserved_prefix, 1);
        assert_eq!(update.shifted_suffix, 1);
        assert_eq!(update.regenerated, 1);
        assert_eq!(update.invalidated, 2);
        assert_eq!(update.offset_delta, 2);
        assert_eq!(
            update
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code.as_ref())
                .collect::<Vec<_>>(),
            vec!["prefix", "local", "suffix"]
        );
        assert_eq!(
            update.diagnostics[1].primary_span,
            Some(ByteSpan { start: 7, end: 8 })
        );
        let suffix = &update.diagnostics[2];
        assert_eq!(suffix.primary_span, Some(ByteSpan { start: 14, end: 15 }));
        assert_eq!(
            suffix.secondary_spans[0].span,
            ByteSpan { start: 15, end: 16 }
        );
        assert!(matches!(
            suffix.action,
            Some(RecoveryAction::Delete {
                span: ByteSpan { start: 14, end: 15 }
            })
        ));
        assert_eq!(
            suffix.fix.as_ref().unwrap().span,
            ByteSpan { start: 14, end: 15 }
        );
    }

    #[test]
    fn diagnostic_sidecar_rejects_out_of_root_spans_and_limit_violations_before_publish() {
        let outside = vec![diagnostic(serde_json::json!({
            "code":"outside", "primary_span":{"start":0,"end":4}
        }))];
        assert_eq!(
            update_diagnostics(
                &[],
                ByteSpan { start: 0, end: 1 },
                ByteSpan { start: 0, end: 3 },
                &outside,
                10,
            )
            .unwrap_err()
            .code,
            "parse.incremental.diagnostic_span_out_of_root"
        );
        let one = vec![diagnostic(serde_json::json!({
            "code":"one", "primary_span":{"start":0,"end":0}
        }))];
        assert_eq!(
            update_diagnostics(
                &[],
                ByteSpan { start: 0, end: 0 },
                ByteSpan { start: 0, end: 1 },
                &one,
                0,
            )
            .unwrap_err()
            .code,
            "parse.incremental.diagnostic_limit"
        );
    }

    #[test]
    fn consumer_cache_preserves_prefix_shifts_safe_suffix_entries_and_invalidates_others() {
        let entries = vec![
            ConsumerCacheEntry {
                key: "prefix-token".into(),
                kind: ConsumerCacheKind::SemanticToken,
                range: ByteSpan { start: 1, end: 2 },
                generation: 1,
                shift_safe: true,
            },
            ConsumerCacheEntry {
                key: "changed-diagnostic".into(),
                kind: ConsumerCacheKind::Diagnostic,
                range: ByteSpan { start: 6, end: 7 },
                generation: 1,
                shift_safe: false,
            },
            ConsumerCacheEntry {
                key: "suffix-token".into(),
                kind: ConsumerCacheKind::SemanticToken,
                range: ByteSpan { start: 12, end: 14 },
                generation: 1,
                shift_safe: true,
            },
            ConsumerCacheEntry {
                key: "suffix-formatter".into(),
                kind: ConsumerCacheKind::Formatter,
                range: ByteSpan { start: 15, end: 20 },
                generation: 1,
                shift_safe: false,
            },
        ];
        let update = update_consumer_caches(
            &entries,
            ByteSpan { start: 5, end: 10 },
            ByteSpan { start: 5, end: 12 },
            2,
        )
        .unwrap();
        assert_eq!(update.preserved_prefix, 1);
        assert_eq!(update.shifted_suffix, 1);
        assert_eq!(
            update.invalidated,
            vec!["changed-diagnostic", "suffix-formatter"]
        );
        assert_eq!(update.entries[0].generation, 2);
        assert_eq!(update.entries[1].key, "suffix-token");
        assert_eq!(update.entries[1].range, ByteSpan { start: 14, end: 16 });
        assert_eq!(update.entries[1].generation, 2);
    }

    #[test]
    fn document_edits_publish_tree_diagnostics_and_cache_in_one_generation() {
        let source: Arc<str> = Arc::from("before\nchange\nafter\n");
        let tree = Arc::new(RelativeGreenTree::from_lossless_lines(
            "atomic",
            Arc::clone(&source),
        ));
        let diagnostics = vec![
            diagnostic(serde_json::json!({
                "code":"changed", "primary_span":{"start":7,"end":13}
            })),
            diagnostic(serde_json::json!({
                "code":"suffix", "primary_span":{"start":14,"end":19}
            })),
        ];
        let caches = vec![
            ConsumerCacheEntry {
                key: "prefix-token".into(),
                kind: ConsumerCacheKind::SemanticToken,
                range: ByteSpan { start: 0, end: 6 },
                generation: 1,
                shift_safe: true,
            },
            ConsumerCacheEntry {
                key: "changed-format".into(),
                kind: ConsumerCacheKind::Formatter,
                range: ByteSpan { start: 7, end: 13 },
                generation: 1,
                shift_safe: false,
            },
        ];
        let session = RelativeRedSession::new_with_sidecars(tree, diagnostics, caches).unwrap();
        let local = vec![diagnostic(serde_json::json!({
            "code":"new-local", "primary_span":{"start":0,"end":7}
        }))];
        let old_root = session.root();
        let outcome = session
            .apply_line_edit_with_sidecars(
                &CanonicalEdit {
                    range: ByteSpan { start: 7, end: 13 },
                    replacement: "changed".into(),
                },
                EditLimits::default(),
                true,
                &local,
                16,
            )
            .unwrap();

        assert_eq!(outcome.edit.generation, 2);
        assert_eq!(session.generation(), 2);
        assert_eq!(session.source().as_ref(), "before\nchanged\nafter\n");
        assert_eq!(outcome.diagnostic_update.invalidated, 1);
        assert_eq!(outcome.diagnostic_update.shifted_suffix, 1);
        assert_eq!(outcome.cache_update.invalidated, vec!["changed-format"]);
        assert_eq!(session.caches_snapshot()[0].generation, 2);
        assert_eq!(
            session
                .diagnostics_snapshot()
                .iter()
                .map(|diagnostic| diagnostic.code.as_ref())
                .collect::<Vec<_>>(),
            vec!["new-local", "suffix"]
        );
        assert_eq!(
            old_root.range().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
    }
}
