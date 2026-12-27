//! Typed MIR interpreter that prelinks and executes `frontend-mir/0.8`.
//!
//! Uses only the shared wire contract and remains independent of the frontend and LLVM backend.

#![allow(clippy::approx_constant, clippy::result_large_err)]

use reml_api_ids::{EffectOpId, RuntimeCallId, StdApiId, GENERATOR_FROM_THUNK, GENERATOR_YIELD};
use reml_contracts::float_math::series::RollingAverage;
use reml_contracts::execution::{runtime_operation, ExecutionProfileId};
use reml_contracts::execution_graph::{
    validate_execution_graph, ExecutionGraph, ExecutionGraphBuilder, ExecutionGraphCapture,
    ExecutionGraphEdgeKind, ExecutionGraphNodeHandle, ExecutionGraphPortDirection,
    ExecutionGraphPortHandle, ValidatedExecutionGraph,
};
use reml_contracts::execution_graph_abi::read_execution_graph_abi;
use reml_mir::native_io::NativeIoMethod;
use reml_mir::{
    CapabilityStage, MirActivePatternCall, MirActivePatternEnvelope, MirActivePatternKind,
    MirActiveReturnCarrier, MirDebugInfo, MirDictRef, MirEnvelopeHeader, MirFunctionEnvelope,
    MirMatchArm, MirModuleBinding, MirPattern, MirPatternKind, MirPluginBootstrap,
    MirScalarLiteral, MirSpan, MirSumType, MirTaggedPatternKind, MirTargetContract, MirWireExpr,
    MirWireExprKind, MirWireStmtKind, MIR_PRODUCER_NAME,
};
use reml_contracts::stdlib_api::canonical_value_path;
use reml_contracts::target_layout::c_struct::CStructDescription;
#[cfg(test)]
use reml_contracts::stdlib_api::is_canonical_value_operation;
use reml_parse_plan::green::{GreenElement, GreenLimits, GreenNode, GreenTokenText, GreenTree};
use reml_parse_plan::lexer::{decode_lexer_spec, ScalarRange};
use reml_parse_plan::lexer_engine::{canonical_unicode_ranges, CompiledLexer, LexerOutput};
use reml_parse_plan::stream::{
    StreamOutcome as PlanStreamOutcome, StreamSession as PlanStreamSession,
    StreamV2Config as PlanStreamV2Config, StreamV2Outcome as PlanStreamV2Outcome,
    StreamV2Session as PlanStreamV2Session, StreamingConfig,
};
use reml_parse_plan::{
    compose_binary as compose_plan_binary, compose_nary as compose_plan_nary,
    compose_unary as compose_plan_unary, execute as execute_parse_plan,
    execute_bytes_observed as execute_observed_byte_plan,
    execute_observed as execute_observed_plan, execute_tokens as execute_token_plan,
    render_diagnostics_human, BitOrder, ByteSpan as PlanByteSpan,
    CallbackError as PlanCallbackError, CallbackHost, CallbackRef as PlanCallbackRef,
    ChainAssociativity, DiagnosticCause as PlanDiagnosticCause,
    DiagnosticSeverity as PlanDiagnosticSeverity, Endianness,
    ExecutionLimits as PlanExecutionLimits, IndentRelation, InputKind as PlanInputKind,
    IntegerOutput, LayoutProfile as PlanLayoutProfile, NodeId as PlanNodeId,
    ObservationConfig as PlanObservationConfig, ParserPlan, ParserRule, PlanDiagnostic,
    PlanEnvelope, PlanNode, PlanValue, RuleId as PlanRuleId, RuleParserPlan, StringLiteralKind,
    TernaryBranch, TextBoundary, ValueKind, VarintOutput, VerifyLimits as PlanVerifyLimits,
    WhitespaceClass,
    PLAN_FORMAT_VERSION, RULE_PLAN_FORMAT_VERSION,
};
use reml_runtime_core::data::json::{Json, SharedJson};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const MIR_INTERPRETER_VERSION: &str = "reml-mir-interpreter/0.1";

pub fn unicode_data_versions() -> [String; 5] {
    let (seg_major, seg_minor, seg_patch) = unicode_segmentation::UNICODE_VERSION;
    let (norm_major, norm_minor, norm_patch) = unicode_normalization::UNICODE_VERSION;
    let (width_major, width_minor, width_patch) = unicode_width::UNICODE_VERSION;
    [
        format!("{seg_major}.{seg_minor}.{seg_patch}"),
        format!("{norm_major}.{norm_minor}.{norm_patch}"),
        reml_text_core::unicode_case::UNICODE_VERSION.into(),
        format!("{width_major}.{width_minor}.{width_patch}"),
        // regex-syntax 0.8.8 の同梱テーブルには版を取り出す公開APIがない。
        "16.0.0".into(),
    ]
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirStdOperationAvailability {
    Supported,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize)]
struct MirProgramWire {
    #[serde(flatten)]
    header: MirEnvelopeHeader,
    #[serde(flatten)]
    extra: BTreeMap<String, serde::de::IgnoredAny>,
    #[serde(default)]
    graphics_profiles: BTreeMap<String, reml_contracts::stdlib::v3::GraphicsProfileProvider>,
    #[serde(default)]
    run_config: Option<JsonValue>,
    #[serde(default)]
    debug: Option<MirDebugInfo>,
    #[serde(default)]
    plugin_bootstrap: Vec<MirPluginBootstrap>,
    #[serde(default)]
    execution_graphs: Vec<ExecutionGraph>,
    #[serde(default)]
    functions: Vec<MirFunctionEnvelope<MirWireExpr>>,
    #[serde(default)]
    dict_refs: Vec<MirDictRef>,
    #[serde(default)]
    active_patterns: Vec<MirActivePatternEnvelope<MirWireExpr>>,
    #[serde(default)]
    module_bindings: Vec<MirModuleBinding>,
    #[serde(default)]
    externs: Vec<JsonValue>,
    #[serde(default)]
    sum_types: Vec<MirSumType>,
    #[serde(default)]
    c_structs: Vec<reml_contracts::target_layout::c_struct::CStructDeclaration>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirSupportLevel {
    Practical,
    ExperimentalUnsupported,
    NativeUnsupported,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MirVariantInventoryEntry {
    pub variant: &'static str,
    pub phase: &'static str,
    pub support: MirSupportLevel,
}

pub const MIR_VARIANT_INVENTORY: &[MirVariantInventoryEntry] = &[
    MirVariantInventoryEntry {
        variant: "as_cast",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "format_call",
        phase: "B4",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "block",
        phase: "B2/B4",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "return",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "propagate",
        phase: "B4",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "panic",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "lambda",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "rec",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "match",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "call",
        phase: "B2/B4",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "binary",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "if_else",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "while",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "perform_call",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "handle",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "resume",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "effect_block",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "async",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "await",
        phase: "B6",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "unsafe",
        phase: "B7",
        support: MirSupportLevel::NativeUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "inline_asm",
        phase: "B7",
        support: MirSupportLevel::NativeUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "llvm_ir",
        phase: "B7",
        support: MirSupportLevel::NativeUnsupported,
    },
    MirVariantInventoryEntry {
        variant: "field_access",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "tuple_access",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "tuple",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "record",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "index",
        phase: "B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "identifier",
        phase: "B2",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "literal",
        phase: "B2/B3",
        support: MirSupportLevel::Practical,
    },
    MirVariantInventoryEntry {
        variant: "unknown",
        phase: "B1",
        support: MirSupportLevel::ExperimentalUnsupported,
    },
];

mod debug;
mod profiler;
mod eval;
mod operations;
mod prelink;
mod value;

const ASYNC_AWAIT: EffectOpId = EffectOpId::from_manifest_key("effect.async.await.v1");
const ASYNC_SPAWN: EffectOpId = EffectOpId::from_manifest_key("effect.async.spawn.v1");

pub use debug::{debug_session_channel, debug_session_with_history, DebugHistoryEntry, DebugHistoryRecord, ReverseDebugStep};
pub use profiler::{ProfileMode, ProfileRecorder, ProfileReport, SegmentProfile, StackSamples};
pub use eval::scoped_io::{MirDirectoryRoot, MirIoHandle};
use eval::validate_execution_graph_callables;
#[cfg(test)]
use eval::validate_plan_run_options;
pub use operations::*;
use prelink::at_expr;
use value::frame::*;
pub use value::actor::ActorReply;
pub use value::channel::{ChannelEndpoint, ChannelMetricsHandle};
use value::frame::*;
pub use value::storage::MirStorage;
pub use value::sync::{SyncGuard, SyncResource};
pub use value::algebraic_place::MirSumPlace;

/// 音声資源の実体は実行ホストが所有する。MIR の整数やレコードから合成できない。
#[derive(Clone)]
pub struct MirAudioHandle(Rc<dyn std::any::Any>);

impl MirAudioHandle {
    pub fn new<T: 'static>(value: T) -> Self {
        Self(Rc::new(value))
    }

    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl std::fmt::Debug for MirAudioHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("音声資源")
    }
}

impl PartialEq for MirAudioHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

pub type MirAudioOperation = fn(
    &str,
    &[MirValue],
    reml_contracts::stdlib::v3::GraphicsProfileProvider,
    bool,
) -> Result<MirValue, MirDiagnostic>;

