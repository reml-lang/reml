//! Connects embedded DSLs to the runtime parser.
//!
//! Defines boundary matching, execution modes, and context bridging for
//! parsers in the `combinator` module.

use crate::lsp::LspServer;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::ThreadId;

use super::{CstNode, Input, InputPosition, ParseError, Parser, Span};

/// Context bridge handler for an embedded DSL.
///
/// The caller implements a hook that synchronizes context.
///
/// # Examples
///
/// ```no_run
/// use std::sync::Arc;
/// use reml_runtime::parse::embedded::ContextBridgeHandler;
///
/// let handler: ContextBridgeHandler = Arc::new(|| {
///     // Synchronize the external context.
/// });
/// let _ = handler;
/// ```
///
/// # Notes
///
/// - An `Arc` shares the handler, so several DSLs may refer to it.
/// - The caller's implementation must satisfy `Send + Sync`.
pub type ContextBridgeHandler = Arc<dyn Fn() + Send + Sync>;

/// Specification of an embedded DSL.
///
/// Combines the DSL identifier, boundary tokens, parser, and related settings.
///
/// # Examples
///
/// ```ignore
/// TODO: Add an example that constructs a Parser.
/// ```
///
/// # Notes
///
/// - `EmbeddedDslSpec` owns `parser` and `lsp`.
/// - Use a stable `dsl_id` to identify the embedded DSL.
#[derive(Clone, Debug)]
pub struct EmbeddedDslSpec<T> {
    /// Embedded DSL identifier.
    pub dsl_id: String,
    /// Opening and closing boundary tokens.
    pub boundary: EmbeddedBoundary,
    /// Parser for the embedded DSL.
    pub parser: Parser<T>,
    /// Server configuration for LSP integration.
    pub lsp: Option<LspServer>,
    /// Execution mode of the embedded DSL.
    pub mode: EmbeddedMode,
    /// Context bridge configuration.
    pub context: ContextBridge,
}

/// Opening and closing boundary tokens for an embedded DSL.
///
/// Stores boundary tokens as strings and matches them as input prefixes.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::embedded::EmbeddedBoundary;
///
/// let boundary = EmbeddedBoundary::new("{{", "}}");
/// assert_eq!(boundary.start, "{{");
/// assert_eq!(boundary.end, "}}");
/// ```
///
/// # Notes
///
/// - `EmbeddedBoundary` owns the boundary strings.
/// - Tokens are compared as UTF-8 bytes.
/// - Use distinct strings for asymmetric opening and closing delimiters.
#[derive(Clone, Debug)]
pub struct EmbeddedBoundary {
    /// Opening boundary token.
    pub start: String,
    /// Closing boundary token.
    pub end: String,
}

impl EmbeddedBoundary {
    /// Creates boundaries from the given tokens.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::embedded::EmbeddedBoundary;
    ///
    /// let boundary = EmbeddedBoundary::new("<<", ">>");
    /// assert_eq!(boundary.start, "<<");
    /// assert_eq!(boundary.end, ">>");
    /// ```
    ///
    /// # Notes
    ///
    /// - Stores the supplied values as owned strings.
    pub fn new(start: impl Into<String>, end: impl Into<String>) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
        }
    }

    /// Advances over a matching opening boundary.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{embedded::EmbeddedBoundary, Input};
    ///
    /// let boundary = EmbeddedBoundary::new("{{", "}}");
    /// let input = Input::new("{{value}}");
    /// let rest = boundary.match_start(&input).expect("match failed");
    /// assert_eq!(rest.remaining(), "value}}");
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the input and returns a new, advanced `Input`.
    pub fn match_start(&self, input: &Input) -> Option<Input> {
        if input.remaining().starts_with(self.start.as_str()) {
            Some(input.advance(self.start.len()))
        } else {
            None
        }
    }

    /// Advances over a matching closing boundary.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{embedded::EmbeddedBoundary, Input};
    ///
    /// let boundary = EmbeddedBoundary::new("{{", "}}");
    /// let input = Input::new("}}tail");
    /// let rest = boundary.match_end(&input).expect("match failed");
    /// assert_eq!(rest.remaining(), "tail");
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the input and returns a new, advanced `Input`.
    pub fn match_end(&self, input: &Input) -> Option<Input> {
        if input.remaining().starts_with(self.end.as_str()) {
            Some(input.advance(self.end.len()))
        } else {
            None
        }
    }
}

/// Execution mode for an embedded DSL.
///
/// Controls ordering and exclusivity when several DSLs share a parse session.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::parse::embedded::EmbeddedMode;
///
/// let mode = EmbeddedMode::ParallelSafe;
/// let _ = mode;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbeddedMode {
    /// Can run concurrently with other DSLs.
    ParallelSafe,
    /// Preserves execution order within the same DSL.
    SequentialOnly,
    /// Runs exclusively with respect to other DSLs.
    Exclusive,
}

