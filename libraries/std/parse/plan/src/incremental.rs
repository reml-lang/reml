//! Read-only red facade over immutable green trees.
//!
//! This module provides traversal and occurrence identity. Incremental parsing,
//! edit application, and subtree replacement remain unavailable under `full_reparse_only`.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::green::{GreenElement, GreenNode, GreenToken, GreenTree, SyntaxKind};
use crate::ByteSpan;

pub const RED_FACADE_SCHEMA: &str = "reml.std-parse-red-facade/1";
pub const EDIT_SCHEMA: &str = "reml.std-parse-canonical-edit/1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedError {
    pub code: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanonicalEdit {
    pub range: ByteSpan,
    pub replacement: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditLimits {
    pub max_replacement_bytes: usize,
    pub max_result_bytes: usize,
}

impl Default for EditLimits {
    fn default() -> Self {
        Self {
            max_replacement_bytes: 16 * 1024 * 1024,
            max_result_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReparseRoute {
    FullFallback,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReparseOutcome {
    pub generation: u64,
    pub route: ReparseRoute,
    pub fallback_reason: &'static str,
    pub old_range: ByteSpan,
    pub new_range: ByteSpan,
    pub reused_nodes: usize,
    pub reused_bytes: usize,
}

#[derive(Clone, Debug)]
pub enum ReparseRootSelection {
    Selected {
        node: RedNode,
        kind: SyntaxKind,
        range: ByteSpan,
    },
    FullFallback {
        reason: &'static str,
    },
}

pub fn apply_canonical_edit(
    source: &str,
    edit: &CanonicalEdit,
    limits: EditLimits,
) -> Result<Arc<str>, RedError> {
    if edit.range.start > edit.range.end || edit.range.end > source.len() {
        return Err(RedError {
            code: "parse.incremental.invalid_edit_range",
        });
    }
    if !source.is_char_boundary(edit.range.start) || !source.is_char_boundary(edit.range.end) {
        return Err(RedError {
            code: "parse.incremental.invalid_utf8_boundary",
        });
    }
    if edit.replacement.len() > limits.max_replacement_bytes {
        return Err(RedError {
            code: "parse.incremental.replacement_limit",
        });
    }
    let removed = edit.range.end - edit.range.start;
    let result_len = source
        .len()
        .checked_sub(removed)
        .and_then(|len| len.checked_add(edit.replacement.len()))
        .ok_or(RedError {
            code: "parse.incremental.result_limit",
        })?;
    if result_len > limits.max_result_bytes {
        return Err(RedError {
            code: "parse.incremental.result_limit",
        });
    }
    let mut result = String::with_capacity(result_len);
    result.push_str(&source[..edit.range.start]);
    result.push_str(&edit.replacement);
    result.push_str(&source[edit.range.end..]);
    Ok(Arc::from(result))
}

struct RedState {
    generation: AtomicU64,
    tree: Mutex<Arc<GreenTree>>,
}

/// Owns the current tree generation visible to one consumer.
#[derive(Clone)]
pub struct RedSession {
    state: Arc<RedState>,
}

impl RedSession {
    pub fn new(tree: Arc<GreenTree>) -> Self {
        Self {
            state: Arc::new(RedState {
                generation: AtomicU64::new(1),
                tree: Mutex::new(tree),
            }),
        }
    }

    pub fn generation(&self) -> u64 {
        self.state.generation.load(Ordering::Acquire)
    }

    pub fn root(&self) -> RedNode {
        let generation = self.generation();
        let tree = self
            .state
            .tree
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        RedNode::new(Arc::downgrade(&self.state), tree, generation, Vec::new())
    }

    pub fn source(&self) -> Arc<str> {
        Arc::clone(
            &self
                .state
                .tree
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .source,
        )
    }

    /// Publishes a full reparse as a new generation.
    ///
    /// This lets red tree consumers verify stale handle rules before PH4 implements incremental patching.
    pub fn replace_full_tree(&self, tree: Arc<GreenTree>) -> u64 {
        let mut current = self
            .state
            .tree
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *current = tree;
        self.state.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Validates a canonical edit and builds a new tree using the full-reparse oracle.
    ///
    /// This is the correctness path before incremental patching. The generation advances only on success.
    pub fn apply_full_reparse<F>(
        &self,
        edit: &CanonicalEdit,
        limits: EditLimits,
        reparse: F,
    ) -> Result<ReparseOutcome, RedError>
    where
        F: FnOnce(Arc<str>) -> Result<GreenTree, RedError>,
    {
        let (expected_generation, old_tree) = {
            let current = self
                .state
                .tree
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                self.state.generation.load(Ordering::Acquire),
                Arc::clone(&current),
            )
        };
        let edited = apply_canonical_edit(&old_tree.source, edit, limits)?;
        let mut tree = reparse(Arc::clone(&edited))?;
        if tree.source.as_ref() != edited.as_ref()
            || tree.render_lossless().map_err(|_| RedError {
                code: "parse.incremental.full_reparse_oracle_mismatch",
            })? != edited.as_ref()
        {
            return Err(RedError {
                code: "parse.incremental.full_reparse_oracle_mismatch",
            });
        }
        let mut reuse = ReuseMetrics::default();
        tree.root =
            reuse_unchanged_prefix(&old_tree.root, &tree.root, edit.range.start, &mut reuse);

        let mut current = self
            .state
            .tree
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.state.generation.load(Ordering::Acquire) != expected_generation {
            return Err(RedError {
                code: "parse.incremental.concurrent_edit",
            });
        }
        *current = Arc::new(tree);
        let generation = self.state.generation.fetch_add(1, Ordering::AcqRel) + 1;
        Ok(ReparseOutcome {
            generation,
            route: ReparseRoute::FullFallback,
            fallback_reason: "incremental_not_implemented",
            old_range: edit.range.clone(),
            new_range: ByteSpan {
                start: edit.range.start,
                end: edit.range.start + edit.replacement.len(),
            },
            reused_nodes: reuse.nodes,
            reused_bytes: reuse.bytes,
        })
    }
}

#[derive(Default)]
struct ReuseMetrics {
    nodes: usize,
    bytes: usize,
}

fn reuse_unchanged_prefix(
    old: &Arc<GreenNode>,
    oracle: &Arc<GreenNode>,
    edit_start: usize,
    metrics: &mut ReuseMetrics,
) -> Arc<GreenNode> {
    if old.span.end <= edit_start && !old.synthetic && !old.error && old.identity == oracle.identity
    {
        metrics.nodes = metrics.nodes.saturating_add(count_nodes(old));
        metrics.bytes = metrics
            .bytes
            .saturating_add(old.span.end.saturating_sub(old.span.start));
        return Arc::clone(old);
    }
    if old.kind != oracle.kind || old.children.len() != oracle.children.len() {
        return Arc::clone(oracle);
    }

    let mut changed = false;
    let children = oracle
        .children
        .iter()
        .enumerate()
        .map(|(index, child)| match (old.children.get(index), child) {
            (Some(GreenElement::Node(old_child)), GreenElement::Node(oracle_child)) => {
                let reused = reuse_unchanged_prefix(old_child, oracle_child, edit_start, metrics);
                changed |= !Arc::ptr_eq(&reused, oracle_child);
                GreenElement::Node(reused)
            }
            _ => child.clone(),
        })
        .collect::<Vec<_>>();
    if !changed {
        return Arc::clone(oracle);
    }
    Arc::new(GreenNode {
        kind: oracle.kind,
        span: oracle.span.clone(),
        children: children.into(),
        synthetic: oracle.synthetic,
        error: oracle.error,
        identity: oracle.identity.clone(),
    })
}

fn count_nodes(node: &GreenNode) -> usize {
    1 + node
        .children
        .iter()
        .filter_map(|child| match child {
            GreenElement::Node(node) => Some(count_nodes(node)),
            GreenElement::Token(_) => None,
        })
        .sum::<usize>()
}

#[derive(Clone)]
pub struct RedNode {
    state: Weak<RedState>,
    tree: Arc<GreenTree>,
    generation: u64,
    /// Sequence of `GreenElement` indices. The root path is empty.
    path: Arc<[usize]>,
}

impl fmt::Debug for RedNode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedNode")
            .field("generation", &self.generation)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl RedNode {
    fn new(state: Weak<RedState>, tree: Arc<GreenTree>, generation: u64, path: Vec<usize>) -> Self {
        Self {
            state,
            tree,
            generation,
            path: path.into(),
        }
    }

    fn ensure_live(&self) -> Result<(), RedError> {
        let Some(state) = self.state.upgrade() else {
            return Err(RedError {
                code: "parse.incremental.stale_red_node",
            });
        };
        if state.generation.load(Ordering::Acquire) != self.generation {
            return Err(RedError {
                code: "parse.incremental.stale_red_node",
            });
        }
        Ok(())
    }

    fn green(&self) -> Result<Arc<GreenNode>, RedError> {
        self.ensure_live()?;
        let mut node = Arc::clone(&self.tree.root);
        for &index in self.path.iter() {
            let Some(GreenElement::Node(child)) = node.children.get(index) else {
                return Err(RedError {
                    code: "parse.incremental.invalid_red_path",
                });
            };
            node = Arc::clone(child);
        }
        Ok(node)
    }

    pub fn generation(&self) -> Result<u64, RedError> {
        self.ensure_live()?;
        Ok(self.generation)
    }

    pub fn occurrence_identity(&self) -> Result<String, RedError> {
        self.ensure_live()?;
        let path = self
            .path
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(".");
        Ok(format!("red:{}:{path}", self.generation))
    }

    pub fn kind(&self) -> Result<SyntaxKind, RedError> {
        Ok(self.green()?.kind)
    }

    pub fn range(&self) -> Result<ByteSpan, RedError> {
        Ok(self.green()?.span.clone())
    }

    pub fn is_error(&self) -> Result<bool, RedError> {
        Ok(self.green()?.error)
    }

    pub fn is_synthetic(&self) -> Result<bool, RedError> {
        Ok(self.green()?.synthetic)
    }

    pub fn parent(&self) -> Result<Option<Self>, RedError> {
        self.ensure_live()?;
        if self.path.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self::new(
            self.state.clone(),
            Arc::clone(&self.tree),
            self.generation,
            self.path[..self.path.len() - 1].to_vec(),
        )))
    }

    pub fn children(&self) -> Result<Vec<RedElement>, RedError> {
        let node = self.green()?;
        Ok(node
            .children
            .iter()
            .enumerate()
            .map(|(index, child)| self.wrap_child(index, child))
            .collect())
    }

    pub fn child_node_of_kind(&self, kind: SyntaxKind) -> Result<Option<Self>, RedError> {
        Ok(self.children()?.into_iter().find_map(|child| match child {
            RedElement::Node(node) if node.kind().ok() == Some(kind) => Some(node),
            _ => None,
        }))
    }

    /// Selects the deepest eligible node that uniquely contains the edit as a conservative reparse root.
    pub fn select_reparse_root(
        &self,
        edit_range: &ByteSpan,
        supported_kinds: &[SyntaxKind],
    ) -> Result<ReparseRootSelection, RedError> {
        let root = self.green()?;
        if edit_range.start > edit_range.end
            || edit_range.start < root.span.start
            || edit_range.end > root.span.end
        {
            return Err(RedError {
                code: "parse.incremental.invalid_edit_range",
            });
        }

        let mut current = self.clone();
        let mut selected = supported_kinds
            .contains(&root.kind)
            .then(|| (self.clone(), root.kind, root.span.clone()));
        loop {
            let children = current.children()?;
            let containing = children
                .into_iter()
                .filter_map(|child| match child {
                    RedElement::Node(node) => Some(node),
                    RedElement::Token(_) => None,
                })
                .filter_map(|node| {
                    let range = node.range().ok()?;
                    (range.start <= edit_range.start && edit_range.end <= range.end)
                        .then_some((node, range))
                })
                .collect::<Vec<_>>();
            match containing.as_slice() {
                [] => break,
                [(node, range)] => {
                    let kind = node.kind()?;
                    if supported_kinds.contains(&kind) {
                        selected = Some((node.clone(), kind, range.clone()));
                    }
                    current = node.clone();
                }
                _ => {
                    return Ok(ReparseRootSelection::FullFallback {
                        reason: "ambiguous_node_boundary",
                    })
                }
            }
        }

        Ok(match selected {
            Some((node, kind, range)) => ReparseRootSelection::Selected { node, kind, range },
            None => ReparseRootSelection::FullFallback {
                reason: "unsupported_reparse_root",
            },
        })
    }

    pub fn previous_sibling(&self) -> Result<Option<RedElement>, RedError> {
        self.sibling(-1)
    }

    pub fn next_sibling(&self) -> Result<Option<RedElement>, RedError> {
        self.sibling(1)
    }

    fn sibling(&self, direction: isize) -> Result<Option<RedElement>, RedError> {
        self.ensure_live()?;
        let Some((&index, parent_path)) = self.path.split_last() else {
            return Ok(None);
        };
        let parent = Self::new(
            self.state.clone(),
            Arc::clone(&self.tree),
            self.generation,
            parent_path.to_vec(),
        );
        let parent_green = parent.green()?;
        let sibling = index.checked_add_signed(direction);
        Ok(sibling
            .and_then(|sibling| {
                parent_green
                    .children
                    .get(sibling)
                    .map(|child| (sibling, child))
            })
            .map(|(sibling, child)| parent.wrap_child(sibling, child)))
    }

    fn wrap_child(&self, index: usize, child: &GreenElement) -> RedElement {
        let mut path = self.path.to_vec();
        path.push(index);
        match child {
            GreenElement::Node(_) => RedElement::Node(Self::new(
                self.state.clone(),
                Arc::clone(&self.tree),
                self.generation,
                path,
            )),
            GreenElement::Token(token) => RedElement::Token(RedToken {
                state: self.state.clone(),
                generation: self.generation,
                path: path.into(),
                green: token.clone(),
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RedToken {
    state: Weak<RedState>,
    generation: u64,
    path: Arc<[usize]>,
    green: GreenToken,
}

impl RedToken {
    fn ensure_live(&self) -> Result<(), RedError> {
        let Some(state) = self.state.upgrade() else {
            return Err(RedError {
                code: "parse.incremental.stale_red_node",
            });
        };
        if state.generation.load(Ordering::Acquire) != self.generation {
            return Err(RedError {
                code: "parse.incremental.stale_red_node",
            });
        }
        Ok(())
    }

    pub fn occurrence_identity(&self) -> Result<String, RedError> {
        self.ensure_live()?;
        let path = self
            .path
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(".");
        Ok(format!("red-token:{}:{path}", self.generation))
    }

    pub fn token(&self) -> Result<&GreenToken, RedError> {
        self.ensure_live()?;
        Ok(&self.green)
    }
}

#[derive(Clone, Debug)]
pub enum RedElement {
    Node(RedNode),
    Token(RedToken),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::green::{build_green_tree, GreenEvent, GreenLimits, GreenTokenText};

    fn duplicate_tree() -> Arc<GreenTree> {
        let source: Arc<str> = Arc::from("aa");
        let leaf = SyntaxKind::named("test", "leaf");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            GreenEvent::Start {
                kind: leaf,
                start: 0,
                synthetic: false,
                error: false,
            },
            token(0, 1),
            GreenEvent::Finish { end: 1 },
            GreenEvent::Start {
                kind: leaf,
                start: 1,
                synthetic: false,
                error: false,
            },
            token(1, 2),
            GreenEvent::Finish { end: 2 },
            GreenEvent::Finish { end: 2 },
        ];
        Arc::new(build_green_tree("red", source, &events, GreenLimits::default()).unwrap())
    }

    fn token(start: usize, end: usize) -> GreenEvent {
        GreenEvent::Token(GreenToken {
            kind: SyntaxKind::SOURCE,
            text: GreenTokenText::Source(ByteSpan { start, end }),
            span: ByteSpan { start, end },
            trivia: false,
            synthetic: false,
            error: false,
        })
    }

    #[test]
    fn occurrence_paths_distinguish_duplicate_subtrees() {
        let session = RedSession::new(duplicate_tree());
        let children = session.root().children().unwrap();
        let RedElement::Node(first) = &children[0] else {
            panic!("node")
        };
        let RedElement::Node(second) = &children[1] else {
            panic!("node")
        };
        assert_ne!(
            first.occurrence_identity().unwrap(),
            second.occurrence_identity().unwrap()
        );
        assert_eq!(
            first.parent().unwrap().unwrap().kind().unwrap(),
            SyntaxKind::ROOT
        );
        assert!(matches!(
            first.next_sibling().unwrap(),
            Some(RedElement::Node(_))
        ));
        assert!(matches!(
            second.previous_sibling().unwrap(),
            Some(RedElement::Node(_))
        ));
    }

    #[test]
    fn replacing_full_tree_invalidates_old_red_nodes_and_tokens() {
        let tree = duplicate_tree();
        let session = RedSession::new(Arc::clone(&tree));
        let root = session.root();
        let token = match &root.children().unwrap()[0] {
            RedElement::Node(node) => match &node.children().unwrap()[0] {
                RedElement::Token(token) => token.clone(),
                _ => panic!("token"),
            },
            _ => panic!("node"),
        };
        assert_eq!(session.replace_full_tree(tree), 2);
        assert_eq!(
            root.kind().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
        assert_eq!(
            token.token().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
        assert_eq!(session.root().generation().unwrap(), 2);
    }

    #[test]
    fn typed_optional_child_lookup_returns_none_for_missing_child() {
        let session = RedSession::new(duplicate_tree());
        assert!(session
            .root()
            .child_node_of_kind(SyntaxKind::MISSING)
            .unwrap()
            .is_none());
    }

    #[test]
    fn best_effort_traversal_yields_missing_error_and_synthetic_nodes_in_source_order() {
        let source: Arc<str> = Arc::from("");
        let missing = SyntaxKind::MISSING;
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: true,
            },
            GreenEvent::Start {
                kind: missing,
                start: 0,
                synthetic: true,
                error: true,
            },
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::MISSING,
                text: GreenTokenText::Synthetic("}".into()),
                span: ByteSpan { start: 0, end: 0 },
                trivia: false,
                synthetic: true,
                error: true,
            }),
            GreenEvent::Finish { end: 0 },
            GreenEvent::Finish { end: 0 },
        ];
        let tree =
            Arc::new(build_green_tree("missing", source, &events, GreenLimits::default()).unwrap());
        let session = RedSession::new(tree);
        let child = session.root().child_node_of_kind(missing).unwrap().unwrap();
        assert!(child.is_error().unwrap());
        assert!(child.is_synthetic().unwrap());
        let RedElement::Token(token) = &child.children().unwrap()[0] else {
            panic!("synthetic token")
        };
        assert!(token.token().unwrap().synthetic);
        assert!(token.token().unwrap().error);
    }

    fn full_tree(source: Arc<str>) -> Result<GreenTree, RedError> {
        GreenTree::from_source_and_diagnostics("edit", source, &[], GreenLimits::default()).map_err(
            |_| RedError {
                code: "parse.incremental.full_reparse_failed",
            },
        )
    }

    #[test]
    fn canonical_edit_rejects_utf8_boundary_and_budget_errors_without_mutation() {
        let original: Arc<str> = Arc::from("a😀b\r\n");
        let tree = Arc::new(full_tree(Arc::clone(&original)).unwrap());
        let session = RedSession::new(tree);
        let root = session.root();

        for (edit, code) in [
            (
                CanonicalEdit {
                    range: ByteSpan { start: 2, end: 3 },
                    replacement: "x".into(),
                },
                "parse.incremental.invalid_utf8_boundary",
            ),
            (
                CanonicalEdit {
                    range: ByteSpan { start: 5, end: 4 },
                    replacement: "x".into(),
                },
                "parse.incremental.invalid_edit_range",
            ),
            (
                CanonicalEdit {
                    range: ByteSpan { start: 0, end: 1 },
                    replacement: "long".into(),
                },
                "parse.incremental.replacement_limit",
            ),
        ] {
            let limits = if code == "parse.incremental.replacement_limit" {
                EditLimits {
                    max_replacement_bytes: 1,
                    ..EditLimits::default()
                }
            } else {
                EditLimits::default()
            };
            assert_eq!(
                session
                    .apply_full_reparse(&edit, limits, full_tree)
                    .unwrap_err()
                    .code,
                code
            );
            assert_eq!(session.generation(), 1);
            assert_eq!(session.source().as_ref(), original.as_ref());
            assert_eq!(root.kind().unwrap(), SyntaxKind::ROOT);
        }
    }

    #[test]
    fn canonical_edit_full_reparse_preserves_unicode_and_crlf() {
        let original: Arc<str> = Arc::from("a😀b\r\n");
        let tree = Arc::new(full_tree(Arc::clone(&original)).unwrap());
        let session = RedSession::new(tree);
        let old_root = session.root();
        let outcome = session
            .apply_full_reparse(
                &CanonicalEdit {
                    range: ByteSpan { start: 1, end: 5 },
                    replacement: "日本".into(),
                },
                EditLimits::default(),
                full_tree,
            )
            .unwrap();
        assert_eq!(outcome.generation, 2);
        assert_eq!(outcome.route, ReparseRoute::FullFallback);
        assert_eq!(outcome.fallback_reason, "incremental_not_implemented");
        assert_eq!(outcome.new_range, ByteSpan { start: 1, end: 7 });
        assert_eq!(session.source().as_ref(), "a日本b\r\n");
        assert_eq!(session.root().tree.render_lossless().unwrap(), "a日本b\r\n");
        assert_eq!(
            old_root.kind().unwrap_err().code,
            "parse.incremental.stale_red_node"
        );
    }

    #[test]
    fn full_reparse_oracle_mismatch_preserves_tree_and_generation() {
        let original: Arc<str> = Arc::from("abc");
        let tree = Arc::new(full_tree(Arc::clone(&original)).unwrap());
        let session = RedSession::new(tree);
        let error = session
            .apply_full_reparse(
                &CanonicalEdit {
                    range: ByteSpan { start: 1, end: 2 },
                    replacement: "x".into(),
                },
                EditLimits::default(),
                |_| full_tree(Arc::from("wrong")),
            )
            .unwrap_err();
        assert_eq!(error.code, "parse.incremental.full_reparse_oracle_mismatch");
        assert_eq!(session.generation(), 1);
        assert_eq!(session.source().as_ref(), "abc");
    }

    #[test]
    fn combining_mark_and_crlf_edits_use_classified_fallback_and_match_batch() {
        for (source, edit, expected) in [
            (
                "e\u{301}\r\n",
                CanonicalEdit {
                    range: ByteSpan { start: 0, end: 3 },
                    replacement: "é".into(),
                },
                "é\r\n",
            ),
            (
                "a\r\n",
                CanonicalEdit {
                    range: ByteSpan { start: 2, end: 2 },
                    replacement: "X".into(),
                },
                "a\rX\n",
            ),
        ] {
            let source: Arc<str> = Arc::from(source);
            let session = RedSession::new(Arc::new(full_tree(source).unwrap()));
            let outcome = session
                .apply_full_reparse(&edit, EditLimits::default(), full_tree)
                .unwrap();
            assert_eq!(outcome.route, ReparseRoute::FullFallback);
            assert_eq!(session.source().as_ref(), expected);
            assert_eq!(session.root().tree.render_lossless().unwrap(), expected);
        }
    }

    #[test]
    fn conservative_root_requires_unique_eligible_node_and_falls_back_at_ambiguous_boundaries() {
        let source: Arc<str> = Arc::from("{a}{b}");
        let item = SyntaxKind::named("test", "item");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            GreenEvent::Start {
                kind: item,
                start: 0,
                synthetic: false,
                error: false,
            },
            token(0, 3),
            GreenEvent::Finish { end: 3 },
            GreenEvent::Start {
                kind: item,
                start: 3,
                synthetic: false,
                error: false,
            },
            token(3, 6),
            GreenEvent::Finish { end: 6 },
            GreenEvent::Finish { end: 6 },
        ];
        let tree =
            Arc::new(build_green_tree("root", source, &events, GreenLimits::default()).unwrap());
        let session = RedSession::new(tree);
        let root = session.root();
        let ReparseRootSelection::Selected { kind, range, .. } = root
            .select_reparse_root(&ByteSpan { start: 1, end: 2 }, &[item])
            .unwrap()
        else {
            panic!("item root")
        };
        assert_eq!(kind, item);
        assert_eq!(range, ByteSpan { start: 0, end: 3 });

        assert!(matches!(
            root.select_reparse_root(&ByteSpan { start: 3, end: 3 }, &[item])
                .unwrap(),
            ReparseRootSelection::FullFallback {
                reason: "ambiguous_node_boundary"
            }
        ));
        assert!(matches!(
            root.select_reparse_root(&ByteSpan { start: 1, end: 2 }, &[])
                .unwrap(),
            ReparseRootSelection::FullFallback {
                reason: "unsupported_reparse_root"
            }
        ));
    }

    #[test]
    fn full_oracle_patch_shares_unchanged_green_subtrees() {
        let source: Arc<str> = Arc::from("a\nb\n");
        let old_tree = Arc::new(full_tree(Arc::clone(&source)).unwrap());
        let old_first = match &old_tree.root.children[0] {
            GreenElement::Node(node) => Arc::clone(node),
            _ => panic!("line node"),
        };
        let session = RedSession::new(old_tree);
        let outcome = session
            .apply_full_reparse(
                &CanonicalEdit {
                    range: ByteSpan { start: 2, end: 3 },
                    replacement: "c".into(),
                },
                EditLimits::default(),
                full_tree,
            )
            .unwrap();
        let new_root = session.root();
        let new_first = match &new_root.tree.root.children[0] {
            GreenElement::Node(node) => node,
            _ => panic!("line node"),
        };
        assert!(Arc::ptr_eq(&old_first, new_first));
        assert_eq!(outcome.reused_nodes, 1);
        assert_eq!(outcome.reused_bytes, 2);
        assert_eq!(new_root.tree.render_lossless().unwrap(), "a\nc\n");
        assert_eq!(new_root.generation().unwrap(), 2);
    }

    fn recovery_tree(source: Arc<str>) -> Result<GreenTree, RedError> {
        let missing = SyntaxKind::MISSING;
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: true,
            },
            token(0, source.len()),
            GreenEvent::Start {
                kind: missing,
                start: source.len(),
                synthetic: true,
                error: true,
            },
            GreenEvent::Token(GreenToken {
                kind: missing,
                text: GreenTokenText::Synthetic("}".into()),
                span: ByteSpan {
                    start: source.len(),
                    end: source.len(),
                },
                trivia: false,
                synthetic: true,
                error: true,
            }),
            GreenEvent::Finish { end: source.len() },
            GreenEvent::Finish { end: source.len() },
        ];
        build_green_tree("recovery", source, &events, GreenLimits::default()).map_err(|_| {
            RedError {
                code: "parse.incremental.full_reparse_failed",
            }
        })
    }

    #[test]
    fn editing_regenerates_synthetic_recovery_nodes_from_oracle() {
        let source: Arc<str> = Arc::from("a");
        let old_tree = Arc::new(recovery_tree(Arc::clone(&source)).unwrap());
        let old_missing = match &old_tree.root.children[1] {
            GreenElement::Node(node) => Arc::clone(node),
            _ => panic!("missing node"),
        };
        let session = RedSession::new(old_tree);
        session
            .apply_full_reparse(
                &CanonicalEdit {
                    range: ByteSpan { start: 1, end: 1 },
                    replacement: "b".into(),
                },
                EditLimits::default(),
                recovery_tree,
            )
            .unwrap();
        let new_root = session.root();
        let new_missing = match &new_root.tree.root.children[1] {
            GreenElement::Node(node) => node,
            _ => panic!("missing node"),
        };
        assert!(!Arc::ptr_eq(&old_missing, new_missing));
        assert!(new_missing.synthetic);
        assert!(new_missing.error);
        assert_eq!(new_root.tree.render_lossless().unwrap(), "ab");
    }

    #[test]
    fn seeded_10000_edits_match_full_oracle_and_invalidate_old_generations() {
        let source: Arc<str> = Arc::from("{😀\n");
        let session = RedSession::new(Arc::new(full_tree(source).unwrap()));
        for iteration in 0..10_000 {
            let old_root = session.root();
            let replacement = if iteration % 2 == 0 { "[" } else { "{" };
            let outcome = session
                .apply_full_reparse(
                    &CanonicalEdit {
                        range: ByteSpan { start: 0, end: 1 },
                        replacement: replacement.into(),
                    },
                    EditLimits::default(),
                    full_tree,
                )
                .unwrap();
            assert_eq!(outcome.route, ReparseRoute::FullFallback);
            assert!(session.source().starts_with(replacement));
            assert_eq!(
                session.root().tree.render_lossless().unwrap(),
                session.source().as_ref()
            );
            assert_eq!(
                old_root.kind().unwrap_err().code,
                "parse.incremental.stale_red_node"
            );
        }
        assert_eq!(session.generation(), 10_001);
    }
}