#[derive(Clone, Debug, PartialEq)]
pub enum MirValue {
    AudioHandle(MirAudioHandle),
    Unit,
    Bool(bool),
    Int(i128),
    UInt(u128),
    Float(f64),
    Char(char),
    String(String),
    SharedString(Arc<String>),
    ByteBuffer(MirBytes),
    Json(SharedJson),
    Utf8Decoder(Rc<RefCell<reml_text_core::utf8::IncrementalDecoder>>),
    IoHandle(Rc<MirIoHandle>),
    DirectoryRoot(Rc<MirDirectoryRoot>),
    SyncResource(SyncResource),
    SyncGuard(SyncGuard),
    TaskCancellation(Rc<Cell<bool>>),
    ChannelEndpoint(Rc<ChannelEndpoint>),
    ChannelMetricsHandle(Rc<ChannelMetricsHandle>),
    ActorReply(Rc<ActorReply>),
    ParseContinuation(MirParseContinuation),
    MovedSyncOwner,
    UniqueBox(MirBox),
    Tuple(Vec<MirValue>),
    Record(BTreeMap<String, MirValue>),
    Array(Vec<MirValue>),
    /// 固定長配列の束縛の格納先。通常の値読み取りでは配列をコピーする。
    ArrayPlace(MirStorage<Vec<MirValue>>),
    /// 所有する直和型の束縛またはバリアントの子への借用。
    SumPlace(MirSumPlace),
    Vector(Rc<RefCell<Vec<MirValue>>>),
    Map(Vec<(MirValue, MirValue)>),
    Table(MirStorage<MirTableEntries>),
    Ref(MirRef),
    Rng(MirStorage<reml_runtime_core::random::StableRng>),
    Slot(MirStorage<MirValue>),
    Buffer(MirStorage<Vec<MirValue>>),
    Queue(MirStorage<VecDeque<MirValue>>),
    ReadView(MirStorage<Vec<MirValue>>),
    Set(Vec<MirValue>),
    Iter(IterValue),
    Generator(GeneratorValue),
    Constructor { name: String, args: Vec<MirValue> },
    Parser(ParserValue),
    Lexer(Arc<CompiledLexer>),
    LexerOutput(Arc<LexerOutput>),
    Cst(Arc<GreenTree>),
    ParserMethod { parser: ParserValue, method: String },
    Closure(ClosureValue),
}

type MirTableEntries = Vec<(MirValue, MirValue)>;

#[derive(Clone)]
pub struct MirBox(Rc<RefCell<Option<MirValue>>>);

impl std::fmt::Debug for MirBox {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Box(..)")
    }
}

impl PartialEq for MirBox {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub struct MirParseContinuation(Rc<RefCell<Option<MirParseStream>>>);

impl std::fmt::Debug for MirParseContinuation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Continuation(..)")
    }
}

impl PartialEq for MirParseContinuation {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub struct MirRef(Rc<RefCell<MirValue>>);

impl std::fmt::Debug for MirRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Ref(..)")
    }
}

impl PartialEq for MirRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MirBytes(Arc<[u8]>);

impl MirBytes {
    /// 所有された不変のバイト列を共有する。
    pub fn snapshot(&self) -> Arc<[u8]> {
        self.0.clone()
    }

    fn len(&self) -> usize {
        self.0.len()
    }
}

impl From<Vec<u8>> for MirBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes.into())
    }
}

impl From<&[u8]> for MirBytes {
    fn from(bytes: &[u8]) -> Self {
        Self(bytes.into())
    }
}

