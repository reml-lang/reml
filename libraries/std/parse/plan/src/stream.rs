//! Engine-independent lifecycle for `std.parse.stream`.
//!
//! The canonical G9 implementation manages input chunk ownership, terminal states,
//! `NeedMore`, cancellation, and the retained window. On finish it calls the parent
//! module's evaluator so chunk boundaries do not affect parser semantics.

use super::{
    execute_input, ByteSpan, CallbackHost, DiagnosticCause, DiagnosticSeverity, ExecutionInput,
    ExecutionLimits, ExecutionMetrics, ParserPlan, PlanDiagnostic, PlanEnvelope, PlanNode,
    PlanStatus, PlanValue, VerifyLimits, REPORT_SCHEMA,
};
use crate::lexer::SourcePosition;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub const STREAM_CONTRACT_SCHEMA: &str = "reml.std-parse-stream/1";
const STREAM_CONTRACT_JSON: &str = include_str!("../data/stream_contract_v1.json");
pub const STREAM_V2_CONTRACT_SCHEMA: &str = "reml.std-parse-stream/2";
const STREAM_V2_CONTRACT_JSON: &str = include_str!("../data/stream_contract_v2.json");
pub const DEFAULT_RETAINED_BYTES: usize = 8 * 1024 * 1024;
pub const HARD_MAX_RETAINED_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_CHUNK_BYTES: usize = 64 * 1024;
pub const STREAM_V2_WINDOW_OVERHEAD_BYTES: usize = 64 * 1024;
pub const STREAM_V2_MAX_DIAGNOSTIC_EXCERPT_BYTES: usize = 64 * 1024;
pub const STREAM_V2_MAX_EXCERPT_BYTES: usize = 256;
pub const STREAM_V2_DEFAULT_MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024 * 1024;