#[derive(Debug, Default)]
struct EmbeddedExecutionState {
    active_total: usize,
    active_by_thread: HashMap<ThreadId, usize>,
    sequential_owners: HashMap<String, (ThreadId, usize)>,
    exclusive_owner: Option<(ThreadId, usize)>,
}

static EMBEDDED_EXECUTION: OnceLock<(Mutex<EmbeddedExecutionState>, Condvar)> = OnceLock::new();

/// Acquires a guard that enforces the parser execution policy of the `EmbeddedMode`.
pub(crate) fn acquire_embedded_execution(
    dsl_id: &str,
    mode: EmbeddedMode,
) -> EmbeddedExecutionGuard {
    let owner = std::thread::current().id();
    let (lock, changed) = EMBEDDED_EXECUTION.get_or_init(|| {
        (
            Mutex::new(EmbeddedExecutionState::default()),
            Condvar::new(),
        )
    });
    let mut state = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    while !can_enter(&state, dsl_id, mode, owner) {
        state = changed
            .wait(state)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    }

    state.active_total += 1;
    *state.active_by_thread.entry(owner).or_insert(0) += 1;
    match mode {
        EmbeddedMode::ParallelSafe => {}
        EmbeddedMode::SequentialOnly => {
            let entry = state
                .sequential_owners
                .entry(dsl_id.to_string())
                .or_insert((owner, 0));
            entry.1 += 1;
        }
        EmbeddedMode::Exclusive => {
            let entry = state.exclusive_owner.get_or_insert((owner, 0));
            entry.1 += 1;
        }
    }
    EmbeddedExecutionGuard {
        dsl_id: dsl_id.to_string(),
        mode,
        owner,
    }
}

fn can_enter(
    state: &EmbeddedExecutionState,
    dsl_id: &str,
    mode: EmbeddedMode,
    owner: ThreadId,
) -> bool {
    let exclusive_compatible = state
        .exclusive_owner
        .as_ref()
        .is_none_or(|(current, _)| *current == owner);
    match mode {
        EmbeddedMode::ParallelSafe => exclusive_compatible,
        EmbeddedMode::SequentialOnly => {
            exclusive_compatible
                && state
                    .sequential_owners
                    .get(dsl_id)
                    .is_none_or(|(current, _)| *current == owner)
        }
        EmbeddedMode::Exclusive => {
            let owned_active = state.active_by_thread.get(&owner).copied().unwrap_or(0);
            exclusive_compatible && state.active_total == owned_active
        }
    }
}

/// Always releases mode-specific ownership when parser execution ends.
pub(crate) struct EmbeddedExecutionGuard {
    dsl_id: String,
    mode: EmbeddedMode,
    owner: ThreadId,
}

impl Drop for EmbeddedExecutionGuard {
    fn drop(&mut self) {
        let (lock, changed) = EMBEDDED_EXECUTION.get_or_init(|| {
            (
                Mutex::new(EmbeddedExecutionState::default()),
                Condvar::new(),
            )
        });
        let mut state = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        state.active_total = state.active_total.saturating_sub(1);
        decrement_owner(&mut state.active_by_thread, &self.owner);
        match self.mode {
            EmbeddedMode::ParallelSafe => {}
            EmbeddedMode::SequentialOnly => {
                decrement_named_owner(&mut state.sequential_owners, &self.dsl_id, self.owner);
            }
            EmbeddedMode::Exclusive => {
                if let Some((owner, depth)) = state.exclusive_owner.as_mut() {
                    debug_assert_eq!(*owner, self.owner);
                    *depth = depth.saturating_sub(1);
                    if *depth == 0 {
                        state.exclusive_owner = None;
                    }
                }
            }
        }
        changed.notify_all();
    }
}

fn decrement_owner<K>(owners: &mut HashMap<K, usize>, key: &K)
where
    K: Eq + std::hash::Hash,
{
    if let Some(depth) = owners.get_mut(key) {
        *depth = depth.saturating_sub(1);
        if *depth == 0 {
            owners.remove(key);
        }
    }
}

fn decrement_named_owner(
    owners: &mut HashMap<String, (ThreadId, usize)>,
    dsl_id: &str,
    expected_owner: ThreadId,
) {
    if let Some((owner, depth)) = owners.get_mut(dsl_id) {
        debug_assert_eq!(*owner, expected_owner);
        *depth = depth.saturating_sub(1);
        if *depth == 0 {
            owners.remove(dsl_id);
        }
    }
}

/// Context bridge configuration.
///
/// Selects how to pass context to the embedded DSL.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::parse::embedded::{ContextBridge, ContextBridgeHandler};
/// use std::sync::Arc;
///
/// let handler: ContextBridgeHandler = Arc::new(|| {});
/// let bridge = ContextBridge::Custom(handler);
/// let _ = bridge;
/// ```
#[derive(Clone)]
pub enum ContextBridge {
    /// Inherits existing context keys.
    Inherit(Vec<String>),
    /// Runs custom context synchronization.
    Custom(ContextBridgeHandler),
}