fn mir_bytes_input(value: &MirValue) -> Result<Arc<[u8]>, ()> {
    match value {
        MirValue::ByteBuffer(bytes) => Ok(bytes.snapshot()),
        MirValue::Array(values) => values
            .iter()
            .map(|value| match value {
                MirValue::UInt(byte) if *byte <= 255 => Ok(*byte as u8),
                MirValue::Int(byte) if (0..=255).contains(byte) => Ok(*byte as u8),
                _ => Err(()),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Arc::from),
        MirValue::Constructor { name, args } if constructor_leaf(name) == "Bytes" => {
            match args.as_slice() {
                [value @ (MirValue::Array(_) | MirValue::ByteBuffer(_))] => mir_bytes_input(value),
                _ => Err(()),
            }
        }
        _ => Err(()),
    }
}

fn mir_binary_endian(value: &MirValue) -> Option<Endianness> {
    match value {
        MirValue::String(value) if matches!(value.as_str(), "big" | "be") => Some(Endianness::Big),
        MirValue::String(value) if matches!(value.as_str(), "little" | "le") => {
            Some(Endianness::Little)
        }
        _ => None,
    }
}

fn mir_bit_order(value: &MirValue) -> Option<BitOrder> {
    match value {
        MirValue::String(value) if matches!(value.as_str(), "msb_first" | "msb") => {
            Some(BitOrder::MsbFirst)
        }
        MirValue::String(value) if matches!(value.as_str(), "lsb_first" | "lsb") => {
            Some(BitOrder::LsbFirst)
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct IterValue {
    source: IterSource,
    stages: Vec<IterStage>,
    collector_audit: Rc<RefCell<reml_contracts::stdlib::IteratorCollectorAudit>>,
}

impl IterValue {
    fn new(source: IterSource) -> Self {
        Self {
            source,
            stages: Vec::new(),
            collector_audit: Rc::default(),
        }
    }

    fn from_values(values: Vec<MirValue>) -> Self {
        Self::new(IterSource::Values(values.into()))
    }

    fn with_stage(&self, stage: IterStage) -> Self {
        let mut derived = self.clone();
        derived.stages.push(stage);
        derived.collector_audit = Rc::new(RefCell::new(self.collector_audit.borrow().clone()));
        derived
    }
}

impl PartialEq for IterValue {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.stages == other.stages
    }
}

#[derive(Clone, Debug, PartialEq)]
enum IterSource {
    Values(Rc<[MirValue]>),
    Range(Rc<RefCell<reml_analysis_model::fixed_integer_semantics::SteppedRange>>),
    Generator(GeneratorValue),
    Unfold(Rc<UnfoldState>),
    ScopedLines(Rc<ScopedLinesState>),
    ForCursor(ForIterCursor),
}

#[derive(Debug)]
struct ScopedLinesState {
    reader: MirValue,
    done: Cell<bool>,
}

impl PartialEq for ScopedLinesState {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

#[derive(Clone, Debug)]
struct ForIterCursor(Rc<RefCell<IterCursor>>);

impl PartialEq for ForIterCursor {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug)]
struct IterCursor {
    function: usize,
    expression: usize,
    iter: IterValue,
    position: usize,
    take_counts: Vec<usize>,
    averages: Vec<Option<RollingAverage>>,
}

#[derive(Debug)]
struct UnfoldState {
    callback: MirValue,
    next_state: RefCell<Option<MirValue>>,
    fallible: bool,
}

impl PartialEq for UnfoldState {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

#[derive(Clone, Debug)]
pub struct GeneratorValue(Rc<GeneratorState>);

#[derive(Debug)]
struct GeneratorState {
    callback: MirValue,
    done: Cell<bool>,
    suspended_body: Option<RefCell<Option<Suspension>>>,
}

impl PartialEq for GeneratorValue {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum IterStage {
    Map(MirValue),
    Filter(MirValue),
    Enumerate(Rc<Cell<u64>>),
    Take(usize),
    TakeGenerator(Rc<Cell<usize>>),
    /// 走査を始めるときの状態。途中の状態はカーソルが持つ。
    RollingAverage(RollingAverage),
}

/// Minimal representation of a parser handle held by the MIR engine.
#[derive(Clone, Debug, PartialEq)]
pub enum ParserValue {
    Recursive(Rc<RefCell<Option<Box<ParserValue>>>>),
    DoNotation(ClosureValue),
    Located(Box<ParserValue>),
    Value(Box<MirValue>),
    Fail(Box<PlanDiagnostic>),
    Eof,
    Literal(String),
    CaseInsensitiveLiteral(String),
    CharSet {
        chars: String,
        negated: bool,
    },
    ByteAny,
    ByteLiteral(u8),
    ByteRange {
        min: u8,
        max: u8,
    },
    TakeBytes(u32),
    Unsigned {
        width: u8,
        endian: Endianness,
    },
    Signed {
        width: u8,
        endian: Endianness,
    },
    UnsignedWide {
        width: u8,
        endian: Endianness,
    },
    BitFields {
        widths: Vec<u8>,
        order: BitOrder,
        require_zero_padding: bool,
    },
    BitPattern {
        bytes: Vec<u8>,
        width: u8,
        order: BitOrder,
    },
    Varint {
        max_bytes: u8,
        output: VarintOutput,
    },
    ZigZag(u8),
    Magic(Vec<u8>),
    Crc32 {
        payload_length: u32,
        endian: Endianness,
    },
    RemainingBytes,
    LengthPrefixed {
        child: Box<ParserValue>,
        prefix_width: u8,
        endian: Endianness,
        max_length: u64,
    },
    Satisfy(ClosureValue),
    SatisfyFunction(String),
    Boundary(TextBoundary),
    LineEnding,
    Column,
    Indent {
        column: u32,
        relation: IndentRelation,
    },
    Layout(PlanLayoutProfile),
    LayoutToken {
        profile: PlanLayoutProfile,
        token: String,
    },
    Peek,
    WhitespaceClass {
        class: WhitespaceClass,
        min: u32,
    },
    TakeText(u32),
    TakeCodepoints(u32),
    TakeWhile {
        predicate: ClosureValue,
        min: u32,
    },
    TakeWhileFunction {
        symbol: String,
        min: u32,
    },
    Till(Box<ParserValue>),
    Grapheme,
    UnicodeClass {
        property: String,
        value: String,
        ranges: Vec<ScalarRange>,
    },
    ForbidBidiControls,
    Position,
    Identifier,
    Int10,
    Integer(u8),
    IntegerAuto,
    Float,
    StringLiteral(StringLiteralKind),
    CharLiteral,
    Whitespace,
    CommentLine(String),
    CommentBlock {
        open: String,
        close: String,
        nested: bool,
    },
    Or(Box<ParserValue>, Box<ParserValue>),
    Choice(Vec<ParserValue>),
    Optional(Box<ParserValue>),
    Lookahead(Box<ParserValue>),
    NotFollowedBy(Box<ParserValue>),
    Attempt(Box<ParserValue>),
    Cut(Box<ParserValue>),
    CutHere,
    Label {
        name: String,
        parser: Box<ParserValue>,
    },
    Spanned(Box<ParserValue>),
    Recover {
        parser: Box<ParserValue>,
        until: Box<ParserValue>,
        with: Box<MirValue>,
        action: RecoveryActionValue,
    },
    RecoverBlock {
        parser: Box<ParserValue>,
        open: Box<ParserValue>,
        close: Box<ParserValue>,
        with: Box<MirValue>,
    },
    SkipMany(Box<ParserValue>),
    Many(Box<ParserValue>),
    ManyTill {
        item: Box<ParserValue>,
        end: Box<ParserValue>,
    },
    Chain {
        term: Box<ParserValue>,
        operator: Box<ParserValue>,
        associativity: ChainAssociativity,
    },
    UnaryOperators {
        term: Box<ParserValue>,
        prefix: Option<Box<ParserValue>>,
        postfix: Option<Box<ParserValue>>,
    },
    TernaryOperators {
        term: Box<ParserValue>,
        operators: Vec<TernaryOperatorValue>,
    },
    SyncTo(Box<ParserValue>),
    Repeat {
        parser: Box<ParserValue>,
        min: u32,
        max: Option<u32>,
    },
    SepBy {
        item: Box<ParserValue>,
        separator: Box<ParserValue>,
        at_least_one: bool,
    },
    Keyword {
        trailing: Box<ParserValue>,
        text: String,
    },
    Token {
        value: Box<ParserValue>,
        trailing: Box<ParserValue>,
    },
    TokenAny,
    TokenKind(u32),
    TokenLexeme(String),
    TokenViewAny,
    TokenViewKind(u32),
    TokenViewLexeme(String),
    TokenDecode(Box<ParserValue>, ClosureValue),
    TokenDecodeFunction(Box<ParserValue>, String),
    TokenPosition,
    Then(Box<ParserValue>, Box<ParserValue>),
    Map(Box<ParserValue>, ClosureValue),
    MapFunction(Box<ParserValue>, String),
    AndThen(Box<ParserValue>, ClosureValue),
    AndThenFunction(Box<ParserValue>, String),
    Symbol {
        trailing: Box<ParserValue>,
        text: String,
    },
    SkipL(Box<ParserValue>, Box<ParserValue>),
    SkipR(Box<ParserValue>, Box<ParserValue>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TernaryOperatorValue {
    head: ParserValue,
    middle: ParserValue,
    build: MirValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecoveryActionValue {
    Default,
    Skip,
    Insert(String),
    Context(String),
}

impl RecoveryActionValue {
    fn name(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Skip => "skip",
            Self::Insert(_) => "insert",
            Self::Context(_) => "context",
        }
    }
}

#[derive(Clone)]
struct MirParserPlan {
    plan: ParserPlan,
    closures: BTreeMap<String, ClosureValue>,
}

#[derive(Clone)]
struct MirRuleParserPlan {
    plan: RuleParserPlan,
    closures: BTreeMap<String, ClosureValue>,
}

#[derive(Default)]
struct MirRuleBuildState {
    ids: BTreeMap<usize, PlanRuleId>,
    bodies: Vec<(PlanRuleId, MirParserPlan)>,
}

fn primitive_mir_parser_plan(node: PlanNode) -> MirParserPlan {
    MirParserPlan {
        plan: ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: PlanNodeId(0),
            nodes: vec![node],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::from([("adapter".into(), "mir-public".into())]),
        },
        closures: BTreeMap::new(),
    }
}

fn unary_mir_parser_plan(
    child: MirParserPlan,
    build: impl FnOnce(PlanNodeId) -> PlanNode,
) -> MirParserPlan {
    MirParserPlan {
        plan: compose_plan_unary(child.plan, build),
        closures: child.closures,
    }
}

fn binary_mir_parser_plan(
    left: MirParserPlan,
    right: MirParserPlan,
    build: impl FnOnce(PlanNodeId, PlanNodeId) -> PlanNode,
) -> MirParserPlan {
    let mut closures = left.closures;
    closures.extend(right.closures);
    MirParserPlan {
        plan: compose_plan_binary(left.plan, right.plan, build),
        closures,
    }
}

fn nary_mir_parser_plan(
    plans: Vec<MirParserPlan>,
    build: impl FnOnce(Vec<PlanNodeId>) -> PlanNode,
) -> MirParserPlan {
    let mut closures = BTreeMap::new();
    let plans = plans
        .into_iter()
        .map(|plan| {
            closures.extend(plan.closures);
            plan.plan
        })
        .collect();
    MirParserPlan {
        plan: compose_plan_nary(plans, build),
        closures,
    }
}

fn unitize_mir_parser_plan(plan: MirParserPlan) -> MirParserPlan {
    binary_mir_parser_plan(
        plan,
        primitive_mir_parser_plan(PlanNode::Value {
            value: PlanValue::Unit,
        }),
        |left, right| PlanNode::SkipLeft { left, right },
    )
}

/// Converts a public MIR parser in G3 core to a canonical plan.
///
/// `None` indicates an operation handled by a later gate, such as lexer, CST, bind, or recursive operations.
fn mir_parser_to_plan(
    parser: &ParserValue,
    next_callback: &mut u64,
) -> Result<Option<MirParserPlan>, PlanCallbackError> {
    mir_parser_to_plan_inner(parser, next_callback, None)
}

fn mir_parser_to_plan_inner(
    parser: &ParserValue,
    next_callback: &mut u64,
    rule_state: Option<&RefCell<MirRuleBuildState>>,
) -> Result<Option<MirParserPlan>, PlanCallbackError> {
    let recurse = |parser: &ParserValue, next_callback: &mut u64| {
        mir_parser_to_plan_inner(parser, next_callback, rule_state)
    };
    let plan = match parser {
        ParserValue::Value(value) => primitive_mir_parser_plan(PlanNode::Value {
            value: mir_value_to_plan(value.as_ref().clone())?,
        }),
        ParserValue::Fail(diagnostic) => primitive_mir_parser_plan(PlanNode::Fail {
            diagnostic: Box::new(diagnostic.as_ref().clone()),
        }),
        ParserValue::Eof => primitive_mir_parser_plan(PlanNode::Eof),
        ParserValue::Literal(text) => {
            primitive_mir_parser_plan(PlanNode::Literal { text: text.clone() })
        }
        ParserValue::CaseInsensitiveLiteral(text) => {
            primitive_mir_parser_plan(PlanNode::CaseInsensitiveLiteral { text: text.clone() })
        }
        ParserValue::CharSet { chars, negated } => primitive_mir_parser_plan(PlanNode::CharSet {
            chars: chars.clone(),
            negated: *negated,
        }),
        ParserValue::ByteAny => primitive_mir_parser_plan(PlanNode::ByteAny),
        ParserValue::ByteLiteral(byte) => {
            primitive_mir_parser_plan(PlanNode::ByteLiteral { byte: *byte })
        }
        ParserValue::ByteRange { min, max } => primitive_mir_parser_plan(PlanNode::ByteRange {
            min: *min,
            max: *max,
        }),
        ParserValue::TakeBytes(length) => {
            primitive_mir_parser_plan(PlanNode::TakeBytes { length: *length })
        }
        ParserValue::Unsigned { width, endian } => primitive_mir_parser_plan(PlanNode::Unsigned {
            width: *width,
            endian: *endian,
        }),
        ParserValue::Signed { width, endian } => primitive_mir_parser_plan(PlanNode::Signed {
            width: *width,
            endian: *endian,
        }),
        ParserValue::UnsignedWide { width, endian } => {
            primitive_mir_parser_plan(PlanNode::UnsignedWide {
                width: *width,
                endian: *endian,
            })
        }
        ParserValue::BitFields {
            widths,
            order,
            require_zero_padding,
        } => primitive_mir_parser_plan(PlanNode::BitFields {
            widths: widths.clone(),
            order: *order,
            require_zero_padding: *require_zero_padding,
        }),
        ParserValue::BitPattern {
            bytes,
            width,
            order,
        } => primitive_mir_parser_plan(PlanNode::BitPattern {
            bytes: bytes.clone(),
            width: *width,
            order: *order,
        }),
        ParserValue::Varint { max_bytes, output } => primitive_mir_parser_plan(PlanNode::Varint {
            max_bytes: *max_bytes,
            output: *output,
        }),
        ParserValue::ZigZag(max_bytes) => primitive_mir_parser_plan(PlanNode::ZigZag {
            max_bytes: *max_bytes,
        }),
        ParserValue::Magic(bytes) => primitive_mir_parser_plan(PlanNode::Magic {
            bytes: bytes.clone(),
        }),
        ParserValue::Crc32 {
            payload_length,
            endian,
        } => primitive_mir_parser_plan(PlanNode::Crc32 {
            payload_length: *payload_length,
            endian: *endian,
        }),
        ParserValue::RemainingBytes => primitive_mir_parser_plan(PlanNode::RemainingBytes),
        ParserValue::LengthPrefixed {
            child,
            prefix_width,
            endian,
            max_length,
        } => {
            let child = recurse(child, next_callback)?.ok_or_else(|| PlanCallbackError {
                code: "parse.plan.child_unsupported".into(),
                message: "length-prefixed child cannot lower to canonical plan".into(),
            })?;
            unary_mir_parser_plan(child, |child| PlanNode::LengthPrefixed {
                prefix_width: *prefix_width,
                endian: *endian,
                max_length: *max_length,
                child,
            })
        }
        ParserValue::Satisfy(closure) => {
            let identity = format!("mir-closure-{}", *next_callback);
            *next_callback = next_callback.saturating_add(1);
            let mut plan = primitive_mir_parser_plan(PlanNode::Satisfy {
                callback: PlanCallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.mir_closure".into(),
                    input: ValueKind::Char,
                    output: ValueKind::Bool,
                },
                expected: "satisfy predicate".into(),
            });
            plan.closures.insert(identity, closure.clone());
            plan
        }
        ParserValue::SatisfyFunction(symbol) => primitive_mir_parser_plan(PlanNode::Satisfy {
            callback: PlanCallbackRef::Named {
                symbol: symbol.clone(),
                input: ValueKind::Char,
                output: ValueKind::Bool,
            },
            expected: "satisfy predicate".into(),
        }),
        ParserValue::Boundary(kind) => {
            primitive_mir_parser_plan(PlanNode::Boundary { kind: *kind })
        }
        ParserValue::LineEnding => primitive_mir_parser_plan(PlanNode::LineEnding),
        ParserValue::Column => primitive_mir_parser_plan(PlanNode::Column),
        ParserValue::Indent { column, relation } => primitive_mir_parser_plan(PlanNode::Indent {
            column: *column,
            relation: *relation,
        }),
        ParserValue::Layout(profile) => primitive_mir_parser_plan(PlanNode::Layout {
            profile: profile.clone(),
        }),
        ParserValue::LayoutToken { profile, token } => {
            primitive_mir_parser_plan(PlanNode::LayoutToken {
                profile: profile.clone(),
                token: token.clone(),
            })
        }
        ParserValue::Peek => primitive_mir_parser_plan(PlanNode::Peek),
        ParserValue::WhitespaceClass { class, min } => {
            primitive_mir_parser_plan(PlanNode::Whitespace {
                class: *class,
                min: *min,
            })
        }
        ParserValue::Whitespace => primitive_mir_parser_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1,
        }),
        ParserValue::TakeText(bytes) => {
            primitive_mir_parser_plan(PlanNode::TakeText { bytes: *bytes })
        }
        ParserValue::TakeCodepoints(count) => {
            primitive_mir_parser_plan(PlanNode::TakeCodepoints { count: *count })
        }
        ParserValue::TakeWhile { predicate, min } => {
            let identity = format!("mir-closure-{}", *next_callback);
            *next_callback = next_callback.saturating_add(1);
            let mut plan = primitive_mir_parser_plan(PlanNode::TakeWhile {
                callback: PlanCallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.mir_closure".into(),
                    input: ValueKind::Char,
                    output: ValueKind::Bool,
                },
                min: *min,
            });
            plan.closures.insert(identity, predicate.clone());
            plan
        }
        ParserValue::TakeWhileFunction { symbol, min } => {
            primitive_mir_parser_plan(PlanNode::TakeWhile {
                callback: PlanCallbackRef::Named {
                    symbol: symbol.clone(),
                    input: ValueKind::Char,
                    output: ValueKind::Bool,
                },
                min: *min,
            })
        }
        ParserValue::Till(end) => {
            let Some(end) = recurse(end, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(end, |end| PlanNode::Till { end })
        }
        ParserValue::Grapheme => primitive_mir_parser_plan(PlanNode::Grapheme),
        ParserValue::UnicodeClass {
            property,
            value,
            ranges,
        } => primitive_mir_parser_plan(PlanNode::UnicodeClass {
            property: property.clone(),
            value: value.clone(),
            ranges: ranges.clone(),
        }),
        ParserValue::ForbidBidiControls => primitive_mir_parser_plan(PlanNode::ForbidBidiControls),
        ParserValue::Position => primitive_mir_parser_plan(PlanNode::Position),
        ParserValue::Int10 => primitive_mir_parser_plan(PlanNode::Integer {
            radix: 10,
            output: IntegerOutput::Text,
        }),
        ParserValue::Integer(radix) => primitive_mir_parser_plan(PlanNode::Integer {
            radix: *radix,
            output: IntegerOutput::Text,
        }),
        ParserValue::IntegerAuto => primitive_mir_parser_plan(PlanNode::IntegerAuto),
        ParserValue::Float => primitive_mir_parser_plan(PlanNode::Float),
        ParserValue::StringLiteral(kind) => {
            primitive_mir_parser_plan(PlanNode::StringLiteral { kind: kind.clone() })
        }
        ParserValue::CommentBlock {
            open,
            close,
            nested: true,
        } => primitive_mir_parser_plan(PlanNode::NestedDelimited {
            open: open.clone(),
            close: close.clone(),
        }),
        ParserValue::Identifier => primitive_mir_parser_plan(PlanNode::Identifier),
        ParserValue::CommentLine(prefix) => primitive_mir_parser_plan(PlanNode::LineComment {
            prefix: prefix.clone(),
        }),
        ParserValue::CommentBlock {
            open,
            close,
            nested: false,
        } => primitive_mir_parser_plan(PlanNode::BlockComment {
            open: open.clone(),
            close: close.clone(),
        }),
        ParserValue::CharLiteral => primitive_mir_parser_plan(PlanNode::CharLiteral),
        ParserValue::Or(left, right) => {
            let (Some(left), Some(right)) = (
                recurse(left, next_callback)?,
                recurse(right, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(left, right, |left, right| PlanNode::Choice {
                alternatives: vec![left, right],
            })
        }
        ParserValue::Choice(alternatives) => {
            let mut plans = Vec::with_capacity(alternatives.len());
            for alternative in alternatives {
                let Some(plan) = recurse(alternative, next_callback)? else {
                    return Ok(None);
                };
                plans.push(plan);
            }
            nary_mir_parser_plan(plans, |alternatives| PlanNode::Choice { alternatives })
        }
        ParserValue::Optional(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Optional { child })
        }
        ParserValue::Lookahead(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Lookahead { child })
        }
        ParserValue::NotFollowedBy(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::NotFollowedBy {
                child,
                expected: "not followed by parser".into(),
            })
        }
        ParserValue::Attempt(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Attempt { child })
        }
        ParserValue::Cut(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Cut { child })
        }
        ParserValue::CutHere => primitive_mir_parser_plan(PlanNode::Commit),
        ParserValue::Label { name, parser } => {
            let Some(child) = recurse(parser, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Label {
                child,
                expected: name.clone(),
            })
        }
        ParserValue::Many(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Repeat {
                child,
                min: 0,
                max: None,
                discard: false,
            })
        }
        ParserValue::ManyTill { item, end } => {
            let (Some(item), Some(end)) =
                (recurse(item, next_callback)?, recurse(end, next_callback)?)
            else {
                return Ok(None);
            };
            binary_mir_parser_plan(item, end, |item, end| PlanNode::ManyTill { item, end })
        }
        ParserValue::Chain {
            term,
            operator,
            associativity,
        } => {
            let (Some(term), Some(operator)) = (
                recurse(term, next_callback)?,
                recurse(operator, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(term, operator, |term, operator| PlanNode::Chain {
                term,
                operator,
                associativity: *associativity,
            })
        }
        ParserValue::UnaryOperators {
            term,
            prefix,
            postfix,
        } => {
            let Some(term) = recurse(term, next_callback)? else {
                return Ok(None);
            };
            let mut plans = vec![term];
            for operator in prefix.iter().chain(postfix.iter()) {
                let Some(plan) = recurse(operator, next_callback)? else {
                    return Ok(None);
                };
                plans.push(plan);
            }
            nary_mir_parser_plan(plans, |nodes| {
                let mut nodes = nodes.into_iter();
                PlanNode::UnaryOperators {
                    term: nodes.next().expect("term plan was inserted"),
                    prefix: prefix
                        .is_some()
                        .then(|| nodes.next().expect("prefix plan was inserted")),
                    postfix: nodes.next(),
                }
            })
        }
        ParserValue::TernaryOperators { term, operators } => {
            let Some(term) = recurse(term, next_callback)? else {
                return Ok(None);
            };
            let mut heads = Vec::new();
            let mut branches = Vec::new();
            for (index, operator) in operators.iter().enumerate() {
                let (Some(head), Some(middle)) = (
                    recurse(&operator.head, next_callback)?,
                    recurse(&operator.middle, next_callback)?,
                ) else {
                    return Ok(None);
                };
                let tag = primitive_mir_parser_plan(PlanNode::Value {
                    value: PlanValue::Int(index as i64),
                });
                heads.push(binary_mir_parser_plan(head, tag, |left, right| {
                    PlanNode::SkipLeft { left, right }
                }));
                let build = if let MirValue::Closure(closure) = &operator.build {
                    let identity = format!("mir-ternary-{}", *next_callback);
                    *next_callback = next_callback.saturating_add(1);
                    let mut plan = primitive_mir_parser_plan(PlanNode::Value {
                        value: PlanValue::Opaque {
                            identity: identity.clone(),
                            capability: "parse.callback.mir_closure".into(),
                        },
                    });
                    plan.closures.insert(identity, closure.clone());
                    plan
                } else {
                    primitive_mir_parser_plan(PlanNode::Value {
                        value: mir_value_to_plan(operator.build.clone())?,
                    })
                };
                branches.extend([middle, build]);
            }
            let head = nary_mir_parser_plan(heads, |alternatives| PlanNode::Choice { alternatives });
            let mut plans = vec![term, head];
            plans.extend(branches);
            nary_mir_parser_plan(plans, |nodes| {
                let [term, head, branches @ ..] = nodes.as_slice() else {
                    unreachable!("項と開始記号のパーサーを追加済み")
                };
                PlanNode::TernaryOperators {
                    term: *term,
                    head: *head,
                    branches: branches.chunks_exact(2).map(|nodes| TernaryBranch {
                        middle: nodes[0],
                        build: nodes[1],
                    }).collect(),
                }
            })
        }
        ParserValue::SyncTo(sync) => {
            let Some(sync) = recurse(sync, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(sync, |sync| PlanNode::SyncTo { sync })
        }
        ParserValue::Repeat { parser, min, max } => {
            let Some(child) = recurse(parser, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Repeat {
                child,
                min: *min,
                max: *max,
                discard: false,
            })
        }
        ParserValue::SkipMany(child) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Repeat {
                child,
                min: 0,
                max: None,
                discard: true,
            })
        }
        ParserValue::SepBy {
            item,
            separator,
            at_least_one,
        } => {
            let (Some(item), Some(separator)) = (
                recurse(item, next_callback)?,
                recurse(separator, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(item, separator, |item, separator| PlanNode::Separated {
                item,
                separator,
                min: u32::from(*at_least_one),
                allow_trailing: false,
            })
        }
        ParserValue::Then(left, right) => {
            let (Some(left), Some(right)) = (
                recurse(left, next_callback)?,
                recurse(right, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(left, right, |left, right| PlanNode::Then { left, right })
        }
        ParserValue::SkipL(left, right) => {
            let (Some(left), Some(right)) = (
                recurse(left, next_callback)?,
                recurse(right, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(left, right, |left, right| PlanNode::SkipLeft {
                left,
                right,
            })
        }
        ParserValue::SkipR(left, right) => {
            let (Some(left), Some(right)) = (
                recurse(left, next_callback)?,
                recurse(right, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(left, right, |left, right| PlanNode::SkipRight {
                left,
                right,
            })
        }
        ParserValue::Symbol { trailing, text } | ParserValue::Keyword { trailing, text } => {
            let Some(trailing) = recurse(trailing, next_callback)? else {
                return Ok(None);
            };
            let literal = unitize_mir_parser_plan(primitive_mir_parser_plan(PlanNode::Literal {
                text: text.clone(),
            }));
            binary_mir_parser_plan(literal, trailing, |left, right| PlanNode::SkipRight {
                left,
                right,
            })
        }
        ParserValue::Token { value, trailing } => {
            let (Some(value), Some(trailing)) = (
                recurse(value, next_callback)?,
                recurse(trailing, next_callback)?,
            ) else {
                return Ok(None);
            };
            binary_mir_parser_plan(value, trailing, |left, right| PlanNode::Then {
                left,
                right,
            })
        }
        ParserValue::TokenAny => primitive_mir_parser_plan(PlanNode::TokenAny),
        ParserValue::TokenKind(kind) => {
            primitive_mir_parser_plan(PlanNode::TokenKind { kind: *kind })
        }
        ParserValue::TokenLexeme(text) => {
            primitive_mir_parser_plan(PlanNode::TokenLexeme { text: text.clone() })
        }
        ParserValue::TokenViewAny => primitive_mir_parser_plan(PlanNode::TokenViewAny),
        ParserValue::TokenViewKind(kind) => {
            primitive_mir_parser_plan(PlanNode::TokenViewKind { kind: *kind })
        }
        ParserValue::TokenViewLexeme(text) => {
            primitive_mir_parser_plan(PlanNode::TokenViewLexeme { text: text.clone() })
        }
        ParserValue::TokenDecode(child, closure) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            let identity = format!("mir-token-decode-{}", *next_callback);
            *next_callback = next_callback.saturating_add(1);
            let mut plan = unary_mir_parser_plan(child, |child| PlanNode::TokenDecode {
                child,
                callback: PlanCallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.mir_closure".into(),
                    input: ValueKind::Record,
                    output: ValueKind::Any,
                },
            });
            plan.closures.insert(identity, closure.clone());
            plan
        }
        ParserValue::TokenDecodeFunction(child, symbol) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::TokenDecode {
                child,
                callback: PlanCallbackRef::Named {
                    symbol: symbol.clone(),
                    input: ValueKind::Record,
                    output: ValueKind::Any,
                },
            })
        }
        ParserValue::TokenPosition => primitive_mir_parser_plan(PlanNode::TokenPosition),
        ParserValue::MapFunction(child, symbol) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            unary_mir_parser_plan(child, |child| PlanNode::Map {
                child,
                callback: PlanCallbackRef::Named {
                    symbol: symbol.clone(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                },
            })
        }
        ParserValue::Map(child, closure) => {
            let Some(child) = recurse(child, next_callback)? else {
                return Ok(None);
            };
            let identity = format!("mir-closure-{}", *next_callback);
            *next_callback = next_callback.saturating_add(1);
            let mut plan = unary_mir_parser_plan(child, |child| PlanNode::Map {
                child,
                callback: PlanCallbackRef::OpaqueClosure {
                    identity: identity.clone(),
                    capability: "parse.callback.mir_closure".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                },
            });
            plan.closures.insert(identity, closure.clone());
            plan
        }
        ParserValue::Recover {
            parser,
            until,
            with,
            action,
        } => {
            let Some(parser) = recurse(parser, next_callback)? else {
                return Ok(None);
            };
            let Some(until) = recurse(until, next_callback)? else {
                return Ok(None);
            };
            let value = mir_value_to_plan(with.as_ref().clone())?;
            let (strategy, context) = match action {
                RecoveryActionValue::Insert(token) => (
                    reml_parse_plan::RecoveryStrategy::Insert {
                        token: token.clone(),
                    },
                    Vec::new(),
                ),
                RecoveryActionValue::Context(name) => (
                    reml_parse_plan::RecoveryStrategy::SkipUntil,
                    vec![Arc::from(name.as_str())],
                ),
                RecoveryActionValue::Default | RecoveryActionValue::Skip => {
                    (reml_parse_plan::RecoveryStrategy::SkipUntil, Vec::new())
                }
            };
            binary_mir_parser_plan(parser, until, |child, until| PlanNode::RecoverDefault {
                child,
                until,
                value,
                context,
                strategy,
            })
        }
        ParserValue::RecoverBlock {
            parser,
            open,
            close,
            with,
        } => {
            let (Some(parser), Some(open), Some(close)) = (
                recurse(parser, next_callback)?,
                recurse(open, next_callback)?,
                recurse(close, next_callback)?,
            ) else {
                return Ok(None);
            };
            let value = mir_value_to_plan(with.as_ref().clone())?;
            nary_mir_parser_plan(vec![parser, open, close], |nodes| PlanNode::RecoverBlock {
                child: nodes[0],
                open: nodes[1],
                close: nodes[2],
                value,
                context: vec!["panic_block".into()],
            })
        }
        ParserValue::Recursive(cell) if rule_state.is_some() => {
            let state = rule_state.expect("checked");
            let identity = Rc::as_ptr(cell) as usize;
            let existing = { state.borrow().ids.get(&identity).copied() };
            if let Some(rule) = existing {
                primitive_mir_parser_plan(PlanNode::RuleRef { rule })
            } else {
                let next_rule = { state.borrow().ids.len() + 1 };
                let rule = PlanRuleId(u32::try_from(next_rule).unwrap_or(u32::MAX));
                state.borrow_mut().ids.insert(identity, rule);
                let target = cell.borrow().as_ref().map(|value| value.as_ref().clone());
                let Some(target) = target else {
                    return Err(PlanCallbackError {
                        code: "parser.recursive.uninitialized".into(),
                        message: "recursive parser was executed before initialization".into(),
                    });
                };
                let Some(body) = mir_parser_to_plan_inner(&target, next_callback, rule_state)?
                else {
                    return Ok(None);
                };
                state.borrow_mut().bodies.push((rule, body));
                primitive_mir_parser_plan(PlanNode::RuleRef { rule })
            }
        }
        ParserValue::Recursive(_)
        | ParserValue::DoNotation(_)
        | ParserValue::Located(_)
        | ParserValue::Spanned(_)
        | ParserValue::AndThen(_, _)
        | ParserValue::AndThenFunction(_, _) => return Ok(None),
    };
    Ok(Some(plan))
}

/// Converts a parser that contains `recursive` parsers into a plan with a rule table.
///
/// A recursive root is its own entry rule. Otherwise the root becomes one more rule.
fn mir_recursive_parser_to_rule_plan(
    parser: &ParserValue,
    next_callback: &mut u64,
) -> Result<Option<MirRuleParserPlan>, PlanCallbackError> {
    let state = RefCell::new(MirRuleBuildState::default());
    let Some(root) = mir_parser_to_plan_inner(parser, next_callback, Some(&state))? else {
        return Ok(None);
    };
    let mut state = state.into_inner();
    if state.ids.is_empty() {
        return Ok(None);
    }
    let entry_rule = match parser {
        ParserValue::Recursive(cell) => {
            let Some(rule) = state.ids.get(&(Rc::as_ptr(cell) as usize)).copied() else {
                return Ok(None);
            };
            rule
        }
        _ => {
            let rule = PlanRuleId(u32::try_from(state.ids.len() + 1).unwrap_or(u32::MAX));
            state.bodies.push((rule, root));
            rule
        }
    };
    let mut callbacks = BTreeMap::new();
    let mut rules = Vec::with_capacity(state.bodies.len());
    let mut plans = Vec::with_capacity(state.bodies.len());
    let mut offset = 0u32;
    for (rule, body) in state.bodies {
        let root = PlanNodeId(body.plan.root.0.saturating_add(offset));
        rules.push(ParserRule {
            id: rule,
            name: format!("recursive.{}", rule.0),
            input_kind: PlanInputKind::Text,
            root: Some(root),
            output: ValueKind::Any,
            callback: None,
        });
        offset = offset.saturating_add(u32::try_from(body.plan.nodes.len()).unwrap_or(u32::MAX));
        callbacks.extend(body.closures);
        plans.push(body.plan);
    }
    let plan = compose_plan_nary(plans, |_| PlanNode::Value {
        value: PlanValue::Unit,
    });
    Ok(Some(MirRuleParserPlan {
        plan: RuleParserPlan {
            version: RULE_PLAN_FORMAT_VERSION,
            entry_rule,
            input_kind: PlanInputKind::Text,
            plan,
            rules,
        },
        closures: callbacks,
    }))
}

#[derive(Clone, Debug, PartialEq)]
struct ParserRecoveryDiagnostic {
    message: String,
    offset: usize,
    action: RecoveryActionValue,
    sync: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ParserRecoveryProfile {
    collect: bool,
    max_diagnostics: usize,
    sync_tokens: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct ParserReplyValue {
    value: Option<MirValue>,
    offset: usize,
    consumed: bool,
    committed: bool,
    expected: Vec<String>,
    recovery: Option<ParserRecoveryDiagnostic>,
    structured_diagnostics: Vec<PlanDiagnostic>,
}

impl ParserReplyValue {
    fn success(value: MirValue, offset: usize) -> Self {
        Self {
            value: Some(value),
            offset,
            consumed: offset > 0,
            committed: false,
            expected: Vec::new(),
            recovery: None,
            structured_diagnostics: Vec::new(),
        }
    }

    fn failure(expected: impl Into<String>) -> Self {
        Self {
            value: None,
            offset: 0,
            consumed: false,
            committed: false,
            expected: vec![expected.into()],
            recovery: None,
            structured_diagnostics: Vec::new(),
        }
    }

    fn is_success(&self) -> bool {
        self.value.is_some()
    }
}

fn plan_envelope_to_parser_reply(result: PlanEnvelope) -> Result<ParserReplyValue, MirDiagnostic> {
    let value = result
        .value
        .map(plan_value_to_mir)
        .transpose()
        .map_err(|error| MirDiagnostic::new(error.code, error.message))?;
    let diagnostic = result.diagnostics.first();
    let expected = diagnostic
        .map(|diagnostic| {
            diagnostic
                .expected
                .iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let recovery = diagnostic.and_then(|diagnostic| {
        diagnostic.action.as_ref().map(|action| {
            let action = match action {
                reml_parse_plan::RecoveryAction::Default { .. } => RecoveryActionValue::Default,
                reml_parse_plan::RecoveryAction::Insert { token } => {
                    RecoveryActionValue::Insert(token.clone())
                }
                reml_parse_plan::RecoveryAction::Delete { .. }
                | reml_parse_plan::RecoveryAction::Skip { .. } => RecoveryActionValue::Skip,
            };
            ParserRecoveryDiagnostic {
                message: render_diagnostics_human(std::slice::from_ref(diagnostic)),
                offset: diagnostic
                    .primary_span
                    .as_ref()
                    .map(|span| span.start)
                    .unwrap_or(result.offset),
                action,
                sync: None,
            }
        })
    });
    Ok(ParserReplyValue {
        value,
        offset: result.offset,
        consumed: result.consumed,
        committed: result.committed,
        expected,
        recovery,
        structured_diagnostics: result.diagnostics,
    })
}

fn structured_diagnostic_to_mir(diagnostic: &PlanDiagnostic) -> MirValue {
    fn convert(value: JsonValue) -> MirValue {
        match value {
            JsonValue::Null => MirValue::Unit,
            JsonValue::Bool(value) => MirValue::Bool(value),
            JsonValue::Number(value) => value
                .as_i64()
                .map(|value| MirValue::Int(i128::from(value)))
                .unwrap_or_else(|| MirValue::String(value.to_string())),
            JsonValue::String(value) => MirValue::String(value),
            JsonValue::Array(values) => MirValue::Array(values.into_iter().map(convert).collect()),
            JsonValue::Object(values) => MirValue::Record(
                values
                    .into_iter()
                    .map(|(key, value)| (key, convert(value)))
                    .collect(),
            ),
        }
    }

    let mut value = convert(serde_json::to_value(diagnostic).unwrap_or(JsonValue::Null));
    if let MirValue::Record(fields) = &mut value {
        let message = || MirValue::String(render_diagnostics_human(std::slice::from_ref(diagnostic)));
        if diagnostic.extensions.contains_key("limit") {
            fields.insert("message".into(), message());
        } else {
            fields.entry("message".into()).or_insert_with(message);
        }
    }
    value
}

fn green_children_to_mir(node: &GreenNode, source: &str) -> MirValue {
    MirValue::Array(
        node.children
            .iter()
            .map(|child| match child {
                GreenElement::Node(node) => MirValue::Record(BTreeMap::from([
                    ("children".into(), green_children_to_mir(node, source)),
                    ("error".into(), MirValue::Bool(node.error)),
                    ("identity".into(), MirValue::String(node.identity.clone())),
                    ("kind_id".into(), MirValue::Int(i128::from(node.kind.0))),
                    (
                        "span".into(),
                        mir_parser_span(Some(source), node.span.start, node.span.end),
                    ),
                    ("synthetic".into(), MirValue::Bool(node.synthetic)),
                ])),
                GreenElement::Token(token) => {
                    let text = match &token.text {
                        GreenTokenText::Source(_) => MirValue::Constructor {
                            name: "SourceSlice".into(),
                            args: Vec::new(),
                        },
                        GreenTokenText::Synthetic(text) => MirValue::String(text.clone()),
                    };
                    MirValue::Record(BTreeMap::from([
                        ("error".into(), MirValue::Bool(token.error)),
                        ("kind_id".into(), MirValue::Int(i128::from(token.kind.0))),
                        (
                            "span".into(),
                            mir_parser_span(Some(source), token.span.start, token.span.end),
                        ),
                        ("synthetic".into(), MirValue::Bool(token.synthetic)),
                        ("text".into(), text),
                        ("trivia".into(), MirValue::Bool(token.trivia)),
                    ]))
                }
            })
            .collect(),
    )
}

type Slot = Rc<RefCell<MirValue>>;

#[derive(Clone)]
pub struct ClosureValue {
    function: usize,
    body: usize,
    params: Vec<String>,
    captures: BTreeMap<String, Slot>,
    generation: u64,
    sync_invoked: Option<Rc<std::cell::Cell<bool>>>,
}

impl fmt::Debug for ClosureValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Closure")
            .field("function", &self.function)
            .field("body", &self.body)
            .field("params", &self.params)
            .field("capture_names", &self.captures.keys().collect::<Vec<_>>())
            .field("generation", &self.generation)
            .finish()
    }
}

impl PartialEq for ClosureValue {
    fn eq(&self, other: &Self) -> bool {
        self.function == other.function
            && self.body == other.body
            && self.params == other.params
            && self.generation == other.generation
    }
}

#[derive(Clone, Debug, PartialEq)]
enum ControlTransfer {
    Loop(reml_mir::MirLoopAction),
    BreakValue(MirValue),
    Return(MirValue),
    Propagate(MirValue),
    EffectAbort { handler_id: u64, value: MirValue },
    Suspended(Suspension),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MirDiagnostic {
    pub code: Box<str>,
    pub message: Box<str>,
    pub function: Option<Box<str>>,
    pub expr_id: Option<usize>,
    pub span: Option<MirSpan>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, JsonValue>,
    #[serde(default)]
    pub stack: Box<[MirStackFrame]>,
    #[serde(skip)]
    control: Option<Box<ControlTransfer>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MirStackFrame {
    pub function: String,
    pub expr_id: Option<usize>,
    pub span: Option<MirSpan>,
}

impl MirDiagnostic {
    /// ソース上の位置をまだ持たない MIR 診断を組み立てる。
    pub fn new(code: impl Into<Box<str>>, message: impl Into<Box<str>>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            function: None,
            expr_id: None,
            span: None,
            details: BTreeMap::new(),
            stack: Vec::new().into_boxed_slice(),
            control: None,
        }
    }

    fn with_detail(mut self, key: impl Into<String>, value: impl Into<JsonValue>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }
}

#[derive(Clone, Debug)]
pub struct ResourceBudget {
    pub max_steps: u64,
    pub max_cleanup_steps: u64,
    pub max_call_depth: usize,
    pub max_allocation_bytes: u64,
    pub wall_time: Duration,
    pub cleanup_wall_time: Duration,
}

impl Default for ResourceBudget {
    fn default() -> Self {
        Self {
            max_steps: 1_000_000,
            max_cleanup_steps: 100_000,
            max_call_depth: 256,
            max_allocation_bytes: 256 * 1024 * 1024,
            wall_time: Duration::from_secs(30),
            cleanup_wall_time: Duration::from_secs(5),
        }
    }
}

impl ResourceBudget {
    /// Seals the budget actually enforced by the MIR interpreter into the shared wire artifact.
    pub fn contract(
        &self,
        authority: &reml_contracts::resource_cost::ResourceCostAuthorityArtifact,
    ) -> Result<reml_contracts::resource_cost::RuntimeResourceBudgetArtifact, String> {
        let max_call_depth = u64::try_from(self.max_call_depth)
            .map_err(|_| "resource call depth exceeds u64".to_string())?;
        let wall_time_ns = u64::try_from(self.wall_time.as_nanos())
            .map_err(|_| "resource wall time exceeds u64 nanoseconds".to_string())?;
        let cleanup_wall_time_ns = u64::try_from(self.cleanup_wall_time.as_nanos())
            .map_err(|_| "cleanup wall time exceeds u64 nanoseconds".to_string())?;
        reml_contracts::resource_cost::RuntimeResourceBudgetArtifact::seal(
            authority,
            reml_contracts::execution::ExecutionEngineId::Mir,
            self.max_steps,
            self.max_cleanup_steps,
            max_call_depth,
            self.max_allocation_bytes,
            wall_time_ns,
            cleanup_wall_time_ns,
        )
        .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ResourceUsage {
    pub steps: u64,
    pub cleanup_steps: u64,
    pub peak_call_depth: usize,
    pub allocation_count: u64,
    pub allocation_bytes: u64,
    pub operation_count: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ResourceLeakSummary {
    pub io_handles: usize,
    pub pending_tasks: usize,
    pub task_scopes: usize,
    pub streams: usize,
    pub channels: usize,
    pub actor_systems: usize,
    pub actors: usize,
}

impl ResourceLeakSummary {
    pub fn is_empty(&self) -> bool {
        self.io_handles == 0
            && self.pending_tasks == 0
            && self.task_scopes == 0
            && self.streams == 0
            && self.channels == 0
            && self.actor_systems == 0
            && self.actors == 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceEventKind {
    Enter,
    Leave,
    Call,
    Return,
    Breakpoint,
    HostOperation,
    Cleanup,
    Panic,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TraceEvent {
    pub sequence: u64,
    pub kind: TraceEventKind,
    pub function: String,
    pub expr_id: Option<usize>,
    pub span: Option<MirSpan>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DebugOptions {
    pub trace: bool,
    pub max_trace_events: usize,
    pub break_expr_ids: BTreeSet<usize>,
    pub source_breakpoints: Vec<SourceBreakpoint>,
    /// Read-only condition that stops execution only when the displayed local value in the current frame matches.
    pub conditional_breakpoints: Vec<ConditionalBreakpoint>,
    pub step_mode: DebugStepMode,
    pub step_reference_depth: usize,
    pub controller: Option<DebugController>,
}

impl Default for DebugOptions {
    fn default() -> Self {
        Self {
            trace: false,
            max_trace_events: 10_000,
            break_expr_ids: BTreeSet::new(),
            source_breakpoints: Vec::new(),
            conditional_breakpoints: Vec::new(),
            step_mode: DebugStepMode::Continue,
            step_reference_depth: 1,
            controller: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionalBreakpoint {
    pub expr_id: usize,
    pub local: String,
    pub equals: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceBreakpoint {
    pub path: String,
    pub line: u32,
    pub condition: Option<ReadOnlyCondition>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadOnlyCondition {
    pub local: String,
    pub equals: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SourceLocation {
    pub path: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugStepMode {
    #[default]
    Continue,
    Into,
    Over,
    Out,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LocalSnapshot {
    pub name: String,
    pub value: String,
    pub children: Vec<LocalSnapshot>,
}

fn snapshot_value(name: String, value: &MirValue) -> LocalSnapshot {
    let sequence_children = |values: &[MirValue]| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| snapshot_value(index.to_string(), value))
            .collect()
    };
    let entry_children = |entries: &[(MirValue, MirValue)]| {
        entries
            .iter()
            .enumerate()
            .map(|(index, (key, value))| LocalSnapshot {
                name: index.to_string(),
                value: format!("{}: {}", key.display(), value.display()),
                children: vec![
                    snapshot_value("key".into(), key),
                    snapshot_value("value".into(), value),
                ],
            })
            .collect()
    };
    let children = match value {
        MirValue::Tuple(values) | MirValue::Array(values) | MirValue::Set(values) => {
            sequence_children(values)
        }
        MirValue::Vector(values) => sequence_children(&values.borrow()),
        MirValue::Map(entries) => entry_children(entries),
        MirValue::Table(entries) => entries
            .read(|entries| entry_children(entries))
            .unwrap_or_default(),
        MirValue::Iter(IterValue {
            source: IterSource::Values(values),
            ..
        }) => values
            .iter()
            .enumerate()
            .map(|(index, value)| snapshot_value(index.to_string(), value))
            .collect(),
        MirValue::Record(values) => values
            .iter()
            .map(|(name, value)| snapshot_value(name.clone(), value))
            .collect(),
        MirValue::Constructor { args, .. } => args
            .iter()
            .enumerate()
            .map(|(index, value)| snapshot_value(index.to_string(), value))
            .collect(),
        _ => Vec::new(),
    };
    LocalSnapshot {
        name,
        value: value.display(),
        children,
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct BreakpointSnapshot {
    pub function: String,
    pub expr_id: usize,
    pub span: Option<MirSpan>,
    pub source: Option<SourceLocation>,
    pub stack: Vec<MirStackFrame>,
    pub locals: Vec<LocalSnapshot>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugResumeAction {
    Continue,
    StepInto,
    StepOver,
    StepOut,
    Terminate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugStopReason {
    Breakpoint,
    Step,
    Pause,
    Entry,
}

#[derive(Clone, Debug)]
pub struct DebugStopEvent {
    pub reason: DebugStopReason,
    pub snapshot: BreakpointSnapshot,
    pub history_sequence: Option<u64>,
}

#[derive(Debug, Default)]
struct DebugControlState {
    resume: Option<DebugResumeAction>,
    pause_requested: bool,
}

#[derive(Clone, Debug)]
pub struct DebugController {
    state: Arc<(Mutex<DebugControlState>, Condvar)>,
    events: mpsc::Sender<DebugStopEvent>,
    history: Option<Arc<Mutex<debug::History>>>,
}

mod test_io;
pub use test_io::{TestIoBehavior, TestIoFixture, TestIoOperation};

#[derive(Clone, Debug)]
pub enum HostMode {
    Normal {
        environment: BTreeMap<String, String>,
    },
    Deterministic {
        unix_time_ns: i128,
        monotonic_ns: i128,
        random_state: u64,
        files: BTreeMap<String, Vec<u8>>,
        environment: BTreeMap<String, String>,
        io_fixture: Option<BTreeMap<TestIoOperation, TestIoBehavior>>,
    },
    Deny,
}

impl HostMode {
    pub fn deterministic(seed: u64) -> Self {
        Self::deterministic_with_environment(seed, BTreeMap::new())
    }

    pub fn deterministic_with_environment(
        seed: u64,
        mut environment: BTreeMap<String, String>,
    ) -> Self {
        let temp_root = format!("/virtual/reml-test/{seed:016x}");
        environment
            .entry("TMPDIR".to_string())
            .or_insert_with(|| temp_root.clone());
        environment
            .entry("REML_TEST_TEMP_ROOT".to_string())
            .or_insert(temp_root);
        Self::Deterministic {
            unix_time_ns: 1_700_000_000_000_000_000,
            monotonic_ns: 0,
            random_state: seed,
            files: BTreeMap::new(),
            environment,
            io_fixture: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InterpreterOptions {
    pub profile: ExecutionProfileId,
    pub capabilities: BTreeSet<String>,
    /// 明示的な付与 Stage。`capabilities` に含まれる ID は、省略時に Stable として扱う。
    pub capability_stages: BTreeMap<String, CapabilityStage>,
    /// Source program arguments returned by `argv()`, separate from the interpreter host's own arguments.
    pub program_args: Vec<String>,
    /// Stable case ID for rerunning one property, table, or fuzz test case.
    pub test_case_id: Option<String>,
    pub budget: ResourceBudget,
    pub resource_baselines: reml_contracts::resource_limits::ResourceBaselines,
    pub debug: DebugOptions,
    pub host: HostMode,
    pub cancellation: Arc<AtomicBool>,
}

impl InterpreterOptions {
    /// 同じ ID を複数回付与した場合は、最も成熟した Stage を採用する。
    pub fn grant_capability(&mut self, id: String, stage: CapabilityStage) {
        let stage = self.capability_stage(&id).map_or(stage, |current| current.max(stage));
        self.capabilities.insert(id.clone());
        self.capability_stages.insert(id, stage);
    }

    fn capability_stage(&self, id: &str) -> Option<CapabilityStage> {
        self.capabilities.contains(id).then(|| {
            self.capability_stages.get(id).copied().unwrap_or(CapabilityStage::Stable)
        })
    }
}

impl Default for InterpreterOptions {
    fn default() -> Self {
        Self {
            profile: ExecutionProfileId::Normal,
            capabilities: BTreeSet::new(),
            capability_stages: BTreeMap::new(),
            program_args: Vec::new(),
            test_case_id: None,
            budget: ResourceBudget::default(),
            resource_baselines: Default::default(),
            debug: DebugOptions::default(),
            host: HostMode::Deny,
            cancellation: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct InterpreterOutcome {
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lexer_observation: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cst_observation: Option<JsonValue>,
    pub exit_status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub diagnostic: Option<MirDiagnostic>,
    pub usage: ResourceUsage,
    pub resource_leaks: ResourceLeakSummary,
    pub operations: Vec<MirOperationEvent>,
    pub emitted_diagnostics: Vec<JsonValue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resource_audit: Vec<JsonValue>,
    pub assertions: Vec<MirAssertionEvent>,
    pub advanced_test_events: Vec<JsonValue>,
    pub trace: Vec<TraceEvent>,
    pub breakpoints: Vec<BreakpointSnapshot>,
    pub profile: ExecutionProfileId,
    pub interpreter_version: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MirAssertionEvent {
    pub kind: &'static str,
    pub passed: bool,
    pub expression_kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<reml_mir::MirSpan>,
}

fn bounded_assertion_projection(value: &MirValue) -> (String, bool) {
    const LIMIT: usize = 1024;
    let rendered = value.display();
    if rendered.len() <= LIMIT {
        return (rendered, false);
    }
    let mut end = LIMIT;
    while !rendered.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}…", &rendered[..end]), true)
}

fn lexer_output_observation(value: &MirValue) -> Option<JsonValue> {
    let MirValue::LexerOutput(output) = value else {
        return None;
    };
    let mut expected_start = 0_usize;
    let mut token_count = 0_u64;
    let mut render_identical = true;
    for token in output.lossless_tokens() {
        let lexeme_span = token.lexeme_span();
        token_count = token_count.saturating_add(1);
        if lexeme_span.start != expected_start || lexeme_span.end < lexeme_span.start {
            render_identical = false;
        }
        expected_start = lexeme_span.end;
    }
    render_identical &= expected_start == output.source().len();
    let diagnostic = output.diagnostics.first();
    let memory = output.memory_attribution();
    let offset = diagnostic
        .and_then(|diagnostic| diagnostic.span.as_ref())
        .map_or(expected_start, |span| span.start.byte);
    Some(serde_json::json!({
        "schema": "reml.std.parse.lexer-observation/1",
        "status": if output.complete && output.diagnostics.is_empty() { "success" } else { "failure" },
        "offset": offset,
        "consumed": offset > 0,
        "token_count": token_count,
        "render_identical": render_identical,
        "diagnostic_code": diagnostic.map_or("none", |diagnostic| diagnostic.code.as_str()),
        "diagnostic_count": output.diagnostics.len(),
        "memory": memory,
    }))
}

fn cst_output_observation(value: &MirValue) -> Option<JsonValue> {
    fn green_node_count(node: &GreenNode) -> u64 {
        1 + node
            .children
            .iter()
            .filter_map(|child| match child {
                GreenElement::Node(node) => Some(green_node_count(node)),
                GreenElement::Token(_) => None,
            })
            .sum::<u64>()
    }

    if let MirValue::Cst(tree) = value {
        let offset = tree.root.span.end;
        return Some(serde_json::json!({
            "schema": "reml.std.parse.cst-observation/1",
            "status": "success",
            "offset": offset,
            "consumed": offset > 0,
            "node_count": green_node_count(&tree.root),
            "render_identical": tree.source.len() == offset,
            "diagnostic_code": "none",
            "diagnostic_count": 0,
        }));
    }

    fn child_nodes(value: &MirValue) -> u64 {
        let MirValue::Array(children) = value else {
            return 0;
        };
        children
            .iter()
            .map(|child| {
                let MirValue::Record(fields) = child else {
                    return 0;
                };
                fields
                    .get("children")
                    .map_or(0, |children| 1 + child_nodes(children))
            })
            .sum()
    }

    let MirValue::Record(fields) = value else {
        return None;
    };
    let MirValue::String(source) = fields.get("source")? else {
        return None;
    };
    let MirValue::Record(span) = fields.get("span")? else {
        return None;
    };
    let MirValue::Record(end) = span.get("end")? else {
        return None;
    };
    let offset = match end.get("byte")? {
        MirValue::Int(value) => usize::try_from(*value).ok()?,
        _ => return None,
    };
    let node_count = 1 + fields.get("children").map_or(0, child_nodes);
    Some(serde_json::json!({
        "schema": "reml.std.parse.cst-observation/1",
        "status": "success",
        "offset": offset,
        "consumed": offset > 0,
        "node_count": node_count,
        "render_identical": source.len() == offset,
        "diagnostic_code": "none",
        "diagnostic_count": 0,
    }))
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MirOperationEvent {
    pub sequence: u64,
    pub operation_path: String,
    pub engine: &'static str,
    pub stage: &'static str,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_count: Option<usize>,
}

#[derive(Debug)]
struct ExecutableFunction {
    wire: MirFunctionEnvelope<MirWireExpr>,
    expr_indices: HashMap<usize, usize>,
    native_io_methods: HashMap<usize, NativeIoMethod>,
}

#[derive(Debug)]
pub struct ExecutableMirProgram {
    audio_operation: Option<(reml_contracts::stdlib::v3::GraphicsProfileProvider, MirAudioOperation)>,
    functions: Vec<ExecutableFunction>,
    memory_layout_values: HashMap<String, u64>,
    c_struct_layout_values: HashMap<String, CStructDescription>,
    c_structs: Vec<reml_contracts::target_layout::c_struct::CStructDeclaration>,
    function_indices: HashMap<String, usize>,
    active_pattern_indices: HashMap<String, (usize, MirActivePatternKind, MirActiveReturnCarrier)>,
    module_bindings: Vec<MirModuleBinding>,
    sum_variants: HashMap<String, HashSet<String>>,
    debug: Option<MirDebugInfo>,
    run_config: Option<JsonValue>,
    execution_graphs: HashMap<String, ValidatedExecutionGraph>,
    used_single_use_graphs: RefCell<HashSet<String>>,
}

fn plan_value_to_mir(value: PlanValue) -> Result<MirValue, PlanCallbackError> {
    match value {
        PlanValue::Unit => Ok(MirValue::Unit),
        PlanValue::Bool(value) => Ok(MirValue::Bool(value)),
        PlanValue::Char(value) => Ok(MirValue::Char(value)),
        PlanValue::Int(value) => Ok(MirValue::Int(value.into())),
        PlanValue::Float(value) => Ok(MirValue::Float(value)),
        PlanValue::Text(value) => Ok(MirValue::String(value.to_string())),
        PlanValue::Bytes(values) => Ok(MirValue::ByteBuffer(values.into())),
        PlanValue::Tuple(values) => values
            .into_iter()
            .map(plan_value_to_mir)
            .collect::<Result<Vec<_>, _>>()
            .map(MirValue::Tuple),
        PlanValue::List(values) => values
            .into_iter()
            .map(plan_value_to_mir)
            .collect::<Result<Vec<_>, _>>()
            .map(MirValue::Array),
        PlanValue::Record(values) => values
            .into_iter()
            .map(|(key, value)| plan_value_to_mir(value).map(|value| (key, value)))
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(MirValue::Record),
        PlanValue::Variant { tag, values } => values
            .into_iter()
            .map(plan_value_to_mir)
            .collect::<Result<Vec<_>, _>>()
            .map(|args| MirValue::Constructor { name: tag, args }),
        PlanValue::Opaque { .. } => Err(PlanCallbackError {
            code: "parse.plan.opaque_value_unresolved".into(),
            message: "opaque plan value requires an engine-local value store".into(),
        }),
    }
}

fn mir_value_to_plan(value: MirValue) -> Result<PlanValue, PlanCallbackError> {
    match value {
        MirValue::Unit => Ok(PlanValue::Unit),
        MirValue::Bool(value) => Ok(PlanValue::Bool(value)),
        MirValue::Char(value) => Ok(PlanValue::Char(value)),
        MirValue::Int(value) => {
            i64::try_from(value)
                .map(PlanValue::Int)
                .map_err(|_| PlanCallbackError {
                    code: "parse.plan.callback_integer_out_of_range".into(),
                    message: "MIR callback returned an integer outside i64".into(),
                })
        }
        MirValue::UInt(value) => {
            i64::try_from(value)
                .map(PlanValue::Int)
                .map_err(|_| PlanCallbackError {
                    code: "parse.plan.callback_integer_out_of_range".into(),
                    message: "MIR callback returned an unsigned integer outside i64".into(),
                })
        }
        MirValue::Float(value) => Ok(PlanValue::Float(value)),
        MirValue::String(value) => Ok(PlanValue::Text(value.into())),
        MirValue::SharedString(value) => Ok(PlanValue::Text(Arc::from(value.as_str()))),
        MirValue::ByteBuffer(value) => Ok(PlanValue::Bytes(value.0.to_vec())),
        MirValue::Tuple(values) => values
            .into_iter()
            .map(mir_value_to_plan)
            .collect::<Result<Vec<_>, _>>()
            .map(PlanValue::Tuple),
        MirValue::Array(values) => values
            .into_iter()
            .map(mir_value_to_plan)
            .collect::<Result<Vec<_>, _>>()
            .map(PlanValue::List),
        MirValue::Record(values) => values
            .into_iter()
            .map(|(key, value)| mir_value_to_plan(value).map(|value| (key, value)))
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(PlanValue::Record),
        MirValue::Constructor { name, args } => args
            .into_iter()
            .map(mir_value_to_plan)
            .collect::<Result<Vec<_>, _>>()
            .map(|values| PlanValue::Variant { tag: name, values }),
        MirValue::Utf8Decoder(_)
        | MirValue::AudioHandle(_)
        | MirValue::IoHandle(_)
        | MirValue::DirectoryRoot(_)
        | MirValue::SyncResource(_)
        | MirValue::SyncGuard(_)
        | MirValue::ParseContinuation(_)
        | MirValue::TaskCancellation(_)
        | MirValue::ChannelEndpoint(_)
        | MirValue::ChannelMetricsHandle(_)
        | MirValue::ActorReply(_)
        | MirValue::MovedSyncOwner
        | MirValue::UniqueBox(_)
        | MirValue::Map(_)
        | MirValue::Table(_)
        | MirValue::Ref(_)
        | MirValue::ArrayPlace(_)
        | MirValue::SumPlace(_)
        | MirValue::Rng(_)
        | MirValue::Slot(_)
        | MirValue::Buffer(_)
        | MirValue::Queue(_)
        | MirValue::ReadView(_)
        | MirValue::Set(_)
        | MirValue::Vector(_)
        | MirValue::Iter(_)
        | MirValue::Generator(_)
        | MirValue::Parser(_)
        | MirValue::ParserMethod { .. }
        | MirValue::Lexer(_)
        | MirValue::Json(_)
        | MirValue::LexerOutput(_)
        | MirValue::Cst(_)
        | MirValue::Closure(_) => Err(PlanCallbackError {
            code: "parse.plan.callback_value_unsupported".into(),
            message: "MIR callback returned a value outside the parser-plan value contract".into(),
        }),
    }
}

struct MirPlanCallbackHost<'machine, 'program> {
    machine: &'machine mut Machine<'program>,
    closures: BTreeMap<String, ClosureValue>,
}

impl MirPlanCallbackHost<'_, '_> {
    fn callback_result_to_plan(&mut self, value: MirValue) -> Result<PlanValue, PlanCallbackError> {
        if let MirValue::Closure(closure) = value {
            let identity = format!(
                "mir-dynamic-{}-{}-{}",
                closure.generation, closure.function, closure.body
            );
            self.closures.insert(identity.clone(), closure);
            return Ok(PlanValue::Opaque {
                identity,
                capability: "parse.callback.mir_closure".into(),
            });
        }
        mir_value_to_plan(value)
    }
}

impl CallbackHost for MirPlanCallbackHost<'_, '_> {
    fn invoke(
        &mut self,
        callback: &PlanCallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, PlanCallbackError> {
        if let PlanCallbackRef::OpaqueClosure { identity, .. } = callback {
            let closure =
                self.closures
                    .get(identity)
                    .cloned()
                    .ok_or_else(|| PlanCallbackError {
                        code: "parse.plan.callback_unresolved".into(),
                        message: format!("MIR parser closure is unresolved: {identity}"),
                    })?;
            let argument = plan_value_to_mir(value)?;
            let result =
                self.machine
                    .call_closure(closure, vec![argument])
                    .map_err(|diagnostic| PlanCallbackError {
                        code: diagnostic.code.into_string(),
                        message: diagnostic.message.into_string(),
                    })?;
            return self.callback_result_to_plan(result);
        }
        let PlanCallbackRef::Named { symbol, .. } = callback else {
            unreachable!("callback variants are exhaustively handled")
        };
        let symbol = symbol.strip_prefix("@callable:").unwrap_or(symbol);
        let index = self
            .machine
            .program
            .function_indices
            .get(symbol)
            .copied()
            .ok_or_else(|| PlanCallbackError {
                code: "parse.plan.callback_unresolved".into(),
                message: format!("MIR callback is unresolved: {symbol}"),
            })?;
        let argument = plan_value_to_mir(value)?;
        let result = self
            .machine
            .call_function(index, vec![argument])
            .map_err(|diagnostic| PlanCallbackError {
                code: diagnostic.code.into_string(),
                message: diagnostic.message.into_string(),
            })?;
        self.callback_result_to_plan(result)
    }

    fn invoke_dynamic(
        &mut self,
        callable: PlanValue,
        arguments: Vec<PlanValue>,
    ) -> Result<PlanValue, PlanCallbackError> {
        if let PlanValue::Text(symbol) = &callable {
            if symbol.as_ref() == "@builtin:unit_binary" {
                return if arguments.len() == 2 {
                    Ok(PlanValue::Unit)
                } else {
                    Err(PlanCallbackError {
                        code: "parse.plan.dynamic_callback_arity_mismatch".into(),
                        message: "unit binary operator requires two arguments".into(),
                    })
                };
            }
            if let Some(symbol) = symbol.strip_prefix("@callable:") {
                let index = self
                    .machine
                    .program
                    .function_indices
                    .get(symbol)
                    .copied()
                    .ok_or_else(|| PlanCallbackError {
                        code: "parse.plan.callback_unresolved".into(),
                        message: format!("MIR dynamic parser function is unresolved: {symbol}"),
                    })?;
                let arguments = arguments
                    .into_iter()
                    .map(plan_value_to_mir)
                    .collect::<Result<Vec<_>, _>>()?;
                let result =
                    self.machine
                        .call_function(index, arguments)
                        .map_err(|diagnostic| PlanCallbackError {
                            code: diagnostic.code.into_string(),
                            message: diagnostic.message.into_string(),
                        })?;
                return self.callback_result_to_plan(result);
            }
        }
        let PlanValue::Opaque {
            identity,
            capability,
        } = callable
        else {
            return Err(PlanCallbackError {
                code: "parse.plan.dynamic_callback_type_mismatch".into(),
                message: "chain operator parser must return a callable closure".into(),
            });
        };
        if capability != "parse.callback.mir_closure" {
            return Err(PlanCallbackError {
                code: "parse.plan.dynamic_callback_capability_mismatch".into(),
                message: format!("unsupported dynamic callback capability: {capability}"),
            });
        }
        let closure = self
            .closures
            .get(&identity)
            .cloned()
            .ok_or_else(|| PlanCallbackError {
                code: "parse.plan.callback_unresolved".into(),
                message: format!("MIR dynamic parser closure is unresolved: {identity}"),
            })?;
        let arguments = arguments
            .into_iter()
            .map(plan_value_to_mir)
            .collect::<Result<Vec<_>, _>>()?;
        let result = self
            .machine
            .call_closure(closure, arguments)
            .map_err(|diagnostic| PlanCallbackError {
                code: diagnostic.code.into_string(),
                message: diagnostic.message.into_string(),
            })?;
        self.callback_result_to_plan(result)
    }
}

#[cfg(test)]
mod tests;
