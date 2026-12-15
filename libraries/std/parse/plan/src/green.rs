//! Engine-independent immutable, lossless syntax tree.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::lexer::TokenChannel;
use crate::lexer_engine::LexerOutput;
use crate::{ByteSpan, PlanDiagnostic, RecoveryAction};

pub const GREEN_FORMAT_VERSION: u32 = 1;
pub const GREEN_CONTRACT_SCHEMA: &str = "reml.std-parse-green-contract/1";
const GREEN_CONTRACT_JSON: &str = include_str!("../data/green_tree_contract_v1.json");

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct GreenContractManifest {
    pub schema: String,
    pub format_version: u32,
    pub semantics_owner: String,
    pub elements: Vec<String>,
    pub token_text: Vec<String>,
    pub reserved_kinds: BTreeMap<String, u32>,
    pub flags: Vec<String>,
    pub limits: Vec<String>,
    pub handle_failures: Vec<String>,
    pub retention: String,
    pub thread_safety: String,
    pub incremental: String,
}

pub fn green_contract_manifest() -> GreenContractManifest {
    serde_json::from_str(GREEN_CONTRACT_JSON).expect("checked-in green contract must be valid")
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct SyntaxKind(pub u32);

impl SyntaxKind {
    pub const ROOT: Self = Self(0);
    pub const SOURCE: Self = Self(1);
    pub const ERROR: Self = Self(2);
    pub const MISSING: Self = Self(3);

    /// Stable across processes and independent of declaration order.
    pub fn named(namespace: &str, name: &str) -> Self {
        let digest = Sha256::digest(format!("{namespace}\0{name}").as_bytes());
        let mut bytes = [0; 4];
        bytes.copy_from_slice(&digest[..4]);
        Self(u32::from_be_bytes(bytes) | 0x8000_0000)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GreenTokenText {
    Source(ByteSpan),
    Synthetic(String),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GreenToken {
    pub kind: SyntaxKind,
    pub text: GreenTokenText,
    pub span: ByteSpan,
    pub trivia: bool,
    pub synthetic: bool,
    pub error: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum GreenElement {
    Node(Arc<GreenNode>),
    Token(GreenToken),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GreenNode {
    pub kind: SyntaxKind,
    pub span: ByteSpan,
    pub children: Arc<[GreenElement]>,
    pub synthetic: bool,
    pub error: bool,
    pub identity: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GreenTree {
    pub version: u32,
    pub source_id: String,
    pub source: Arc<str>,
    pub root: Arc<GreenNode>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GreenEvent {
    Start {
        kind: SyntaxKind,
        start: usize,
        synthetic: bool,
        error: bool,
    },
    Token(GreenToken),
    Finish {
        end: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GreenLimits {
    pub max_nodes: usize,
    pub max_depth: usize,
    pub max_synthetic_bytes: usize,
}

impl Default for GreenLimits {
    fn default() -> Self {
        Self {
            max_nodes: 1_000_000,
            max_depth: 4_096,
            max_synthetic_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GreenError {
    pub code: &'static str,
    pub event: usize,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct GreenHandle {
    runtime: u64,
    slot: u32,
    generation: u32,
}

#[derive(Clone)]
pub struct GreenArena {
    runtime: u64,
    state: Arc<Mutex<ArenaState>>,
}

#[derive(Default)]
struct ArenaState {
    slots: Vec<ArenaSlot>,
    free: Vec<u32>,
}

#[derive(Default)]
struct ArenaSlot {
    generation: u32,
    tree: Option<Arc<GreenTree>>,
}

static NEXT_RUNTIME_ID: AtomicU64 = AtomicU64::new(1);

impl Default for GreenArena {
    fn default() -> Self {
        Self::new()
    }
}

impl GreenArena {
    pub fn new() -> Self {
        Self {
            runtime: NEXT_RUNTIME_ID.fetch_add(1, Ordering::Relaxed),
            state: Arc::new(Mutex::new(ArenaState::default())),
        }
    }

    pub fn insert(&self, tree: GreenTree) -> GreenHandle {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let slot = if let Some(slot) = state.free.pop() {
            slot
        } else {
            state.slots.push(ArenaSlot::default());
            u32::try_from(state.slots.len() - 1).expect("green arena slot overflow")
        };
        let entry = &mut state.slots[slot as usize];
        entry.tree = Some(Arc::new(tree));
        GreenHandle {
            runtime: self.runtime,
            slot,
            generation: entry.generation,
        }
    }

    pub fn get(&self, handle: GreenHandle) -> Result<Arc<GreenTree>, GreenError> {
        if handle.runtime != self.runtime {
            return Err(GreenError {
                code: "parse.green.cross_runtime_handle",
                event: 0,
            });
        }
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
            .slots
            .get(handle.slot as usize)
            .filter(|slot| slot.generation == handle.generation)
            .and_then(|slot| slot.tree.clone())
            .ok_or(GreenError {
                code: "parse.green.stale_handle",
                event: 0,
            })
    }

    pub fn dispose(&self, handle: GreenHandle) -> Result<(), GreenError> {
        if handle.runtime != self.runtime {
            return Err(GreenError {
                code: "parse.green.cross_runtime_handle",
                event: 0,
            });
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(slot) = state.slots.get_mut(handle.slot as usize) else {
            return Err(GreenError {
                code: "parse.green.stale_handle",
                event: 0,
            });
        };
        if slot.generation != handle.generation || slot.tree.take().is_none() {
            return Err(GreenError {
                code: "parse.green.stale_handle",
                event: 0,
            });
        }
        slot.generation = slot.generation.wrapping_add(1);
        state.free.push(handle.slot);
        Ok(())
    }
}

struct OpenNode {
    kind: SyntaxKind,
    start: usize,
    children: Vec<GreenElement>,
    synthetic: bool,
    error: bool,
}

pub fn build_green_tree(
    source_id: impl Into<String>,
    source: Arc<str>,
    events: &[GreenEvent],
    limits: GreenLimits,
) -> Result<GreenTree, GreenError> {
    let mut stack: Vec<OpenNode> = Vec::new();
    let mut node_count = 0usize;
    let mut synthetic_bytes = 0usize;
    let mut root = None;
    for (event_index, event) in events.iter().enumerate() {
        match event {
            GreenEvent::Start {
                kind,
                start,
                synthetic,
                error,
            } => {
                valid_boundary(&source, *start, event_index)?;
                if stack.len() >= limits.max_depth {
                    return Err(GreenError {
                        code: "parse.green.depth_limit",
                        event: event_index,
                    });
                }
                node_count = node_count.saturating_add(1);
                if node_count > limits.max_nodes {
                    return Err(GreenError {
                        code: "parse.green.node_limit",
                        event: event_index,
                    });
                }
                stack.push(OpenNode {
                    kind: *kind,
                    start: *start,
                    children: Vec::new(),
                    synthetic: *synthetic,
                    error: *error,
                });
            }
            GreenEvent::Token(token) => {
                let Some(parent) = stack.last_mut() else {
                    return Err(GreenError {
                        code: "parse.green.token_without_parent",
                        event: event_index,
                    });
                };
                validate_token(token, &source, event_index)?;
                if let GreenTokenText::Synthetic(text) = &token.text {
                    synthetic_bytes = synthetic_bytes.saturating_add(text.len());
                    if synthetic_bytes > limits.max_synthetic_bytes {
                        return Err(GreenError {
                            code: "parse.green.synthetic_limit",
                            event: event_index,
                        });
                    }
                }
                parent.children.push(GreenElement::Token(token.clone()));
            }
            GreenEvent::Finish { end } => {
                let Some(open) = stack.pop() else {
                    return Err(GreenError {
                        code: "parse.green.unmatched_finish",
                        event: event_index,
                    });
                };
                valid_boundary(&source, *end, event_index)?;
                if *end < open.start {
                    return Err(GreenError {
                        code: "parse.green.invalid_span",
                        event: event_index,
                    });
                }
                let node = Arc::new(finish_node(open, *end));
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(GreenElement::Node(node));
                } else if root.replace(node).is_some() {
                    return Err(GreenError {
                        code: "parse.green.multiple_roots",
                        event: event_index,
                    });
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err(GreenError {
            code: "parse.green.unclosed_node",
            event: events.len(),
        });
    }
    let root = root.ok_or(GreenError {
        code: "parse.green.missing_root",
        event: events.len(),
    })?;
    Ok(GreenTree {
        version: GREEN_FORMAT_VERSION,
        source_id: source_id.into(),
        source,
        root,
        metadata: BTreeMap::from([("incremental".into(), "full-reparse-only".into())]),
    })
}

fn valid_boundary(source: &str, offset: usize, event: usize) -> Result<(), GreenError> {
    if offset <= source.len() && source.is_char_boundary(offset) {
        Ok(())
    } else {
        Err(GreenError {
            code: "parse.green.invalid_span",
            event,
        })
    }
}

fn validate_token(token: &GreenToken, source: &str, event: usize) -> Result<(), GreenError> {
    valid_boundary(source, token.span.start, event)?;
    valid_boundary(source, token.span.end, event)?;
    if token.span.start > token.span.end {
        return Err(GreenError {
            code: "parse.green.invalid_span",
            event,
        });
    }
    match &token.text {
        GreenTokenText::Source(span) if span != &token.span => Err(GreenError {
            code: "parse.green.source_span_mismatch",
            event,
        }),
        GreenTokenText::Source(_) if token.synthetic => Err(GreenError {
            code: "parse.green.synthetic_source_mismatch",
            event,
        }),
        GreenTokenText::Synthetic(_) if !token.synthetic => Err(GreenError {
            code: "parse.green.synthetic_flag_missing",
            event,
        }),
        _ => Ok(()),
    }
}

fn finish_node(open: OpenNode, end: usize) -> GreenNode {
    let span = ByteSpan {
        start: open.start,
        end,
    };
    let children: Arc<[GreenElement]> = open.children.into();
    let mut hasher = Sha256::new();
    hasher.update(GREEN_FORMAT_VERSION.to_be_bytes());
    hasher.update(open.kind.0.to_be_bytes());
    hasher.update(span.start.to_be_bytes());
    hasher.update(span.end.to_be_bytes());
    hasher.update([u8::from(open.synthetic), u8::from(open.error)]);
    for child in children.iter() {
        match child {
            GreenElement::Node(node) => hasher.update(node.identity.as_bytes()),
            GreenElement::Token(token) => {
                hasher.update(token.kind.0.to_be_bytes());
                hasher.update(token.span.start.to_be_bytes());
                hasher.update(token.span.end.to_be_bytes());
                if let GreenTokenText::Synthetic(text) = &token.text {
                    hasher.update(text.as_bytes());
                }
            }
        }
    }
    GreenNode {
        kind: open.kind,
        span,
        children,
        synthetic: open.synthetic,
        error: open.error,
        identity: format!("sha256:{:x}", hasher.finalize()),
    }
}

impl GreenTree {
    pub fn render_lossless(&self) -> Result<String, GreenError> {
        let mut output = String::new();
        render_node(&self.root, &self.source, &mut output)?;
        Ok(output)
    }

    pub fn from_source_and_diagnostics(
        source_id: impl Into<String>,
        source: Arc<str>,
        diagnostics: &[PlanDiagnostic],
        limits: GreenLimits,
    ) -> Result<Self, GreenError> {
        let mut events = vec![GreenEvent::Start {
            kind: SyntaxKind::ROOT,
            start: 0,
            synthetic: false,
            error: !diagnostics.is_empty(),
        }];
        let mut offset = 0_usize;
        for segment in source.split_inclusive('\n') {
            let end = offset + segment.len();
            let complete_line = segment.ends_with('\n');
            if complete_line {
                events.push(GreenEvent::Start {
                    kind: SyntaxKind::named("std.parse.cst", "line"),
                    start: offset,
                    synthetic: false,
                    error: false,
                });
            }
            events.push(GreenEvent::Token(GreenToken {
                kind: SyntaxKind::SOURCE,
                text: GreenTokenText::Source(ByteSpan { start: offset, end }),
                span: ByteSpan { start: offset, end },
                trivia: false,
                synthetic: false,
                error: false,
            }));
            if complete_line {
                events.push(GreenEvent::Finish { end });
            }
            offset = end;
        }
        for diagnostic in diagnostics {
            let Some(action) = &diagnostic.action else {
                continue;
            };
            let text = match action {
                RecoveryAction::Insert { token } => token.clone(),
                RecoveryAction::Default { value } => format!("{value:?}"),
                RecoveryAction::Delete { .. } | RecoveryAction::Skip { .. } => continue,
            };
            events.push(GreenEvent::Token(GreenToken {
                kind: SyntaxKind::MISSING,
                text: GreenTokenText::Synthetic(text),
                span: diagnostic
                    .primary_span
                    .clone()
                    .unwrap_or(ByteSpan { start: 0, end: 0 }),
                trivia: false,
                synthetic: true,
                error: true,
            }));
        }
        events.push(GreenEvent::Finish { end: source.len() });
        build_green_tree(source_id, source, &events, limits)
    }

    pub fn from_lexer_output(
        output: &LexerOutput,
        limits: GreenLimits,
    ) -> Result<Self, GreenError> {
        let source: Arc<str> = Arc::from(output.source());
        let diagnostics = crate::lexical_diagnostics(output);
        let mut events = vec![GreenEvent::Start {
            kind: SyntaxKind::ROOT,
            start: 0,
            synthetic: false,
            error: !diagnostics.is_empty(),
        }];
        let mut cursor = 0usize;
        for token in output.tokens.iter() {
            let span = ByteSpan {
                start: token.source_span().start.byte,
                end: token.source_span().end.byte,
            };
            if cursor < span.start {
                events.push(source_token(
                    SyntaxKind::named("lexer", "unclassified"),
                    cursor,
                    span.start,
                    true,
                    false,
                ));
            }
            let name = token.rule().unwrap_or("invalid");
            events.push(source_token(
                SyntaxKind::named("lexer", name),
                span.start,
                span.end,
                !matches!(token.channel(), TokenChannel::Main),
                token.token_kind().is_none(),
            ));
            cursor = cursor.max(span.end);
        }
        if cursor < source.len() {
            events.push(source_token(
                SyntaxKind::named("lexer", "unclassified"),
                cursor,
                source.len(),
                true,
                !output.complete,
            ));
        }
        events.push(GreenEvent::Finish { end: source.len() });
        build_green_tree(output.source_id.clone(), source, &events, limits)
    }
}

fn source_token(
    kind: SyntaxKind,
    start: usize,
    end: usize,
    trivia: bool,
    error: bool,
) -> GreenEvent {
    GreenEvent::Token(GreenToken {
        kind,
        text: GreenTokenText::Source(ByteSpan { start, end }),
        span: ByteSpan { start, end },
        trivia,
        synthetic: false,
        error,
    })
}

fn render_node(node: &GreenNode, source: &str, output: &mut String) -> Result<(), GreenError> {
    for child in node.children.iter() {
        match child {
            GreenElement::Node(node) => render_node(node, source, output)?,
            GreenElement::Token(token) => match &token.text {
                GreenTokenText::Source(span) => {
                    output.push_str(source.get(span.start..span.end).ok_or(GreenError {
                        code: "parse.green.stale_source",
                        event: 0,
                    })?)
                }
                // Synthetic tokens are represented for tooling, but not part of original bytes.
                GreenTokenText::Synthetic(_) => {}
            },
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn token(kind: SyntaxKind, start: usize, end: usize, trivia: bool, error: bool) -> GreenEvent {
        GreenEvent::Token(GreenToken {
            kind,
            text: GreenTokenText::Source(ByteSpan { start, end }),
            span: ByteSpan { start, end },
            trivia,
            synthetic: false,
            error,
        })
    }

    #[test]
    fn lossless_tree_preserves_trivia_invalid_source_and_synthetic_nodes() {
        let source: Arc<str> = Arc::from("a /*x*/ ?");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: true,
            },
            token(SyntaxKind::named("test", "ident"), 0, 1, false, false),
            token(SyntaxKind::named("test", "trivia"), 1, 8, true, false),
            token(SyntaxKind::ERROR, 8, 9, false, true),
            GreenEvent::Token(GreenToken {
                kind: SyntaxKind::MISSING,
                text: GreenTokenText::Synthetic(";".into()),
                span: ByteSpan { start: 9, end: 9 },
                trivia: false,
                synthetic: true,
                error: true,
            }),
            GreenEvent::Finish { end: 9 },
        ];
        let tree =
            build_green_tree("test", source.clone(), &events, GreenLimits::default()).unwrap();
        assert_eq!(tree.render_lossless().unwrap(), source.as_ref());
        assert_eq!(tree.root.children.len(), 4);
        assert_eq!(tree.metadata["incremental"], "full-reparse-only");
    }

    #[test]
    fn green_identity_is_deterministic_and_distinguishes_kinds() {
        let source: Arc<str> = Arc::from("x");
        let make = |kind| {
            vec![
                GreenEvent::Start {
                    kind,
                    start: 0,
                    synthetic: false,
                    error: false,
                },
                token(SyntaxKind::SOURCE, 0, 1, false, false),
                GreenEvent::Finish { end: 1 },
            ]
        };
        let first = build_green_tree(
            "x",
            source.clone(),
            &make(SyntaxKind::ROOT),
            GreenLimits::default(),
        )
        .unwrap();
        let same = build_green_tree(
            "x",
            source.clone(),
            &make(SyntaxKind::ROOT),
            GreenLimits::default(),
        )
        .unwrap();
        let other = build_green_tree(
            "x",
            source,
            &make(SyntaxKind::named("test", "other")),
            GreenLimits::default(),
        )
        .unwrap();
        assert_eq!(first.root.identity, same.root.identity);
        assert_ne!(first.root.identity, other.root.identity);
    }

    #[test]
    fn green_builder_rejects_malformed_events_and_resource_limit_violations() {
        let source: Arc<str> = Arc::from("é");
        let invalid = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            token(SyntaxKind::SOURCE, 0, 1, false, false),
            GreenEvent::Finish { end: 2 },
        ];
        assert_eq!(
            build_green_tree("x", source.clone(), &invalid, GreenLimits::default())
                .unwrap_err()
                .code,
            "parse.green.invalid_span"
        );
        let nested = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            GreenEvent::Start {
                kind: SyntaxKind::SOURCE,
                start: 0,
                synthetic: false,
                error: false,
            },
        ];
        assert_eq!(
            build_green_tree(
                "x",
                source,
                &nested,
                GreenLimits {
                    max_depth: 1,
                    ..GreenLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.green.depth_limit"
        );
    }

    #[test]
    fn arena_rejects_stale_double_disposed_and_foreign_handles_and_supports_thread_sharing() {
        let source: Arc<str> = Arc::from("x");
        let events = vec![
            GreenEvent::Start {
                kind: SyntaxKind::ROOT,
                start: 0,
                synthetic: false,
                error: false,
            },
            token(SyntaxKind::SOURCE, 0, 1, false, false),
            GreenEvent::Finish { end: 1 },
        ];
        let tree = build_green_tree("x", source, &events, GreenLimits::default()).unwrap();
        let arena = GreenArena::new();
        let other = GreenArena::new();
        let handle = arena.insert(tree);
        let cloned = arena.clone();
        assert_eq!(
            std::thread::spawn(move || cloned.get(handle).unwrap().render_lossless().unwrap())
                .join()
                .unwrap(),
            "x"
        );
        assert_eq!(
            other.get(handle).unwrap_err().code,
            "parse.green.cross_runtime_handle"
        );
        arena.dispose(handle).unwrap();
        assert_eq!(
            arena.get(handle).unwrap_err().code,
            "parse.green.stale_handle"
        );
        assert_eq!(
            arena.dispose(handle).unwrap_err().code,
            "parse.green.stale_handle"
        );
    }

    #[test]
    fn green_machine_contract_matches_rust_representation() {
        let contract = green_contract_manifest();
        assert_eq!(contract.schema, GREEN_CONTRACT_SCHEMA);
        assert_eq!(contract.format_version, GREEN_FORMAT_VERSION);
        assert_eq!(contract.reserved_kinds["root"], SyntaxKind::ROOT.0);
        assert_eq!(contract.reserved_kinds["source"], SyntaxKind::SOURCE.0);
        assert_eq!(contract.reserved_kinds["error"], SyntaxKind::ERROR.0);
        assert_eq!(contract.reserved_kinds["missing"], SyntaxKind::MISSING.0);
        assert_eq!(contract.elements, ["node", "token"]);
        assert_eq!(contract.token_text, ["source", "synthetic"]);
        assert_eq!(
            contract.limits,
            ["max_nodes", "max_depth", "max_synthetic_bytes"]
        );
        assert_eq!(contract.incremental, "full_reparse_only");
    }

    proptest! {
        #[test]
        fn formatter_and_parse_print_parse_roundtrip_arbitrary_unicode(source in ".{0,4096}") {
            let source: Arc<str> = Arc::from(source);
            let first = GreenTree::from_source_and_diagnostics("property", source.clone(), &[], GreenLimits::default()).unwrap();
            let rendered = first.render_lossless().unwrap();
            prop_assert_eq!(rendered.as_bytes(), source.as_bytes());
            let second = GreenTree::from_source_and_diagnostics("property", Arc::from(rendered), &[], GreenLimits::default()).unwrap();
            prop_assert_eq!(&first.root.identity, &second.root.identity);
            prop_assert_eq!(serde_json::to_vec(&first).unwrap(), serde_json::to_vec(&second).unwrap());
        }
    }
}