/// Parent-child edge between embedded DSLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedGraphEdge {
    /// Parent DSL identifier.
    pub parent_id: String,
    /// Child DSL identifier.
    pub child_id: String,
}

/// Graph of parent and child DSLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedDslGraph {
    /// Root DSL identifier.
    pub root_id: String,
    /// Path from the root to the current DSL.
    pub path: Vec<String>,
    /// Depth from the root.
    pub depth: usize,
    /// Parent-child edges along the path.
    pub edges: Vec<EmbeddedGraphEdge>,
}

impl EmbeddedDslGraph {
    /// Builds the graph from the parent path and current DSL identifier.
    pub fn from_parent_path(parent_path: &[String], dsl_id: &str) -> Self {
        let mut path = parent_path.to_vec();
        path.push(dsl_id.to_string());
        let root_id = path.first().cloned().unwrap_or_else(|| dsl_id.to_string());
        let depth = path.len().saturating_sub(1);
        let edges = path
            .windows(2)
            .map(|pair| EmbeddedGraphEdge {
                parent_id: pair[0].clone(),
                child_id: pair[1].clone(),
            })
            .collect();
        Self {
            root_id,
            path,
            depth,
            edges,
        }
    }
}

impl fmt::Debug for ContextBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inherit(keys) => f.debug_tuple("Inherit").field(keys).finish(),
            Self::Custom(_) => f.write_str("Custom(<handler>)"),
        }
    }
}

/// Parse result from an embedded DSL.
///
/// Provides access to its AST, source position, and diagnostics.
///
/// # Examples
///
/// ```ignore
/// TODO: Add an example that runs an embedded DSL.
/// ```
///
/// # Notes
///
/// - `EmbeddedNode` owns `ast`.
/// - `diagnostics` come from parsing the embedded DSL.
#[derive(Clone, Debug)]
pub struct EmbeddedNode<T> {
    /// Embedded DSL identifier.
    pub dsl_id: String,
    /// Parent DSL identifier.
    pub parent_id: Option<String>,
    /// Parent-child DSL graph.
    pub graph: EmbeddedDslGraph,
    /// Span of the embedded block.
    pub span: Span,
    /// Embedded DSL execution mode.
    pub mode: EmbeddedMode,
    /// Opening and closing boundary tokens.
    pub boundary: EmbeddedBoundary,
    /// AST produced by the embedded DSL.
    pub ast: T,
    /// CST reference when one was produced.
    pub cst: Option<CstNode>,
    /// Diagnostics from the embedded DSL.
    pub diagnostics: Vec<ParseError>,
    /// Whether an LSP route was registered.
    pub has_lsp: bool,
}

/// Combines a base and relative position into a position in the entire input.
pub(crate) fn shift_position(base: InputPosition, relative: InputPosition) -> InputPosition {
    let line_offset = relative.line.saturating_sub(1);
    let line = base.line + line_offset;
    let column = if relative.line <= 1 {
        base.column + relative.column.saturating_sub(1)
    } else {
        relative.column
    };
    InputPosition {
        byte: base.byte + relative.byte,
        line,
        column,
    }
}

#[cfg(test)]
mod execution_mode_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn sequential_only_serializes_the_same_dsl() {
        let first = acquire_embedded_execution("cycle5-sequential", EmbeddedMode::SequentialOnly);
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            attempt_tx.send(()).unwrap();
            let _guard =
                acquire_embedded_execution("cycle5-sequential", EmbeddedMode::SequentialOnly);
            acquired_tx.send(()).unwrap();
        });

        attempt_rx.recv().unwrap();
        assert!(acquired_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(first);
        acquired_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("second same-DSL execution should enter after release");
        worker.join().unwrap();
    }

    #[test]
    fn exclusive_waits_for_parallel_execution() {
        let parallel = acquire_embedded_execution("cycle5-parallel", EmbeddedMode::ParallelSafe);
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            attempt_tx.send(()).unwrap();
            let _guard = acquire_embedded_execution("cycle5-exclusive", EmbeddedMode::Exclusive);
            acquired_tx.send(()).unwrap();
        });

        attempt_rx.recv().unwrap();
        assert!(acquired_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(parallel);
        acquired_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("exclusive execution should enter after parallel release");
        worker.join().unwrap();
    }

    #[test]
    fn parallel_safe_allows_concurrent_execution() {
        let first = acquire_embedded_execution("cycle5-parallel-a", EmbeddedMode::ParallelSafe);
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _guard =
                acquire_embedded_execution("cycle5-parallel-b", EmbeddedMode::ParallelSafe);
            acquired_tx.send(()).unwrap();
        });

        acquired_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("parallel-safe execution should not block");
        drop(first);
        worker.join().unwrap();
    }
}