pub fn unsupported_stream_v2_plan(ascii_whitespace_only: Option<bool>) -> StreamV2Outcome {
    let message = match ascii_whitespace_only {
        Some(true) => {
            "parser plan is not streamable under the configured window (lex: ascii-compat)"
        }
        Some(false) => "parser plan is not streamable under the configured window (lex: unicode)",
        None => "parser plan is not streamable under the configured window",
    };
    let mut result = stream_failure_envelope(
        "parse.stream.v2.unsupported_plan",
        DiagnosticCause::Contract,
        0,
    );
    result.diagnostics[0].message = Some(message.into());
    StreamV2Outcome::Failed {
        result,
        metrics: StreamV2Metrics::default(),
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamContractManifest {
    pub schema: String,
    pub semantics_owner: String,
    pub lifecycle: Vec<String>,
    pub outcomes: Vec<String>,
    pub terminal_reuse: String,
    pub chunk_ownership: String,
    pub utf8_policy: String,
    pub limits: Vec<String>,
    pub default_retained_bytes: usize,
    pub hard_max_retained_bytes: usize,
    pub cancel_max_steps: u16,
}

pub fn stream_contract_manifest() -> Result<StreamContractManifest, serde_json::Error> {
    serde_json::from_str(STREAM_CONTRACT_JSON)
}

pub fn validate_stream_contract_manifest(manifest: &StreamContractManifest) -> Result<(), String> {
    if manifest.schema != STREAM_CONTRACT_SCHEMA
        || manifest.semantics_owner != "libraries/std/parse/plan/src/stream.rs"
        || manifest.lifecycle != ["open", "finished", "cancelled", "failed"]
        || manifest.outcomes != ["need_more", "complete", "cancelled", "failed"]
        || manifest.terminal_reuse != "reject"
        || manifest.chunk_ownership != "copied_on_feed"
        || manifest.utf8_policy != "validate_on_finish"
        || manifest.limits
            != [
                "retained_bytes",
                "chunk_bytes",
                "backtrack_bytes",
                "token_bytes",
                "diagnostics",
            ]
        || manifest.default_retained_bytes != DEFAULT_RETAINED_BYTES
        || manifest.hard_max_retained_bytes != HARD_MAX_RETAINED_BYTES
        || manifest.cancel_max_steps != 1
    {
        return Err("parse.stream.contract_drift".into());
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamV2ContractManifest {
    pub schema: String,
    pub semantics_owner: String,
    pub rollout: String,
    pub lifecycle: Vec<String>,
    pub outcomes: Vec<String>,
    pub offset_unit: String,
    pub absolute_offset_type: String,
    pub watermarks: Vec<String>,
    pub reclaim_roots: Vec<String>,
    pub chunk_ownership: String,
    pub borrowed_view_policy: String,
    pub excerpt_states: Vec<String>,
    pub default_window_bytes: usize,
    pub window_overhead_bytes: usize,
    pub default_pending_chunk_bytes: usize,
    pub max_diagnostic_excerpt_bytes: usize,
    pub max_excerpt_bytes: usize,
    pub default_max_total_bytes: u64,
    pub cancel_max_steps: u16,
    pub baseline_api: String,
    pub unsupported_plan_policy: String,
}

pub fn stream_v2_contract_manifest() -> Result<StreamV2ContractManifest, serde_json::Error> {
    serde_json::from_str(STREAM_V2_CONTRACT_JSON)
}

pub fn validate_stream_v2_contract_manifest(
    manifest: &StreamV2ContractManifest,
) -> Result<(), String> {
    if manifest.schema != STREAM_V2_CONTRACT_SCHEMA
        || manifest.semantics_owner != "libraries/std/parse/plan/src/stream.rs"
        || manifest.rollout != "opt_in"
        || manifest.lifecycle != ["open", "finished", "cancelled", "failed"]
        || manifest.outcomes
            != [
                "need_more",
                "complete",
                "backpressure",
                "cancelled",
                "failed",
            ]
        || manifest.offset_unit != "source_byte"
        || manifest.absolute_offset_type != "u64"
        || manifest.watermarks != ["commit", "reclaim"]
        || manifest.reclaim_roots
            != [
                "checkpoint",
                "incomplete_token",
                "diagnostic",
                "continuation",
                "token_or_cst_borrow",
                "rest",
            ]
        || manifest.chunk_ownership != "copied_on_accept"
        || manifest.borrowed_view_policy != "generation_guarded_experimental"
        || manifest.excerpt_states != ["available", "snapshot", "unavailable"]
        || manifest.default_window_bytes != DEFAULT_RETAINED_BYTES
        || manifest.window_overhead_bytes != STREAM_V2_WINDOW_OVERHEAD_BYTES
        || manifest.default_pending_chunk_bytes != DEFAULT_CHUNK_BYTES
        || manifest.max_diagnostic_excerpt_bytes != STREAM_V2_MAX_DIAGNOSTIC_EXCERPT_BYTES
        || manifest.max_excerpt_bytes != STREAM_V2_MAX_EXCERPT_BYTES
        || manifest.default_max_total_bytes != STREAM_V2_DEFAULT_MAX_TOTAL_BYTES
        || manifest.cancel_max_steps != 1
        || manifest.baseline_api != "stream_session_retained"
        || manifest.unsupported_plan_policy != "reject_on_open"
    {
        return Err("parse.stream.v2.contract_drift".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamingConfig {
    pub max_retained_bytes: usize,
    pub max_chunk_bytes: usize,
    pub max_backtrack_bytes: usize,
    pub max_token_bytes: usize,
    pub max_diagnostics: usize,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            max_retained_bytes: DEFAULT_RETAINED_BYTES,
            max_chunk_bytes: DEFAULT_CHUNK_BYTES,
            max_backtrack_bytes: DEFAULT_RETAINED_BYTES,
            max_token_bytes: DEFAULT_RETAINED_BYTES,
            max_diagnostics: 1_024,
        }
    }
}

impl StreamingConfig {
    /// Internal settings that let the batch path use the same lifecycle without an extra copy.
    pub(crate) fn for_complete_input(input_len: usize) -> Self {
        let retained = input_len.clamp(1, HARD_MAX_RETAINED_BYTES);
        Self {
            max_retained_bytes: retained,
            max_chunk_bytes: retained,
            max_backtrack_bytes: retained,
            max_token_bytes: retained,
            max_diagnostics: 1_024,
        }
    }

    pub fn validate(&self) -> Result<(), StreamError> {
        if self.max_retained_bytes == 0
            || self.max_retained_bytes > HARD_MAX_RETAINED_BYTES
            || self.max_chunk_bytes == 0
            || self.max_chunk_bytes > self.max_retained_bytes
            || self.max_backtrack_bytes == 0
            || self.max_backtrack_bytes > self.max_retained_bytes
            || self.max_token_bytes == 0
            || self.max_token_bytes > self.max_retained_bytes
            || self.max_diagnostics == 0
        {
            return Err(StreamError::InvalidConfig);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamState {
    Open,
    Finished,
    Cancelled,
    Failed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DemandHint {
    More,
    Finish,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamInputKind {
    Text,
    Bytes,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamMetrics {
    pub feed_count: u64,
    pub empty_feed_count: u64,
    pub received_bytes: usize,
    pub peak_retained_bytes: usize,
    pub allocated_capacity_bytes: usize,
    pub cancel_observation_steps: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StreamOutcome {
    NeedMore {
        demand: DemandHint,
        retained_bytes: usize,
        remaining_capacity: usize,
    },
    Complete {
        result: PlanEnvelope,
        metrics: StreamMetrics,
    },
    Cancelled {
        metrics: StreamMetrics,
    },
    Failed {
        result: PlanEnvelope,
        metrics: StreamMetrics,
    },
}

impl StreamOutcome {
    pub fn into_envelope(self) -> PlanEnvelope {
        match self {
            Self::Complete { result, .. } | Self::Failed { result, .. } => result,
            Self::NeedMore { .. } => {
                stream_failure_envelope("parse.stream.incomplete", DiagnosticCause::Contract, 0)
            }
            Self::Cancelled { .. } => {
                stream_failure_envelope("parse.stream.cancelled", DiagnosticCause::Contract, 0)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    InvalidConfig,
    AllocationFailed,
    TerminalState(StreamState),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Streamability {
    Streamable {
        required_window_bytes: usize,
        early_completion: bool,
    },
    Bounded {
        required_window_bytes: usize,
        early_completion: bool,
    },
    Unsupported {
        reason: String,
    },
}

impl Streamability {
    pub fn required_window_bytes(&self) -> Option<usize> {
        match self {
            Self::Streamable {
                required_window_bytes,
                ..
            }
            | Self::Bounded {
                required_window_bytes,
                ..
            } => Some(*required_window_bytes),
            Self::Unsupported { .. } => None,
        }
    }
}

pub fn analyze_streamability(plan: &ParserPlan) -> Streamability {
    if let Some((item, _, _)) = repeat_discard_eof_strategy(plan) {
        return Streamability::Streamable {
            required_window_bytes: item.width().max(1),
            early_completion: false,
        };
    }
    match plan.nodes.get(plan.root.0 as usize) {
        Some(PlanNode::Literal { text }) => Streamability::Streamable {
            required_window_bytes: text.len().max(1),
            early_completion: true,
        },
        Some(PlanNode::TakeBytes { length }) => Streamability::Streamable {
            required_window_bytes: (*length as usize).max(1),
            early_completion: true,
        },
        Some(_) => bounded_plan_shape(plan, ExecutionLimits::default().max_recovery_scan)
            .map(|shape| Streamability::Bounded {
                required_window_bytes: shape.terminal_bytes.max(1),
                early_completion: !shape.requires_eof,
            })
            .unwrap_or_else(|| Streamability::Unsupported {
                reason: "parse.stream.v2.unsupported_plan_node".into(),
            }),
        None => Streamability::Unsupported {
            reason: "parse.stream.v2.invalid_root".into(),
        },
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamV2Config {
    pub window_bytes: usize,
    pub max_pending_chunk_bytes: usize,
    pub max_diagnostic_excerpt_bytes: usize,
    pub max_total_bytes: u64,
}

impl Default for StreamV2Config {
    fn default() -> Self {
        Self {
            window_bytes: DEFAULT_RETAINED_BYTES,
            max_pending_chunk_bytes: DEFAULT_CHUNK_BYTES,
            max_diagnostic_excerpt_bytes: STREAM_V2_MAX_DIAGNOSTIC_EXCERPT_BYTES,
            max_total_bytes: STREAM_V2_DEFAULT_MAX_TOTAL_BYTES,
        }
    }
}

impl StreamV2Config {
    pub fn validate(&self) -> Result<(), StreamError> {
        if self.window_bytes == 0
            || self.window_bytes > HARD_MAX_RETAINED_BYTES
            || self.max_pending_chunk_bytes == 0
            || self.max_pending_chunk_bytes > self.window_bytes
            || self.max_diagnostic_excerpt_bytes > STREAM_V2_MAX_DIAGNOSTIC_EXCERPT_BYTES
            || self.max_total_bytes == 0
        {
            return Err(StreamError::InvalidConfig);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamV2Metrics {
    pub received_bytes: u64,
    pub consumed_bytes: u64,
    pub buffer_start: u64,
    pub retained_bytes: usize,
    pub peak_retained_bytes: usize,
    pub commit_watermark: u64,
    pub reclaim_watermark: u64,
    pub reclaimed_bytes: u64,
    pub reclaim_count: u64,
    pub feed_count: u64,
    pub empty_feed_count: u64,
    pub backpressure_count: u64,
    pub resume_count: u64,
    pub early_complete: bool,
    pub rest_bytes: usize,
    pub cancel_observation_steps: u16,
    /// 完了時のテキスト座標。保持バッファを解放する前に確定する。
    #[serde(skip)]
    pub text_end: Option<SourcePosition>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StreamV2Outcome {
    NeedMore {
        metrics: StreamV2Metrics,
    },
    Complete {
        result: PlanEnvelope,
        rest: Vec<u8>,
        metrics: StreamV2Metrics,
    },
    Backpressure {
        accepted_bytes: usize,
        maximum_chunk_bytes: usize,
        metrics: StreamV2Metrics,
    },
    Cancelled {
        metrics: StreamV2Metrics,
    },
    Failed {
        result: PlanEnvelope,
        metrics: StreamV2Metrics,
    },
}

#[derive(Clone, Debug)]
enum StreamV2Strategy {
    TextLiteral(Vec<u8>),
    TakeBytes(usize),
    RepeatDiscardEof {
        item: StreamV2FixedItem,
        min: u32,
        max: Option<u32>,
        count: u64,
    },
    BoundedPlan(BoundedPlanShape),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct BoundedPlanShape {
    input_kind: StreamInputKind,
    decision_bytes: usize,
    terminal_bytes: usize,
    requires_eof: bool,
}

#[derive(Clone, Copy, Debug)]
struct PartialBoundedShape {
    input_kind: Option<StreamInputKind>,
    decision_bytes: usize,
    terminal_bytes: usize,
    requires_eof: bool,
}

impl PartialBoundedShape {
    fn leaf(input_kind: StreamInputKind, width: usize) -> Self {
        Self {
            input_kind: Some(input_kind),
            decision_bytes: width,
            terminal_bytes: width,
            requires_eof: false,
        }
    }

    fn zero_width(requires_eof: bool) -> Self {
        Self {
            input_kind: None,
            decision_bytes: 0,
            terminal_bytes: 0,
            requires_eof,
        }
    }
}

fn merge_input_kind(
    left: Option<StreamInputKind>,
    right: Option<StreamInputKind>,
) -> Option<Option<StreamInputKind>> {
    match (left, right) {
        (Some(left), Some(right)) if left != right => None,
        (Some(kind), _) | (_, Some(kind)) => Some(Some(kind)),
        (None, None) => Some(None),
    }
}

fn checked_shape_add(
    left: PartialBoundedShape,
    right: PartialBoundedShape,
) -> Option<PartialBoundedShape> {
    Some(PartialBoundedShape {
        input_kind: merge_input_kind(left.input_kind, right.input_kind)?,
        decision_bytes: left.decision_bytes.checked_add(right.decision_bytes)?,
        terminal_bytes: left.terminal_bytes.checked_add(right.terminal_bytes)?,
        requires_eof: left.requires_eof || right.requires_eof,
    })
}

fn bounded_node_shape(
    plan: &ParserPlan,
    node: super::NodeId,
    recovery_scan_limit: usize,
    depth: usize,
) -> Option<PartialBoundedShape> {
    if depth > 256 {
        return None;
    }
    let child = |node| bounded_node_shape(plan, node, recovery_scan_limit, depth + 1);
    match plan.nodes.get(node.0 as usize)? {
        PlanNode::Literal { text } => {
            Some(PartialBoundedShape::leaf(StreamInputKind::Text, text.len()))
        }
        PlanNode::TakeText { bytes } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Text,
            *bytes as usize,
        )),
        PlanNode::LineEnding => Some(PartialBoundedShape::leaf(StreamInputKind::Text, 2)),
        PlanNode::TakeBytes { length } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            *length as usize,
        )),
        PlanNode::ByteAny | PlanNode::ByteLiteral { .. } | PlanNode::ByteRange { .. } => {
            Some(PartialBoundedShape::leaf(StreamInputKind::Bytes, 1))
        }
        PlanNode::Unsigned { width, .. }
        | PlanNode::Signed { width, .. }
        | PlanNode::UnsignedWide { width, .. } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            usize::from(*width),
        )),
        PlanNode::BitFields { widths, .. } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            widths
                .iter()
                .map(|width| usize::from(*width))
                .sum::<usize>()
                .div_ceil(8),
        )),
        PlanNode::BitPattern { width, .. } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            usize::from(*width).div_ceil(8),
        )),
        PlanNode::Varint { max_bytes, .. } | PlanNode::ZigZag { max_bytes } => Some(
            PartialBoundedShape::leaf(StreamInputKind::Bytes, usize::from(*max_bytes)),
        ),
        PlanNode::Magic { bytes } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            bytes.len(),
        )),
        PlanNode::Crc32 { payload_length, .. } => Some(PartialBoundedShape::leaf(
            StreamInputKind::Bytes,
            (*payload_length as usize).checked_add(4)?,
        )),
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => checked_shape_add(child(*left)?, child(*right)?),
        PlanNode::Choice { alternatives } if !alternatives.is_empty() => {
            let mut kind = None;
            let mut decision_bytes = 0usize;
            let mut terminal_bytes = 0usize;
            let mut requires_eof = false;
            for alternative in alternatives {
                let shape = child(*alternative)?;
                kind = merge_input_kind(kind, shape.input_kind)?;
                decision_bytes = decision_bytes.max(shape.decision_bytes);
                terminal_bytes = terminal_bytes.max(shape.terminal_bytes);
                requires_eof |= shape.requires_eof;
            }
            Some(PartialBoundedShape {
                input_kind: kind,
                decision_bytes,
                terminal_bytes,
                requires_eof,
            })
        }
        PlanNode::Attempt { child: inner }
        | PlanNode::Cut { child: inner }
        | PlanNode::Label { child: inner, .. }
        | PlanNode::Context { child: inner, .. } => child(*inner),
        PlanNode::RecoverDefault {
            child: recovered,
            until,
            strategy,
            ..
        } => {
            let recovered = child(*recovered)?;
            let until = child(*until)?;
            let input_kind = merge_input_kind(recovered.input_kind, until.input_kind)?;
            let (decision_bytes, terminal_bytes) = match strategy {
                super::RecoveryStrategy::Insert { .. } => {
                    (recovered.decision_bytes, recovered.terminal_bytes)
                }
                super::RecoveryStrategy::Delete => {
                    let unit = 1usize;
                    (
                        recovered.decision_bytes.max(unit),
                        recovered.terminal_bytes.max(unit),
                    )
                }
                super::RecoveryStrategy::SkipUntil => {
                    let terminal = recovered
                        .terminal_bytes
                        .checked_add(recovery_scan_limit)?
                        .checked_add(until.terminal_bytes)?
                        .checked_add(1)?;
                    (recovered.decision_bytes, terminal)
                }
                super::RecoveryStrategy::Delimiter { open, close } => {
                    let delimiter = open.len().max(close.len());
                    let terminal = recovered
                        .terminal_bytes
                        .checked_add(recovery_scan_limit)?
                        .checked_add(delimiter)?
                        .checked_add(1)?;
                    (recovered.decision_bytes, terminal)
                }
            };
            Some(PartialBoundedShape {
                input_kind,
                decision_bytes,
                terminal_bytes,
                requires_eof: recovered.requires_eof || until.requires_eof,
            })
        }
        PlanNode::RecoverBlock {
            child: recovered,
            open,
            close,
            ..
        } => {
            let recovered = child(*recovered)?;
            let open = child(*open)?;
            let close = child(*close)?;
            let input_kind = merge_input_kind(
                merge_input_kind(recovered.input_kind, open.input_kind)?,
                close.input_kind,
            )?;
            let delimiter = open.terminal_bytes.max(close.terminal_bytes);
            Some(PartialBoundedShape {
                input_kind,
                decision_bytes: recovered.decision_bytes,
                terminal_bytes: recovered
                    .terminal_bytes
                    .checked_add(recovery_scan_limit)?
                    .checked_add(delimiter)?
                    .checked_add(1)?,
                requires_eof: recovered.requires_eof || open.requires_eof || close.requires_eof,
            })
        }
        PlanNode::Value { .. }
        | PlanNode::Constant { .. }
        | PlanNode::Position
        | PlanNode::Commit => Some(PartialBoundedShape::zero_width(false)),
        PlanNode::Eof => Some(PartialBoundedShape::zero_width(true)),
        _ => None,
    }
}

fn bounded_plan_shape(plan: &ParserPlan, recovery_scan_limit: usize) -> Option<BoundedPlanShape> {
    let shape = bounded_node_shape(plan, plan.root, recovery_scan_limit, 0)?;
    Some(BoundedPlanShape {
        input_kind: shape.input_kind.unwrap_or(StreamInputKind::Text),
        decision_bytes: shape.decision_bytes,
        terminal_bytes: shape.terminal_bytes.max(shape.decision_bytes),
        requires_eof: shape.requires_eof,
    })
}

#[derive(Clone, Debug)]
enum StreamV2FixedItem {
    TextLiteral(Vec<u8>),
    TakeBytes(usize),
}

impl StreamV2FixedItem {
    fn width(&self) -> usize {
        match self {
            Self::TextLiteral(bytes) => bytes.len(),
            Self::TakeBytes(length) => *length,
        }
    }

    fn matches(&self, bytes: &[u8]) -> bool {
        match self {
            Self::TextLiteral(expected) => bytes == expected,
            Self::TakeBytes(_) => true,
        }
    }
}

impl StreamV2Strategy {
    fn completion_len(&self) -> usize {
        match self {
            Self::TextLiteral(bytes) => bytes.len(),
            Self::TakeBytes(length) => *length,
            Self::RepeatDiscardEof { .. } => usize::MAX,
            Self::BoundedPlan(shape) => shape.decision_bytes,
        }
    }
}

fn repeat_discard_eof_strategy(plan: &ParserPlan) -> Option<(StreamV2FixedItem, u32, Option<u32>)> {
    let PlanNode::SkipRight { left, right } = plan.nodes.get(plan.root.0 as usize)? else {
        return None;
    };
    if !matches!(plan.nodes.get(right.0 as usize), Some(PlanNode::Eof)) {
        return None;
    }
    let PlanNode::Repeat {
        child,
        min,
        max,
        discard: true,
    } = plan.nodes.get(left.0 as usize)?
    else {
        return None;
    };
    let item = match plan.nodes.get(child.0 as usize)? {
        PlanNode::Literal { text } if !text.is_empty() => {
            StreamV2FixedItem::TextLiteral(text.as_bytes().to_vec())
        }
        PlanNode::TakeBytes { length } if *length != 0 => {
            StreamV2FixedItem::TakeBytes(*length as usize)
        }
        _ => return None,
    };
    Some((item, *min, *max))
}

pub struct StreamV2Session<'a> {
    plan: Cow<'a, ParserPlan>,
    verify_limits: Cow<'a, VerifyLimits>,
    execution_limits: Cow<'a, ExecutionLimits>,
    config: StreamV2Config,
    strategy: StreamV2Strategy,
    bytes: Vec<u8>,
    diagnostic_snapshot: Vec<u8>,
    diagnostic_snapshot_start: u64,
    evaluation_steps: u64,
    state: StreamState,
    metrics: StreamV2Metrics,
}

impl<'a> StreamV2Session<'a> {
    pub fn new(
        plan: &'a ParserPlan,
        verify_limits: &'a VerifyLimits,
        execution_limits: &'a ExecutionLimits,
        config: StreamV2Config,
    ) -> Result<Self, StreamError> {
        Self::with_parts(
            Cow::Borrowed(plan),
            Cow::Borrowed(verify_limits),
            Cow::Borrowed(execution_limits),
            config,
        )
    }

    pub fn new_owned(
        plan: ParserPlan,
        verify_limits: VerifyLimits,
        execution_limits: ExecutionLimits,
        config: StreamV2Config,
    ) -> Result<StreamV2Session<'static>, StreamError> {
        StreamV2Session::<'static>::with_parts(
            Cow::Owned(plan),
            Cow::Owned(verify_limits),
            Cow::Owned(execution_limits),
            config,
        )
    }

    fn with_parts(
        plan: Cow<'a, ParserPlan>,
        verify_limits: Cow<'a, VerifyLimits>,
        execution_limits: Cow<'a, ExecutionLimits>,
        config: StreamV2Config,
    ) -> Result<Self, StreamError> {
        config.validate()?;
        let (strategy, required_window) =
            if let Some((item, min, max)) = repeat_discard_eof_strategy(plan.as_ref()) {
                let required_window = item.width().max(1);
                (
                    StreamV2Strategy::RepeatDiscardEof {
                        item,
                        min,
                        max,
                        count: 0,
                    },
                    required_window,
                )
            } else {
                match plan.nodes.get(plan.root.0 as usize) {
                    Some(PlanNode::Literal { text }) => (
                        StreamV2Strategy::TextLiteral(text.as_bytes().to_vec()),
                        text.len().max(1),
                    ),
                    Some(PlanNode::TakeBytes { length }) => (
                        StreamV2Strategy::TakeBytes(*length as usize),
                        (*length as usize).max(1),
                    ),
                    Some(_) => {
                        let shape =
                            bounded_plan_shape(plan.as_ref(), execution_limits.max_recovery_scan)
                                .ok_or(StreamError::InvalidConfig)?;
                        let required_window = shape.terminal_bytes.max(1);
                        (StreamV2Strategy::BoundedPlan(shape), required_window)
                    }
                    None => return Err(StreamError::InvalidConfig),
                }
            };
        if required_window > config.window_bytes {
            return Err(StreamError::InvalidConfig);
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(required_window.min(config.max_pending_chunk_bytes))
            .map_err(|_| StreamError::AllocationFailed)?;
        Ok(Self {
            plan,
            verify_limits,
            execution_limits,
            config,
            strategy,
            bytes,
            diagnostic_snapshot: Vec::new(),
            diagnostic_snapshot_start: 0,
            evaluation_steps: 0,
            state: StreamState::Open,
            metrics: StreamV2Metrics::default(),
        })
    }

    pub fn state(&self) -> StreamState {
        self.state
    }

    pub fn metrics(&self) -> &StreamV2Metrics {
        &self.metrics
    }

    pub fn feed<H: CallbackHost>(
        &mut self,
        chunk: &[u8],
        host: &mut H,
    ) -> Result<StreamV2Outcome, StreamError> {
        self.require_open()?;
        self.metrics.feed_count = self.metrics.feed_count.saturating_add(1);
        if chunk.is_empty() {
            self.metrics.empty_feed_count = self.metrics.empty_feed_count.saturating_add(1);
        }
        if chunk.len() > self.config.max_pending_chunk_bytes {
            self.metrics.backpressure_count = self.metrics.backpressure_count.saturating_add(1);
            return Ok(StreamV2Outcome::Backpressure {
                accepted_bytes: 0,
                maximum_chunk_bytes: self.config.max_pending_chunk_bytes,
                metrics: self.metrics.clone(),
            });
        }
        if self
            .metrics
            .received_bytes
            .saturating_add(chunk.len() as u64)
            > self.config.max_total_bytes
        {
            self.state = StreamState::Failed;
            return Ok(StreamV2Outcome::Failed {
                result: stream_failure_envelope(
                    "parse.stream.total_input_exceeded",
                    DiagnosticCause::Resource,
                    self.metrics.received_bytes as usize,
                ),
                metrics: self.metrics.clone(),
            });
        }

        let next_len = self.bytes.len().saturating_add(chunk.len());
        if next_len
            > self
                .config
                .window_bytes
                .saturating_add(STREAM_V2_WINDOW_OVERHEAD_BYTES)
        {
            self.state = StreamState::Failed;
            return Ok(StreamV2Outcome::Failed {
                result: stream_failure_envelope(
                    "parse.stream.reclaim_blocked",
                    DiagnosticCause::Resource,
                    self.metrics.received_bytes as usize,
                ),
                metrics: self.metrics.clone(),
            });
        }

        self.bytes.extend_from_slice(chunk);
        self.metrics.received_bytes = self
            .metrics
            .received_bytes
            .saturating_add(chunk.len() as u64);
        self.metrics.retained_bytes = self.bytes.len();
        self.metrics.peak_retained_bytes = self.metrics.peak_retained_bytes.max(self.bytes.len());
        self.metrics.resume_count = self.metrics.resume_count.saturating_add(1);

        if let StreamV2Strategy::RepeatDiscardEof {
            item, max, count, ..
        } = &mut self.strategy
        {
            let width = item.width();
            while self.bytes.len() >= width && max.is_none_or(|limit| *count < u64::from(limit)) {
                if *count >= self.execution_limits.max_repeat_items as u64 {
                    self.state = StreamState::Failed;
                    return Ok(StreamV2Outcome::Failed {
                        result: stream_failure_envelope(
                            "parse.resource.repeat_limit",
                            DiagnosticCause::Resource,
                            self.metrics.buffer_start as usize,
                        ),
                        metrics: self.metrics.clone(),
                    });
                }
                if !item.matches(&self.bytes[..width]) {
                    self.state = StreamState::Failed;
                    let mut result = stream_failure_envelope(
                        "parse.stream.record_mismatch",
                        DiagnosticCause::Syntactic,
                        self.metrics.buffer_start as usize,
                    );
                    attach_stream_v2_excerpts(
                        &mut result,
                        &self.bytes,
                        self.metrics.buffer_start,
                        &self.diagnostic_snapshot,
                        self.diagnostic_snapshot_start,
                        self.config.max_diagnostic_excerpt_bytes,
                    );
                    return Ok(StreamV2Outcome::Failed {
                        result,
                        metrics: self.metrics.clone(),
                    });
                }
                if self.config.max_diagnostic_excerpt_bytes != 0 {
                    self.diagnostic_snapshot
                        .extend_from_slice(&self.bytes[..width]);
                    let excess = self
                        .diagnostic_snapshot
                        .len()
                        .saturating_sub(self.config.max_diagnostic_excerpt_bytes);
                    if excess != 0 {
                        self.diagnostic_snapshot.drain(..excess);
                    }
                }
                self.bytes.drain(..width);
                *count = count.saturating_add(1);
                let reclaimed = width as u64;
                self.metrics.consumed_bytes = self.metrics.consumed_bytes.saturating_add(reclaimed);
                self.metrics.commit_watermark = self.metrics.consumed_bytes;
                self.metrics.reclaim_watermark = self.metrics.consumed_bytes;
                self.metrics.reclaimed_bytes =
                    self.metrics.reclaimed_bytes.saturating_add(reclaimed);
                self.metrics.reclaim_count = self.metrics.reclaim_count.saturating_add(1);
                self.metrics.buffer_start = self.metrics.reclaim_watermark;
                self.diagnostic_snapshot_start = self
                    .metrics
                    .buffer_start
                    .saturating_sub(self.diagnostic_snapshot.len() as u64);
            }
            self.metrics.retained_bytes = self.bytes.len();
            if max.is_some_and(|limit| *count >= u64::from(limit)) && !self.bytes.is_empty() {
                self.state = StreamState::Failed;
                return Ok(StreamV2Outcome::Failed {
                    result: stream_failure_envelope(
                        "parse.stream.maximum_repeat_exceeded",
                        DiagnosticCause::Resource,
                        self.metrics.buffer_start as usize,
                    ),
                    metrics: self.metrics.clone(),
                });
            }
            return Ok(StreamV2Outcome::NeedMore {
                metrics: self.metrics.clone(),
            });
        }

        if matches!(self.strategy, StreamV2Strategy::BoundedPlan(_)) {
            return self.evaluate_bounded_plan(host, false);
        }

        if let StreamV2Strategy::TextLiteral(expected) = &self.strategy {
            let shared = self.bytes.len().min(expected.len());
            if self.bytes[..shared] != expected[..shared] {
                self.state = StreamState::Failed;
                let mut result = match std::str::from_utf8(&self.bytes) {
                    Ok(input) => execute_input(
                        self.plan.as_ref(),
                        ExecutionInput::Text(input),
                        self.verify_limits.as_ref(),
                        self.execution_limits.as_ref(),
                        host,
                    ),
                    Err(error) => stream_failure_envelope(
                        "parse.stream.invalid_utf8",
                        DiagnosticCause::Lexical,
                        error.valid_up_to(),
                    ),
                };
                attach_stream_v2_excerpts(
                    &mut result,
                    &self.bytes,
                    self.metrics.buffer_start,
                    &self.diagnostic_snapshot,
                    self.diagnostic_snapshot_start,
                    self.config.max_diagnostic_excerpt_bytes,
                );
                return Ok(StreamV2Outcome::Failed {
                    result,
                    metrics: self.metrics.clone(),
                });
            }
        }

        let completion_len = self.strategy.completion_len();
        if self.bytes.len() < completion_len {
            return Ok(StreamV2Outcome::NeedMore {
                metrics: self.metrics.clone(),
            });
        }

        let rest = self.bytes.split_off(completion_len);
        let mut result = match self.strategy {
            StreamV2Strategy::TextLiteral(_) => {
                let input =
                    std::str::from_utf8(&self.bytes).map_err(|_| StreamError::InvalidConfig)?;
                self.metrics.text_end = Some(SourcePosition::at(input, completion_len));
                execute_input(
                    self.plan.as_ref(),
                    ExecutionInput::Text(input),
                    self.verify_limits.as_ref(),
                    self.execution_limits.as_ref(),
                    host,
                )
            }
            StreamV2Strategy::TakeBytes(_) => execute_input(
                self.plan.as_ref(),
                ExecutionInput::Bytes(&self.bytes),
                self.verify_limits.as_ref(),
                self.execution_limits.as_ref(),
                host,
            ),
            StreamV2Strategy::RepeatDiscardEof { .. } => unreachable!("handled above"),
            StreamV2Strategy::BoundedPlan(_) => unreachable!("handled above"),
        };
        attach_stream_v2_excerpts(
            &mut result,
            &self.bytes,
            self.metrics.buffer_start,
            &self.diagnostic_snapshot,
            self.diagnostic_snapshot_start,
            self.config.max_diagnostic_excerpt_bytes,
        );
        self.state = StreamState::Finished;
        self.metrics.consumed_bytes = completion_len as u64;
        self.metrics.commit_watermark = completion_len as u64;
        self.metrics.reclaim_watermark = completion_len as u64;
        self.metrics.reclaimed_bytes = completion_len as u64;
        self.metrics.reclaim_count = u64::from(completion_len != 0);
        self.metrics.buffer_start = completion_len as u64;
        self.metrics.retained_bytes = 0;
        self.metrics.early_complete = true;
        self.metrics.rest_bytes = rest.len();
        self.bytes.clear();
        Ok(StreamV2Outcome::Complete {
            result,
            rest,
            metrics: self.metrics.clone(),
        })
    }

    fn evaluate_bounded_plan<H: CallbackHost>(
        &mut self,
        host: &mut H,
        finishing: bool,
    ) -> Result<StreamV2Outcome, StreamError> {
        let shape = match &self.strategy {
            StreamV2Strategy::BoundedPlan(shape) => *shape,
            _ => unreachable!("bounded strategy required"),
        };
        if !finishing
            && (self.bytes.len() < shape.decision_bytes
                || (shape.requires_eof && self.bytes.len() <= shape.terminal_bytes))
        {
            return Ok(StreamV2Outcome::NeedMore {
                metrics: self.metrics.clone(),
            });
        }

        let mut result = match shape.input_kind {
            StreamInputKind::Text => match std::str::from_utf8(&self.bytes) {
                Ok(input) => execute_input(
                    self.plan.as_ref(),
                    ExecutionInput::Text(input),
                    self.verify_limits.as_ref(),
                    self.execution_limits.as_ref(),
                    host,
                ),
                Err(error) if !finishing && error.error_len().is_none() => {
                    return Ok(StreamV2Outcome::NeedMore {
                        metrics: self.metrics.clone(),
                    });
                }
                Err(error) => stream_failure_envelope(
                    "parse.stream.invalid_utf8",
                    DiagnosticCause::Lexical,
                    error.valid_up_to(),
                ),
            },
            StreamInputKind::Bytes => execute_input(
                self.plan.as_ref(),
                ExecutionInput::Bytes(&self.bytes),
                self.verify_limits.as_ref(),
                self.execution_limits.as_ref(),
                host,
            ),
        };
        self.evaluation_steps = self.evaluation_steps.saturating_add(result.metrics.steps);
        if self.evaluation_steps > self.execution_limits.max_steps {
            result = stream_failure_envelope(
                "parse.resource.step_limit",
                DiagnosticCause::Resource,
                usize::try_from(
                    self.metrics
                        .buffer_start
                        .saturating_add(result.offset as u64),
                )
                .unwrap_or(usize::MAX),
            );
        }

        if matches!(result.status, PlanStatus::Success | PlanStatus::Recovered) {
            let completion_len = result.offset;
            if completion_len > self.bytes.len() {
                self.state = StreamState::Failed;
                return Ok(StreamV2Outcome::Failed {
                    result: stream_failure_envelope(
                        "parse.stream.bound_contract_violated",
                        DiagnosticCause::Contract,
                        self.metrics.received_bytes as usize,
                    ),
                    metrics: self.metrics.clone(),
                });
            }
            attach_stream_v2_excerpts(
                &mut result,
                &self.bytes,
                self.metrics.buffer_start,
                &self.diagnostic_snapshot,
                self.diagnostic_snapshot_start,
                self.config.max_diagnostic_excerpt_bytes,
            );
            if shape.input_kind == StreamInputKind::Text {
                if let Ok(input) = std::str::from_utf8(&self.bytes) {
                    self.metrics.text_end = Some(SourcePosition::at(input, completion_len));
                }
            }
            let rest = self.bytes.split_off(completion_len);
            self.state = StreamState::Finished;
            let absolute = self
                .metrics
                .buffer_start
                .saturating_add(completion_len as u64);
            self.metrics.consumed_bytes = absolute;
            self.metrics.commit_watermark = absolute;
            self.metrics.reclaim_watermark = absolute;
            self.metrics.reclaimed_bytes = self
                .metrics
                .reclaimed_bytes
                .saturating_add(completion_len as u64);
            self.metrics.reclaim_count = self
                .metrics
                .reclaim_count
                .saturating_add(u64::from(completion_len != 0));
            self.metrics.buffer_start = absolute;
            self.metrics.retained_bytes = 0;
            self.metrics.early_complete = !finishing;
            self.metrics.rest_bytes = rest.len();
            self.bytes.clear();
            return Ok(StreamV2Outcome::Complete {
                result,
                rest,
                metrics: self.metrics.clone(),
            });
        }

        let terminal_failure = finishing
            || self.bytes.len() >= shape.terminal_bytes
            || matches!(
                result.status,
                PlanStatus::VerificationFailure
                    | PlanStatus::ResourceLimit
                    | PlanStatus::CallbackFailure
            );
        if !terminal_failure {
            return Ok(StreamV2Outcome::NeedMore {
                metrics: self.metrics.clone(),
            });
        }
        attach_stream_v2_excerpts(
            &mut result,
            &self.bytes,
            self.metrics.buffer_start,
            &self.diagnostic_snapshot,
            self.diagnostic_snapshot_start,
            self.config.max_diagnostic_excerpt_bytes,
        );
        self.state = StreamState::Failed;
        Ok(StreamV2Outcome::Failed {
            result,
            metrics: self.metrics.clone(),
        })
    }

    pub fn finish<H: CallbackHost>(
        &mut self,
        host: &mut H,
    ) -> Result<StreamV2Outcome, StreamError> {
        self.require_open()?;
        if matches!(self.strategy, StreamV2Strategy::BoundedPlan(_)) {
            return self.evaluate_bounded_plan(host, true);
        }
        self.state = StreamState::Finished;
        let mut result = match &self.strategy {
            StreamV2Strategy::TextLiteral(_) => match std::str::from_utf8(&self.bytes) {
                Ok(input) => execute_input(
                    self.plan.as_ref(),
                    ExecutionInput::Text(input),
                    self.verify_limits.as_ref(),
                    self.execution_limits.as_ref(),
                    host,
                ),
                Err(error) => {
                    self.state = StreamState::Failed;
                    let mut result = stream_failure_envelope(
                        "parse.stream.invalid_utf8",
                        DiagnosticCause::Lexical,
                        error.valid_up_to(),
                    );
                    attach_stream_v2_excerpts(
                        &mut result,
                        &self.bytes,
                        self.metrics.buffer_start,
                        &self.diagnostic_snapshot,
                        self.diagnostic_snapshot_start,
                        self.config.max_diagnostic_excerpt_bytes,
                    );
                    return Ok(StreamV2Outcome::Failed {
                        result,
                        metrics: self.metrics.clone(),
                    });
                }
            },
            StreamV2Strategy::TakeBytes(_) => execute_input(
                self.plan.as_ref(),
                ExecutionInput::Bytes(&self.bytes),
                self.verify_limits.as_ref(),
                self.execution_limits.as_ref(),
                host,
            ),
            StreamV2Strategy::RepeatDiscardEof { min, count, .. } => {
                if !self.bytes.is_empty() {
                    self.state = StreamState::Failed;
                    let mut result = stream_failure_envelope(
                        "parse.stream.incomplete_record",
                        DiagnosticCause::Syntactic,
                        self.metrics.received_bytes as usize,
                    );
                    attach_stream_v2_excerpts(
                        &mut result,
                        &self.bytes,
                        self.metrics.buffer_start,
                        &self.diagnostic_snapshot,
                        self.diagnostic_snapshot_start,
                        self.config.max_diagnostic_excerpt_bytes,
                    );
                    return Ok(StreamV2Outcome::Failed {
                        result,
                        metrics: self.metrics.clone(),
                    });
                }
                if *count < u64::from(*min) {
                    self.state = StreamState::Failed;
                    let mut result = stream_failure_envelope(
                        "parse.stream.minimum_repeat_not_met",
                        DiagnosticCause::Syntactic,
                        self.metrics.received_bytes as usize,
                    );
                    attach_stream_v2_excerpts(
                        &mut result,
                        &self.bytes,
                        self.metrics.buffer_start,
                        &self.diagnostic_snapshot,
                        self.diagnostic_snapshot_start,
                        self.config.max_diagnostic_excerpt_bytes,
                    );
                    return Ok(StreamV2Outcome::Failed {
                        result,
                        metrics: self.metrics.clone(),
                    });
                }
                stream_success_envelope(
                    PlanValue::Unit,
                    self.metrics.received_bytes as usize,
                    *count,
                )
            }
            StreamV2Strategy::BoundedPlan(_) => unreachable!("handled above"),
        };
        attach_stream_v2_excerpts(
            &mut result,
            &self.bytes,
            self.metrics.buffer_start,
            &self.diagnostic_snapshot,
            self.diagnostic_snapshot_start,
            self.config.max_diagnostic_excerpt_bytes,
        );
        if matches!(
            result.status,
            crate::PlanStatus::Success | crate::PlanStatus::Recovered
        ) {
            Ok(StreamV2Outcome::Complete {
                result,
                rest: Vec::new(),
                metrics: self.metrics.clone(),
            })
        } else {
            self.state = StreamState::Failed;
            Ok(StreamV2Outcome::Failed {
                result,
                metrics: self.metrics.clone(),
            })
        }
    }

    pub fn feeder_error(&mut self) -> Result<StreamV2Outcome, StreamError> {
        self.require_open()?;
        self.state = StreamState::Failed;
        let mut result = stream_failure_envelope(
            "parse.stream.feeder_error",
            DiagnosticCause::Contract,
            self.metrics.received_bytes as usize,
        );
        attach_stream_v2_excerpts(
            &mut result,
            &self.bytes,
            self.metrics.buffer_start,
            &self.diagnostic_snapshot,
            self.diagnostic_snapshot_start,
            self.config.max_diagnostic_excerpt_bytes,
        );
        self.bytes.clear();
        self.diagnostic_snapshot.clear();
        self.metrics.retained_bytes = 0;
        Ok(StreamV2Outcome::Failed {
            result,
            metrics: self.metrics.clone(),
        })
    }

    pub fn cancel(&mut self) -> Result<StreamV2Outcome, StreamError> {
        self.require_open()?;
        self.state = StreamState::Cancelled;
        self.bytes.clear();
        self.diagnostic_snapshot.clear();
        self.metrics.retained_bytes = 0;
        self.metrics.cancel_observation_steps = 1;
        Ok(StreamV2Outcome::Cancelled {
            metrics: self.metrics.clone(),
        })
    }

    fn require_open(&self) -> Result<(), StreamError> {
        if self.state == StreamState::Open {
            Ok(())
        } else {
            Err(StreamError::TerminalState(self.state))
        }
    }
}

fn attach_stream_v2_excerpts(
    result: &mut PlanEnvelope,
    retained: &[u8],
    retained_start: u64,
    snapshot: &[u8],
    snapshot_start: u64,
    maximum_total_bytes: usize,
) {
    let retained_end = retained_start.saturating_add(retained.len() as u64);
    let snapshot_end = snapshot_start.saturating_add(snapshot.len() as u64);
    let mut remaining = maximum_total_bytes;
    for diagnostic in &mut result.diagnostics {
        let span = diagnostic.primary_span.clone().unwrap_or(ByteSpan {
            start: result.offset,
            end: result.offset,
        });
        let start = span.start as u64;
        let end = span.end.max(span.start) as u64;
        let source = if start >= retained_start
            && end <= retained_end
            && (end > start || !retained.is_empty())
        {
            Some(("available", retained, retained_start))
        } else if start >= snapshot_start
            && end <= snapshot_end
            && (end > start || !snapshot.is_empty())
        {
            Some(("snapshot", snapshot, snapshot_start))
        } else {
            None
        };
        let excerpt = if remaining == 0 {
            serde_json::json!({
                "state": "unavailable",
                "reason": "budget_exhausted"
            })
        } else if let Some((state, bytes, base)) = source {
            let local_start = usize::try_from(start.saturating_sub(base))
                .unwrap_or(bytes.len())
                .min(bytes.len());
            let local_end = usize::try_from(end.saturating_sub(base))
                .unwrap_or(bytes.len())
                .min(bytes.len());
            let (copy_start, requested_end) = if local_end == local_start {
                if local_start < bytes.len() {
                    (local_start, local_start.saturating_add(1))
                } else {
                    (local_start.saturating_sub(1), local_start)
                }
            } else {
                (local_start, local_end.max(local_start))
            };
            let copy_end = requested_end
                .min(copy_start.saturating_add(STREAM_V2_MAX_EXCERPT_BYTES))
                .min(copy_start.saturating_add(remaining));
            let excerpt_bytes = &bytes[copy_start..copy_end];
            remaining = remaining.saturating_sub(excerpt_bytes.len());
            let hex = excerpt_bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            serde_json::json!({
                "state": state,
                "encoding": "hex",
                "bytes": hex,
                "source_span": {
                    "start": base.saturating_add(copy_start as u64),
                    "end": base.saturating_add(copy_end as u64)
                }
            })
        } else {
            serde_json::json!({
                "state": "unavailable",
                "reason": "source_not_retained"
            })
        };
        diagnostic
            .extensions
            .insert("stream_excerpt".into(), excerpt);
    }
}

pub struct StreamSession<'a> {
    plan: Cow<'a, ParserPlan>,
    verify_limits: Cow<'a, VerifyLimits>,
    execution_limits: Cow<'a, ExecutionLimits>,
    config: StreamingConfig,
    bytes: Cow<'a, [u8]>,
    state: StreamState,
    input_kind: StreamInputKind,
    metrics: StreamMetrics,
}

impl<'a> StreamSession<'a> {
    pub fn new(
        plan: &'a ParserPlan,
        verify_limits: &'a VerifyLimits,
        execution_limits: &'a ExecutionLimits,
        config: StreamingConfig,
    ) -> Result<Self, StreamError> {
        config.validate()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(config.max_retained_bytes)
            .map_err(|_| StreamError::AllocationFailed)?;
        Ok(Self::with_bytes(
            Cow::Borrowed(plan),
            Cow::Borrowed(verify_limits),
            Cow::Borrowed(execution_limits),
            config,
            Cow::Owned(bytes),
            StreamInputKind::Text,
        ))
    }

    pub fn new_bytes(
        plan: &'a ParserPlan,
        verify_limits: &'a VerifyLimits,
        execution_limits: &'a ExecutionLimits,
        config: StreamingConfig,
    ) -> Result<Self, StreamError> {
        let mut session = Self::new(plan, verify_limits, execution_limits, config)?;
        session.input_kind = StreamInputKind::Bytes;
        Ok(session)
    }

    pub fn new_owned(
        plan: ParserPlan,
        verify_limits: VerifyLimits,
        execution_limits: ExecutionLimits,
        config: StreamingConfig,
    ) -> Result<StreamSession<'static>, StreamError> {
        config.validate()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(config.max_retained_bytes)
            .map_err(|_| StreamError::AllocationFailed)?;
        Ok(StreamSession::with_bytes(
            Cow::Owned(plan),
            Cow::Owned(verify_limits),
            Cow::Owned(execution_limits),
            config,
            Cow::Owned(bytes),
            StreamInputKind::Text,
        ))
    }

    pub fn new_owned_bytes(
        plan: ParserPlan,
        verify_limits: VerifyLimits,
        execution_limits: ExecutionLimits,
        config: StreamingConfig,
    ) -> Result<StreamSession<'static>, StreamError> {
        let mut session = Self::new_owned(plan, verify_limits, execution_limits, config)?;
        session.input_kind = StreamInputKind::Bytes;
        Ok(session)
    }

    pub(crate) fn from_complete_text(
        plan: &'a ParserPlan,
        input: &'a str,
        verify_limits: &'a VerifyLimits,
        execution_limits: &'a ExecutionLimits,
        config: StreamingConfig,
    ) -> Self {
        Self::with_bytes(
            Cow::Borrowed(plan),
            Cow::Borrowed(verify_limits),
            Cow::Borrowed(execution_limits),
            config,
            Cow::Borrowed(input.as_bytes()),
            StreamInputKind::Text,
        )
    }

    pub(crate) fn from_complete_bytes(
        plan: &'a ParserPlan,
        input: &'a [u8],
        verify_limits: &'a VerifyLimits,
        execution_limits: &'a ExecutionLimits,
        config: StreamingConfig,
    ) -> Self {
        Self::with_bytes(
            Cow::Borrowed(plan),
            Cow::Borrowed(verify_limits),
            Cow::Borrowed(execution_limits),
            config,
            Cow::Borrowed(input),
            StreamInputKind::Bytes,
        )
    }

    fn with_bytes(
        plan: Cow<'a, ParserPlan>,
        verify_limits: Cow<'a, VerifyLimits>,
        execution_limits: Cow<'a, ExecutionLimits>,
        config: StreamingConfig,
        bytes: Cow<'a, [u8]>,
        input_kind: StreamInputKind,
    ) -> Self {
        let len = bytes.len();
        let allocated_capacity_bytes = match &bytes {
            Cow::Borrowed(_) => 0,
            Cow::Owned(bytes) => bytes.capacity(),
        };
        Self {
            plan,
            verify_limits,
            execution_limits,
            config,
            bytes,
            state: StreamState::Open,
            input_kind,
            metrics: StreamMetrics {
                feed_count: 0,
                empty_feed_count: 0,
                received_bytes: len,
                peak_retained_bytes: len,
                allocated_capacity_bytes,
                cancel_observation_steps: 0,
            },
        }
    }

    pub fn state(&self) -> StreamState {
        self.state
    }

    pub fn metrics(&self) -> &StreamMetrics {
        &self.metrics
    }

    pub fn retained_input(&self) -> &[u8] {
        self.bytes.as_ref()
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Result<StreamOutcome, StreamError> {
        self.require_open()?;
        self.metrics.feed_count = self.metrics.feed_count.saturating_add(1);
        if chunk.is_empty() {
            self.metrics.empty_feed_count = self.metrics.empty_feed_count.saturating_add(1);
        }
        if chunk.len() > self.config.max_chunk_bytes
            || self.bytes.len().saturating_add(chunk.len()) > self.config.max_retained_bytes
        {
            self.state = StreamState::Failed;
            return Ok(StreamOutcome::Failed {
                result: stream_failure_envelope(
                    "parse.stream.retained_window_exceeded",
                    DiagnosticCause::Resource,
                    self.bytes.len(),
                ),
                metrics: self.metrics.clone(),
            });
        }
        self.bytes.to_mut().extend_from_slice(chunk);
        self.metrics.allocated_capacity_bytes = self.bytes.to_mut().capacity();
        self.metrics.received_bytes = self.metrics.received_bytes.saturating_add(chunk.len());
        self.metrics.peak_retained_bytes = self.metrics.peak_retained_bytes.max(self.bytes.len());
        Ok(StreamOutcome::NeedMore {
            demand: DemandHint::More,
            retained_bytes: self.bytes.len(),
            remaining_capacity: self
                .config
                .max_retained_bytes
                .saturating_sub(self.bytes.len()),
        })
    }

    pub fn finish<H: CallbackHost>(&mut self, host: &mut H) -> Result<StreamOutcome, StreamError> {
        self.require_open()?;
        self.state = StreamState::Finished;
        let result = match self.input_kind {
            StreamInputKind::Text => {
                let input = match std::str::from_utf8(self.bytes.as_ref()) {
                    Ok(input) => input,
                    Err(error) => {
                        self.state = StreamState::Failed;
                        return Ok(StreamOutcome::Failed {
                            result: stream_failure_envelope(
                                "parse.stream.invalid_utf8",
                                DiagnosticCause::Lexical,
                                error.valid_up_to(),
                            ),
                            metrics: self.metrics.clone(),
                        });
                    }
                };
                execute_input(
                    self.plan.as_ref(),
                    ExecutionInput::Text(input),
                    self.verify_limits.as_ref(),
                    self.execution_limits.as_ref(),
                    host,
                )
            }
            StreamInputKind::Bytes => execute_input(
                self.plan.as_ref(),
                ExecutionInput::Bytes(self.bytes.as_ref()),
                self.verify_limits.as_ref(),
                self.execution_limits.as_ref(),
                host,
            ),
        };
        let metrics = self.metrics.clone();
        if matches!(result.status, PlanStatus::Success | PlanStatus::Recovered) {
            Ok(StreamOutcome::Complete { result, metrics })
        } else {
            self.state = StreamState::Failed;
            Ok(StreamOutcome::Failed { result, metrics })
        }
    }

    pub fn cancel(&mut self) -> Result<StreamOutcome, StreamError> {
        self.require_open()?;
        self.state = StreamState::Cancelled;
        self.bytes.to_mut().clear();
        self.metrics.cancel_observation_steps = 1;
        Ok(StreamOutcome::Cancelled {
            metrics: self.metrics.clone(),
        })
    }

    fn require_open(&self) -> Result<(), StreamError> {
        if self.state == StreamState::Open {
            Ok(())
        } else {
            Err(StreamError::TerminalState(self.state))
        }
    }
}

fn stream_success_envelope(
    value: PlanValue,
    offset: usize,
    repeat_item_count: u64,
) -> PlanEnvelope {
    PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status: PlanStatus::Success,
        value: Some(value),
        offset,
        consumed: offset != 0,
        committed: false,
        recovered: false,
        execution_started: true,
        diagnostics: Vec::new(),
        metrics: ExecutionMetrics {
            repeat_item_count,
            ..ExecutionMetrics::default()
        },
    }
}

fn stream_failure_envelope(code: &str, cause: DiagnosticCause, offset: usize) -> PlanEnvelope {
    PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status: if cause == DiagnosticCause::Resource {
            PlanStatus::ResourceLimit
        } else {
            PlanStatus::Failure
        },
        value: None,
        offset,
        consumed: false,
        committed: false,
        recovered: false,
        execution_started: false,
        diagnostics: vec![PlanDiagnostic {
            code: std::borrow::Cow::Owned(code.to_owned()),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause,
            unexpected: None,
            expected: Default::default(),
            context: Default::default(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: offset,
                end: offset,
            }),
            action: None,
            stage: Some("stream".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }],
        metrics: ExecutionMetrics::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NodeId, PlanNode, RejectCallbacks, PLAN_FORMAT_VERSION};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn literal_eof_plan() -> ParserPlan {
        literal_plan("aあz")
    }

    fn literal_plan(text: &str) -> ParserPlan {
        ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(2),
            nodes: vec![
                PlanNode::Literal { text: text.into() },
                PlanNode::Eof,
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(1),
                },
            ],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        }
    }

    fn take_bytes_plan(length: u32) -> ParserPlan {
        ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![PlanNode::TakeBytes { length }],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        }
    }

    #[test]
    fn whitespace_and_line_ending_match_batch_across_text_chunk_boundaries() {
        use crate::WhitespaceClass;

        let cases = [
            (
                PlanNode::Whitespace {
                    class: WhitespaceClass::Any,
                    min: 1,
                },
                "\u{3000}x",
            ),
            (
                PlanNode::Whitespace {
                    class: WhitespaceClass::Any,
                    min: 0,
                },
                "\u{3000}x",
            ),
            (
                PlanNode::Whitespace {
                    class: WhitespaceClass::Any,
                    min: 1,
                },
                "",
            ),
            (
                PlanNode::Whitespace {
                    class: WhitespaceClass::Any,
                    min: 0,
                },
                "",
            ),
            (PlanNode::LineEnding, "\n"),
            (PlanNode::LineEnding, "\r\n"),
            (PlanNode::LineEnding, "\r"),
        ];
        for (node, input) in cases {
            let plan = ParserPlan {
                nodes: vec![node],
                ..take_bytes_plan(0)
            };
            for ascii_whitespace_only in [false, true] {
                let verify = VerifyLimits::default();
                let limits = ExecutionLimits {
                    ascii_whitespace_only,
                    ..Default::default()
                };
                let batch = execute_input(
                    &plan,
                    ExecutionInput::Text(input),
                    &verify,
                    &limits,
                    &mut RejectCallbacks,
                );
                for split in 0..=input.len() {
                    let mut stream =
                        StreamSession::new(&plan, &verify, &limits, StreamingConfig::default())
                            .unwrap();
                    let (left, right) = input.as_bytes().split_at(split);
                    for chunk in [left, b"".as_slice(), right] {
                        assert!(matches!(
                            stream.feed(chunk).unwrap(),
                            StreamOutcome::NeedMore { .. }
                        ));
                    }
                    let result = match stream.finish(&mut RejectCallbacks).unwrap() {
                        StreamOutcome::Complete { result, .. } => {
                            assert_eq!(batch.status, PlanStatus::Success);
                            result
                        }
                        StreamOutcome::Failed { result, .. } => {
                            assert_eq!(batch.status, PlanStatus::Failure);
                            result
                        }
                        other => panic!("unexpected terminal outcome: {other:?}"),
                    };
                    assert_eq!(
                        result, batch,
                        "input {input:?}, split {split}, ASCII {ascii_whitespace_only}"
                    );
                }
            }
        }
    }

    fn repeat_discard_eof_plan(item: PlanNode) -> ParserPlan {
        ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(3),
            nodes: vec![
                item,
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: true,
                },
                PlanNode::Eof,
                PlanNode::SkipRight {
                    left: NodeId(1),
                    right: NodeId(2),
                },
            ],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        }
    }

    fn test_config() -> StreamingConfig {
        StreamingConfig {
            max_retained_bytes: 1024,
            max_chunk_bytes: 1024,
            max_backtrack_bytes: 1024,
            max_token_bytes: 1024,
            max_diagnostics: 16,
        }
    }

    proptest::proptest! {
        #[test]
        fn unicode_chunk_boundaries_match_batch_execution(source in ".{0,128}") {
            let plan = literal_plan(&source);
            let verify = VerifyLimits::default();
            let limits = ExecutionLimits::default();
            let mut batch_host = RejectCallbacks;
            let batch = crate::execute(&plan, &source, &verify, &limits, &mut batch_host);
            for split in 0..=source.len() {
                let mut session = StreamSession::new(
                    &plan,
                    &verify,
                    &limits,
                    test_config(),
                ).unwrap();
                session.feed(&source.as_bytes()[..split]).unwrap();
                session.feed(&source.as_bytes()[split..]).unwrap();
                let mut host = RejectCallbacks;
                let streamed = session.finish(&mut host).unwrap().into_envelope();
                proptest::prop_assert_eq!(&streamed, &batch, "split={}", split);
            }
        }
    }

    #[test]
    fn every_byte_split_matches_batch_including_mid_scalar_utf8_splits() {
        let plan = literal_eof_plan();
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let input = "aあz";
        let mut batch_host = RejectCallbacks;
        let batch = crate::execute(&plan, input, &verify, &limits, &mut batch_host);
        for split in 0..=input.len() {
            let mut session = StreamSession::new(&plan, &verify, &limits, test_config()).unwrap();
            assert!(matches!(
                session.feed(&input.as_bytes()[..split]).unwrap(),
                StreamOutcome::NeedMore { .. }
            ));
            assert!(matches!(
                session.feed(&input.as_bytes()[split..]).unwrap(),
                StreamOutcome::NeedMore { .. }
            ));
            let mut host = RejectCallbacks;
            let streamed = session.finish(&mut host).unwrap().into_envelope();
            assert_eq!(streamed, batch, "split={split}");
        }
    }

    #[test]
    fn stream_enforces_terminal_states_cancellation_and_window_limits() {
        let plan = literal_eof_plan();
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let config = StreamingConfig {
            max_retained_bytes: 4,
            max_chunk_bytes: 4,
            max_backtrack_bytes: 4,
            max_token_bytes: 4,
            max_diagnostics: 1,
        };
        let mut session = StreamSession::new(&plan, &verify, &limits, config).unwrap();
        assert_eq!(session.metrics().allocated_capacity_bytes, 4);
        assert!(matches!(
            session.feed(b"1234"),
            Ok(StreamOutcome::NeedMore { .. })
        ));
        assert!(matches!(
            session.feed(b"5"),
            Ok(StreamOutcome::Failed { .. })
        ));
        assert_eq!(
            session.cancel(),
            Err(StreamError::TerminalState(StreamState::Failed))
        );

        let mut cancelled = StreamSession::new(&plan, &verify, &limits, test_config()).unwrap();
        assert!(matches!(
            cancelled.feed(b""),
            Ok(StreamOutcome::NeedMore { .. })
        ));
        assert!(matches!(
            cancelled.cancel(),
            Ok(StreamOutcome::Cancelled { .. })
        ));
        assert_eq!(cancelled.metrics().cancel_observation_steps, 1);
        let mut host = RejectCallbacks;
        assert_eq!(
            cancelled.finish(&mut host),
            Err(StreamError::TerminalState(StreamState::Cancelled))
        );
    }

    #[test]
    fn invalid_utf8_requests_more_input_until_finish_reports_a_lexical_failure() {
        let plan = literal_eof_plan();
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let mut session = StreamSession::new(&plan, &verify, &limits, test_config()).unwrap();
        assert!(matches!(
            session.feed(&[0xe3, 0x81]),
            Ok(StreamOutcome::NeedMore { .. })
        ));
        let mut host = RejectCallbacks;
        let result = session.finish(&mut host).unwrap().into_envelope();
        assert_eq!(result.status, PlanStatus::Failure);
        assert_eq!(result.diagnostics[0].code, "parse.stream.invalid_utf8");
    }

    #[test]
    fn stream_v1_machine_contract_matches_implementation_constants() {
        let manifest = stream_contract_manifest().unwrap();
        validate_stream_contract_manifest(&manifest).unwrap();
    }

    #[test]
    fn stream_v2_machine_contract_matches_implementation_constants() {
        let manifest = stream_v2_contract_manifest().unwrap();
        validate_stream_v2_contract_manifest(&manifest).unwrap();
    }

    #[test]
    fn v2_take_bytes_completes_early_with_owned_remainder_and_absolute_watermark() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![PlanNode::TakeBytes { length: 2 }],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let config = StreamV2Config {
            window_bytes: 8,
            max_pending_chunk_bytes: 8,
            max_diagnostic_excerpt_bytes: 0,
            max_total_bytes: 8,
        };
        let mut session = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        let mut host = RejectCallbacks;
        let outcome = session.feed(b"okREST", &mut host).unwrap();
        let StreamV2Outcome::Complete {
            result,
            rest,
            metrics,
        } = outcome
        else {
            panic!("finite prefix must complete early");
        };
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, 2);
        assert_eq!(rest, b"REST");
        assert_eq!(metrics.received_bytes, 6);
        assert_eq!(metrics.consumed_bytes, 2);
        assert_eq!(metrics.commit_watermark, 2);
        assert_eq!(metrics.reclaim_watermark, 2);
        assert_eq!(metrics.buffer_start, 2);
        assert_eq!(metrics.retained_bytes, 0);
        assert_eq!(metrics.rest_bytes, 4);
        assert!(metrics.early_complete);
        assert_eq!(
            session.cancel(),
            Err(StreamError::TerminalState(StreamState::Finished))
        );
    }

    #[test]
    fn v2_finish_reports_incomplete_literals_as_incomplete() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![PlanNode::Literal { text: "abc".into() }],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let config = StreamV2Config {
            window_bytes: 8,
            max_pending_chunk_bytes: 8,
            max_diagnostic_excerpt_bytes: 0,
            max_total_bytes: 8,
        };
        let mut session = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        let mut host = RejectCallbacks;
        assert!(matches!(
            session.feed(b"a", &mut host).unwrap(),
            StreamV2Outcome::NeedMore { .. }
        ));
        assert!(matches!(
            session.finish(&mut host).unwrap(),
            StreamV2Outcome::Failed { result, .. } if result.status == PlanStatus::Failure
        ));
        assert_eq!(session.state(), StreamState::Failed);
    }

    #[test]
    fn v2_backpressure_rejects_chunks_and_allows_retry() {
        let plan = take_bytes_plan(4);
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let config = StreamV2Config {
            window_bytes: 4,
            max_pending_chunk_bytes: 2,
            max_diagnostic_excerpt_bytes: 0,
            max_total_bytes: 8,
        };
        let mut session = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        let mut host = RejectCallbacks;
        assert!(matches!(
            session.feed(b"abcd", &mut host).unwrap(),
            StreamV2Outcome::Backpressure {
                accepted_bytes: 0,
                maximum_chunk_bytes: 2,
                ..
            }
        ));
        assert_eq!(session.metrics().received_bytes, 0);
        assert!(matches!(
            session.feed(b"ab", &mut host).unwrap(),
            StreamV2Outcome::NeedMore { .. }
        ));
        assert!(matches!(
            session.feed(b"cd", &mut host).unwrap(),
            StreamV2Outcome::Complete { rest, .. } if rest.is_empty()
        ));
        assert_eq!(session.metrics().backpressure_count, 1);
    }

    #[test]
    fn v2_feeder_error_and_cancellation_enter_terminal_state_once() {
        let plan = take_bytes_plan(4);
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let config = StreamV2Config {
            window_bytes: 4,
            max_pending_chunk_bytes: 2,
            max_diagnostic_excerpt_bytes: 0,
            max_total_bytes: 8,
        };
        let mut failed = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        let StreamV2Outcome::Failed { result, .. } = failed.feeder_error().unwrap() else {
            panic!("feeder error must fail");
        };
        assert_eq!(result.diagnostics[0].code, "parse.stream.feeder_error");
        assert_eq!(
            failed.cancel(),
            Err(StreamError::TerminalState(StreamState::Failed))
        );

        let mut cancelled = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        assert!(matches!(
            cancelled.cancel().unwrap(),
            StreamV2Outcome::Cancelled { .. }
        ));
        assert_eq!(cancelled.metrics().cancel_observation_steps, 1);
        assert_eq!(
            cancelled.feeder_error(),
            Err(StreamError::TerminalState(StreamState::Cancelled))
        );
    }

    #[test]
    fn v2_enforces_total_input_and_repetition_limits_independently_of_retained_window() {
        let plan = repeat_discard_eof_plan(PlanNode::TakeBytes { length: 1 });
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits {
            max_repeat_items: 2,
            ..ExecutionLimits::default()
        };
        let config = StreamV2Config {
            window_bytes: 4,
            max_pending_chunk_bytes: 4,
            max_diagnostic_excerpt_bytes: 0,
            max_total_bytes: 3,
        };
        let mut repeat_limited = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
        let mut host = RejectCallbacks;
        let StreamV2Outcome::Failed { result, .. } =
            repeat_limited.feed(b"abc", &mut host).unwrap()
        else {
            panic!("third repeat must exceed execution limit");
        };
        assert_eq!(result.diagnostics[0].code, "parse.resource.repeat_limit");

        let limits = ExecutionLimits::default();
        let take_bytes = take_bytes_plan(4);
        let mut total_limited =
            StreamV2Session::new(&take_bytes, &verify, &limits, config).unwrap();
        let StreamV2Outcome::Failed { result, metrics } =
            total_limited.feed(b"abcd", &mut host).unwrap()
        else {
            panic!("chunk beyond logical total must fail");
        };
        assert_eq!(
            result.diagnostics[0].code,
            "parse.stream.total_input_exceeded"
        );
        assert_eq!(metrics.received_bytes, 0);
    }

    #[test]
    fn v2_open_rejects_unknown_plans_without_batch_fallback() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![PlanNode::Unknown],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        assert!(matches!(
            analyze_streamability(&plan),
            Streamability::Unsupported { .. }
        ));
        assert!(matches!(
            StreamV2Session::new(
                &plan,
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                StreamV2Config::default()
            ),
            Err(StreamError::InvalidConfig)
        ));
        let recursive = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![PlanNode::RuleRef {
                rule: crate::RuleId(1),
            }],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        assert!(matches!(
            StreamV2Session::new(
                &recursive,
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                StreamV2Config::default()
            ),
            Err(StreamError::InvalidConfig)
        ));
    }

    #[test]
    fn v2_bounded_choice_and_attempt_wait_for_maximum_candidate_width_and_preserve_left_priority() {
        for attempted in [false, true] {
            let mut nodes = vec![
                PlanNode::Literal { text: "abc".into() },
                PlanNode::Literal { text: "ax".into() },
            ];
            let first = if attempted {
                nodes.push(PlanNode::Attempt { child: NodeId(0) });
                NodeId(2)
            } else {
                NodeId(0)
            };
            let root = NodeId(nodes.len() as u32);
            nodes.push(PlanNode::Choice {
                alternatives: vec![first, NodeId(1)],
            });
            let plan = ParserPlan {
                version: PLAN_FORMAT_VERSION,
                root,
                nodes,
                constants: Vec::new(),
                source_map: Vec::new(),
                declared_limits: None,
                metadata: BTreeMap::new(),
            };
            assert!(matches!(
                analyze_streamability(&plan),
                Streamability::Bounded {
                    required_window_bytes: 3,
                    ..
                }
            ));
            let verify = VerifyLimits::default();
            let limits = ExecutionLimits::default();
            let mut session = StreamV2Session::new(
                &plan,
                &verify,
                &limits,
                StreamV2Config {
                    window_bytes: 32,
                    max_pending_chunk_bytes: 32,
                    max_diagnostic_excerpt_bytes: 64,
                    max_total_bytes: 1024,
                },
            )
            .unwrap();
            let mut host = RejectCallbacks;
            assert!(matches!(
                session.feed(b"ax", &mut host).unwrap(),
                StreamV2Outcome::NeedMore { .. }
            ));
            let StreamV2Outcome::Complete { result, rest, .. } =
                session.feed(b"R", &mut host).unwrap()
            else {
                panic!("bounded choice must complete after maximum alternative width");
            };
            assert_eq!(result.status, PlanStatus::Success);
            assert_eq!(result.offset, 2);
            assert_eq!(rest, b"R");
        }
    }

    #[test]
    fn v2_bounded_recovery_requests_more_input_until_synchronization() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(2),
            nodes: vec![
                PlanNode::Literal { text: "abc".into() },
                PlanNode::Literal { text: ";".into() },
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text(Arc::from("fallback")),
                    context: Vec::new(),
                    strategy: crate::RecoveryStrategy::SkipUntil,
                },
            ],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        let limits = ExecutionLimits {
            max_recovery_scan: 16,
            ..ExecutionLimits::default()
        };
        let verify = VerifyLimits::default();
        let mut session = StreamV2Session::new(
            &plan,
            &verify,
            &limits,
            StreamV2Config {
                window_bytes: 32,
                max_pending_chunk_bytes: 32,
                max_diagnostic_excerpt_bytes: 64,
                max_total_bytes: 1024,
            },
        )
        .unwrap();
        let mut host = RejectCallbacks;
        let StreamV2Outcome::NeedMore { metrics } = session.feed(b"bad", &mut host).unwrap() else {
            panic!("recovery scan start must remain live before the sync token");
        };
        assert_eq!(metrics.retained_bytes, 3);
        assert_eq!(metrics.reclaim_watermark, 0);
        assert_eq!(metrics.reclaimed_bytes, 0);
        let StreamV2Outcome::Complete {
            result,
            rest,
            metrics,
        } = session.feed(b";rest", &mut host).unwrap()
        else {
            panic!("recovery must complete when sync token arrives");
        };
        assert_eq!(result.status, PlanStatus::Recovered);
        assert_eq!(result.offset, 4);
        assert_eq!(rest, b"rest");
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, "parse.recovered.skip");
        assert_eq!(metrics.peak_retained_bytes, 8);
        assert_eq!(
            result.diagnostics[0].extensions["stream_excerpt"]["state"],
            "available"
        );

        assert!(matches!(
            StreamV2Session::new(
                &plan,
                &verify,
                &limits,
                StreamV2Config {
                    window_bytes: 20,
                    max_pending_chunk_bytes: 20,
                    max_diagnostic_excerpt_bytes: 64,
                    max_total_bytes: 1024,
                },
            ),
            Err(StreamError::InvalidConfig)
        ));
    }

    #[test]
    fn v2_bounded_recovery_accumulates_step_usage_across_feeds() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(2),
            nodes: vec![
                PlanNode::Literal { text: "abc".into() },
                PlanNode::Literal { text: ";".into() },
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text(Arc::from("fallback")),
                    context: Vec::new(),
                    strategy: crate::RecoveryStrategy::SkipUntil,
                },
            ],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits {
            max_steps: 100,
            max_recovery_scan: 64,
            ..ExecutionLimits::default()
        };
        let mut session = StreamV2Session::new(
            &plan,
            &verify,
            &limits,
            StreamV2Config {
                window_bytes: 128,
                max_pending_chunk_bytes: 128,
                max_diagnostic_excerpt_bytes: 64,
                max_total_bytes: 1024,
            },
        )
        .unwrap();
        let mut host = RejectCallbacks;
        assert!(matches!(
            session.feed(b"bad", &mut host).unwrap(),
            StreamV2Outcome::NeedMore { .. }
        ));
        let mut failure = None;
        for _ in 0..32 {
            match session.feed(b"x", &mut host).unwrap() {
                StreamV2Outcome::NeedMore { .. } => {}
                StreamV2Outcome::Failed { result, metrics } => {
                    failure = Some((result, metrics));
                    break;
                }
                other => panic!("missing sync token must not complete: {other:?}"),
            }
        }
        let (result, metrics) = failure.expect("cumulative step limit must terminate the session");
        assert_eq!(result.status, PlanStatus::ResourceLimit);
        assert_eq!(result.diagnostics[0].code, "parse.resource.step_limit");
        assert!(metrics.received_bytes < 35);
    }

    #[test]
    fn v2_diagnostic_excerpt_reports_retention_state_and_total_budget() {
        let mut available =
            stream_failure_envelope("parse.test.available", DiagnosticCause::Syntactic, 0);
        available.diagnostics[0].primary_span = Some(ByteSpan { start: 0, end: 2 });
        attach_stream_v2_excerpts(&mut available, b"abc", 0, b"", 0, 64);
        assert_eq!(
            available.diagnostics[0].extensions["stream_excerpt"],
            serde_json::json!({
                "state": "available",
                "encoding": "hex",
                "bytes": "6162",
                "source_span": { "start": 0, "end": 2 }
            })
        );

        let mut snapshot =
            stream_failure_envelope("parse.test.snapshot", DiagnosticCause::Syntactic, 10);
        snapshot.diagnostics[0].primary_span = Some(ByteSpan { start: 10, end: 12 });
        attach_stream_v2_excerpts(&mut snapshot, b"tail", 20, b"old", 10, 64);
        assert_eq!(
            snapshot.diagnostics[0].extensions["stream_excerpt"]["state"],
            "snapshot"
        );
        assert_eq!(
            snapshot.diagnostics[0].extensions["stream_excerpt"]["bytes"],
            "6f6c"
        );

        let mut snapshot_point =
            stream_failure_envelope("parse.test.snapshot-point", DiagnosticCause::Contract, 13);
        attach_stream_v2_excerpts(&mut snapshot_point, b"", 13, b"old", 10, 64);
        assert_eq!(
            snapshot_point.diagnostics[0].extensions["stream_excerpt"],
            serde_json::json!({
                "state": "snapshot",
                "encoding": "hex",
                "bytes": "64",
                "source_span": { "start": 12, "end": 13 }
            })
        );

        let mut unavailable =
            stream_failure_envelope("parse.test.unavailable", DiagnosticCause::Syntactic, 30);
        unavailable.diagnostics[0].primary_span = Some(ByteSpan { start: 30, end: 31 });
        attach_stream_v2_excerpts(&mut unavailable, b"tail", 20, b"old", 10, 64);
        assert_eq!(
            unavailable.diagnostics[0].extensions["stream_excerpt"],
            serde_json::json!({
                "state": "unavailable",
                "reason": "source_not_retained"
            })
        );

        let mut budget = available.clone();
        attach_stream_v2_excerpts(&mut budget, b"abc", 0, b"", 0, 0);
        assert_eq!(
            budget.diagnostics[0].extensions["stream_excerpt"],
            serde_json::json!({
                "state": "unavailable",
                "reason": "budget_exhausted"
            })
        );
    }

    #[test]
    fn v2_utf8_and_crlf_splits_match_batch_semantics_and_remainder() {
        let cases = [
            (
                ParserPlan {
                    version: PLAN_FORMAT_VERSION,
                    root: NodeId(0),
                    nodes: vec![PlanNode::Literal {
                        text: "aあz".into(),
                    }],
                    constants: Vec::new(),
                    source_map: Vec::new(),
                    declared_limits: None,
                    metadata: BTreeMap::new(),
                },
                "aあz".len(),
                "aあzREST".as_bytes(),
            ),
            (
                ParserPlan {
                    version: PLAN_FORMAT_VERSION,
                    root: NodeId(0),
                    nodes: vec![PlanNode::LineEnding],
                    constants: Vec::new(),
                    source_map: Vec::new(),
                    declared_limits: None,
                    metadata: BTreeMap::new(),
                },
                2,
                "\r\n\u{3000}REST".as_bytes(),
            ),
        ];
        for (plan, prefix_len, input) in cases {
            for split in 0..=input.len() {
                let verify = VerifyLimits::default();
                let limits = ExecutionLimits::default();
                let mut session = StreamV2Session::new(
                    &plan,
                    &verify,
                    &limits,
                    StreamV2Config {
                        window_bytes: 32,
                        max_pending_chunk_bytes: 32,
                        max_diagnostic_excerpt_bytes: 64,
                        max_total_bytes: 1024,
                    },
                )
                .unwrap();
                let mut host = RejectCallbacks;
                let first = session.feed(&input[..split], &mut host).unwrap();
                let (result, mut reconstructed_rest) = match first {
                    StreamV2Outcome::NeedMore { .. } => {
                        let StreamV2Outcome::Complete { result, rest, .. } =
                            session.feed(&input[split..], &mut host).unwrap()
                        else {
                            panic!("second chunk must complete a bounded prefix");
                        };
                        (result, rest)
                    }
                    StreamV2Outcome::Complete { result, rest, .. } => {
                        let mut rest = rest;
                        rest.extend_from_slice(&input[split..]);
                        (result, rest)
                    }
                    other => panic!("unexpected split outcome: {other:?}"),
                };
                assert_eq!(result.status, PlanStatus::Success);
                assert_eq!(result.offset, prefix_len);
                assert_eq!(reconstructed_rest, input[prefix_len..]);
                reconstructed_rest.clear();
            }
        }
    }

    #[test]
    fn v2_discard_repeat_reclaims_prefix_across_chunk_boundaries() {
        let cases = [
            (
                repeat_discard_eof_plan(PlanNode::Literal {
                    text: "abcd".into(),
                }),
                b"abcdabcdabcd".as_slice(),
            ),
            (
                repeat_discard_eof_plan(PlanNode::TakeBytes { length: 4 }),
                b"abcdefghijkl".as_slice(),
            ),
        ];
        for (plan, input) in cases {
            for schedule in [[1usize, 2, 3, 6].as_slice(), [7usize, 5].as_slice()] {
                let verify = VerifyLimits::default();
                let limits = ExecutionLimits::default();
                let config = StreamV2Config {
                    window_bytes: 8,
                    max_pending_chunk_bytes: 8,
                    max_diagnostic_excerpt_bytes: 0,
                    max_total_bytes: input.len() as u64,
                };
                let mut session = StreamV2Session::new(&plan, &verify, &limits, config).unwrap();
                let mut host = RejectCallbacks;
                let mut offset = 0;
                for chunk_len in schedule {
                    let end = (offset + chunk_len).min(input.len());
                    assert!(matches!(
                        session.feed(&input[offset..end], &mut host).unwrap(),
                        StreamV2Outcome::NeedMore { .. }
                    ));
                    offset = end;
                }
                assert_eq!(offset, input.len());
                let StreamV2Outcome::Complete {
                    result, metrics, ..
                } = session.finish(&mut host).unwrap()
                else {
                    panic!("complete records and EOF must succeed");
                };
                assert_eq!(result.status, PlanStatus::Success);
                assert_eq!(result.value, Some(PlanValue::Unit));
                assert_eq!(result.offset, input.len());
                assert_eq!(result.metrics.repeat_item_count, 3);
                assert_eq!(metrics.received_bytes, input.len() as u64);
                assert_eq!(metrics.reclaimed_bytes, input.len() as u64);
                assert_eq!(metrics.reclaim_count, 3);
                assert_eq!(metrics.retained_bytes, 0);
                assert!(metrics.peak_retained_bytes <= 8);
            }
        }
    }

    #[test]
    fn binary_tlv_stream_matches_batch_at_every_split() {
        let plan = ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(1),
            nodes: vec![
                PlanNode::TakeBytes { length: 3 },
                PlanNode::LengthPrefixed {
                    prefix_width: 1,
                    endian: crate::Endianness::Big,
                    max_length: 16,
                    child: NodeId(0),
                },
            ],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        };
        let input = [3, b'a', b'b', b'c'];
        let verify = VerifyLimits::default();
        let limits = ExecutionLimits::default();
        let mut host = RejectCallbacks;
        let batch = crate::execute_bytes(&plan, &input, &verify, &limits, &mut host);
        for split in 0..=input.len() {
            let mut session =
                StreamSession::new_bytes(&plan, &verify, &limits, test_config()).unwrap();
            session.feed(&input[..split]).unwrap();
            session.feed(&input[split..]).unwrap();
            let mut host = RejectCallbacks;
            assert_eq!(session.finish(&mut host).unwrap().into_envelope(), batch);
        }
    }

    #[test]
    fn binary_parser_coverage_matches_byte_batch_at_every_split() {
        let cases = [
            (
                PlanNode::Signed {
                    width: 2,
                    endian: crate::Endianness::Big,
                },
                vec![0xff, 0xfe],
            ),
            (
                PlanNode::UnsignedWide {
                    width: 8,
                    endian: crate::Endianness::Little,
                },
                vec![1, 2, 3, 4, 5, 6, 7, 8],
            ),
            (
                PlanNode::BitFields {
                    widths: vec![3, 5],
                    order: crate::BitOrder::MsbFirst,
                    require_zero_padding: true,
                },
                vec![0b1011_0010],
            ),
            (
                PlanNode::BitPattern {
                    bytes: vec![0b1010_0000],
                    width: 4,
                    order: crate::BitOrder::MsbFirst,
                },
                vec![0b1010_1111],
            ),
            (
                PlanNode::Varint {
                    max_bytes: 10,
                    output: crate::VarintOutput::Int,
                },
                vec![0xac, 0x02],
            ),
            (
                PlanNode::Varint {
                    max_bytes: 10,
                    output: crate::VarintOutput::Wide,
                },
                vec![0x80, 0x01],
            ),
            (PlanNode::ZigZag { max_bytes: 10 }, vec![9]),
            (
                PlanNode::Magic {
                    bytes: b"REML".to_vec(),
                },
                b"REML".to_vec(),
            ),
            (
                PlanNode::Crc32 {
                    payload_length: 9,
                    endian: crate::Endianness::Big,
                },
                b"123456789\xcb\xf4\x39\x26".to_vec(),
            ),
        ];

        for (node, input) in cases {
            let plan = ParserPlan {
                version: PLAN_FORMAT_VERSION,
                root: NodeId(0),
                nodes: vec![node],
                constants: Vec::new(),
                source_map: Vec::new(),
                declared_limits: None,
                metadata: BTreeMap::new(),
            };
            let verify = VerifyLimits::default();
            let limits = ExecutionLimits::default();
            let mut host = RejectCallbacks;
            let batch = crate::execute_bytes(&plan, &input, &verify, &limits, &mut host);
            assert_eq!(batch.status, PlanStatus::Success);

            for split in 0..=input.len() {
                let mut session = StreamV2Session::new(
                    &plan,
                    &verify,
                    &limits,
                    StreamV2Config {
                        window_bytes: 32,
                        max_pending_chunk_bytes: 32,
                        max_diagnostic_excerpt_bytes: 64,
                        max_total_bytes: 1024,
                    },
                )
                .unwrap();
                let mut host = RejectCallbacks;
                let first = session.feed(&input[..split], &mut host).unwrap();
                let outcome = match first {
                    StreamV2Outcome::NeedMore { .. } => {
                        match session.feed(&input[split..], &mut host).unwrap() {
                            StreamV2Outcome::NeedMore { .. } => session.finish(&mut host).unwrap(),
                            completed => completed,
                        }
                    }
                    completed => completed,
                };
                let StreamV2Outcome::Complete { result, rest, .. } = outcome else {
                    panic!("binary breadth split {split} must complete: {outcome:?}");
                };
                assert_eq!(result, batch, "binary breadth split {split}");
                assert!(rest.is_empty(), "binary breadth split {split}");
            }
        }
    }
}
