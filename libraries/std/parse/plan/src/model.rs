//! Serialized model for versioned plans, nodes, values, and execution and verification limits.
//! Preserves Serde fields, order, and defaults without evaluation state or host calls.

use crate::{lexer, PlanDiagnostic};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct NodeId(pub u32);

impl NodeId {
    pub(super) fn index(self) -> Option<usize> {
        usize::try_from(self.0).ok()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ParserPlan {
    pub version: u16,
    pub root: NodeId,
    pub nodes: Vec<PlanNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<PlanValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_map: Vec<NodeSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_limits: Option<PlanResourceLimits>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Rule table that represents recursive grammars without recursively expanding nodes.
///
/// Existing `ParserPlan` v1 plans are still readable as nonrecursive plans. A separately versioned
/// envelope prevents older readers from treating recursive references as ordinary nodes.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct RuleParserPlan {
    pub version: u16,
    pub entry_rule: RuleId,
    pub input_kind: InputKind,
    pub plan: ParserPlan,
    pub rules: Vec<ParserRule>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct RuleId(pub u32);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ParserRule {
    pub id: RuleId,
    pub name: String,
    pub input_kind: InputKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<NodeId>,
    #[serde(default)]
    pub output: ValueKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback: Option<CallbackRef>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RuleFixedPointAnalysis {
    pub rule: RuleId,
    pub name: String,
    pub nullable: bool,
    pub leading_rule_refs: Vec<RuleId>,
    pub first_text_literals: Vec<String>,
    pub first_unknown: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RulePlanAnalysisReport {
    pub schema: String,
    pub rules: Vec<RuleFixedPointAnalysis>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct NodeSource {
    pub node: NodeId,
    pub source_id: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlanResourceLimits {
    pub max_input_bytes: Option<usize>,
    pub max_steps: Option<u64>,
    pub max_call_depth: Option<usize>,
    pub max_diagnostics: Option<usize>,
    pub max_repeat_items: Option<usize>,
    pub max_expected_items: Option<usize>,
    pub max_context_depth: Option<usize>,
    pub max_recovery_scan: Option<usize>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PlanNode {
    RuleRef {
        rule: RuleId,
    },
    Literal {
        text: String,
    },
    NestedDelimited {
        open: String,
        close: String,
    },
    /// A name: a letter or `_`, followed by letters, digits, or `_`.
    Identifier,
    /// A comment from `prefix` through the next newline or the end of input.
    LineComment {
        prefix: String,
    },
    /// A comment from `open` through the first `close`, without nesting.
    BlockComment {
        open: String,
        close: String,
    },
    CaseInsensitiveLiteral {
        text: String,
    },
    ByteAny,
    ByteLiteral {
        byte: u8,
    },
    ByteRange {
        min: u8,
        max: u8,
    },
    TakeBytes {
        length: u32,
    },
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
        #[serde(default)]
        order: BitOrder,
        #[serde(default)]
        require_zero_padding: bool,
    },
    BitPattern {
        bytes: Vec<u8>,
        width: u8,
        #[serde(default)]
        order: BitOrder,
    },
    Varint {
        max_bytes: u8,
        #[serde(default)]
        output: VarintOutput,
    },
    ZigZag {
        max_bytes: u8,
    },
    Magic {
        bytes: Vec<u8>,
    },
    Crc32 {
        payload_length: u32,
        #[serde(default)]
        endian: Endianness,
    },
    RemainingBytes,
    LengthPrefixed {
        prefix_width: u8,
        endian: Endianness,
        max_length: u64,
        child: NodeId,
    },
    Integer {
        radix: u8,
        #[serde(default)]
        output: IntegerOutput,
    },
    Item,
    CharSet {
        chars: String,
        #[serde(default)]
        negated: bool,
    },
    Satisfy {
        callback: CallbackRef,
        expected: String,
    },
    TokenAny,
    TokenKind {
        kind: u32,
    },
    TokenLexeme {
        text: String,
    },
    TokenViewAny,
    TokenViewKind {
        kind: u32,
    },
    TokenViewLexeme {
        text: String,
    },
    TokenDecode {
        child: NodeId,
        callback: CallbackRef,
    },
    TokenPosition,
    Boundary {
        kind: TextBoundary,
    },
    LineEnding,
    Column,
    Indent {
        column: u32,
        relation: IndentRelation,
    },
    Layout {
        profile: LayoutProfile,
    },
    LayoutToken {
        profile: LayoutProfile,
        token: String,
    },
    Peek,
    Whitespace {
        class: WhitespaceClass,
        min: u32,
    },
    TakeText {
        bytes: u32,
    },
    TakeCodepoints {
        count: u32,
    },
    TakeWhile {
        callback: CallbackRef,
        min: u32,
    },
    Till {
        end: NodeId,
    },
    SyncTo {
        sync: NodeId,
    },
    Grapheme,
    UnicodeClass {
        property: String,
        value: String,
        ranges: Vec<lexer::ScalarRange>,
    },
    ForbidBidiControls,
    Float,
    IntegerAuto,
    StringLiteral {
        kind: StringLiteralKind,
    },
    CharLiteral,
    Position,
    Value {
        value: PlanValue,
    },
    Fail {
        diagnostic: Box<PlanDiagnostic>,
    },
    Constant {
        index: u32,
    },
    Then {
        left: NodeId,
        right: NodeId,
    },
    SkipLeft {
        left: NodeId,
        right: NodeId,
    },
    SkipRight {
        left: NodeId,
        right: NodeId,
    },
    Choice {
        alternatives: Vec<NodeId>,
    },
    Attempt {
        child: NodeId,
    },
    Optional {
        child: NodeId,
    },
    Lookahead {
        child: NodeId,
    },
    NotFollowedBy {
        child: NodeId,
        expected: String,
    },
    Commit,
    Cut {
        child: NodeId,
    },
    Label {
        child: NodeId,
        expected: String,
    },
    Context {
        child: NodeId,
        name: String,
    },
    Map {
        child: NodeId,
        callback: CallbackRef,
    },
    Repeat {
        child: NodeId,
        min: u32,
        max: Option<u32>,
        /// `skip_many` and related nodes avoid retaining a list proportional to the input size because they never inspect element values.
        discard: bool,
    },
    ManyTill {
        item: NodeId,
        end: NodeId,
    },
    Chain {
        term: NodeId,
        operator: NodeId,
        associativity: ChainAssociativity,
    },
    UnaryOperators {
        term: NodeId,
        prefix: Option<NodeId>,
        postfix: Option<NodeId>,
    },
    TernaryOperators {
        term: NodeId,
        head: NodeId,
        branches: Vec<TernaryBranch>,
    },
    Separated {
        item: NodeId,
        separator: NodeId,
        min: u32,
        allow_trailing: bool,
    },
    RecoverDefault {
        child: NodeId,
        until: NodeId,
        value: PlanValue,
        context: Vec<Arc<str>>,
        #[serde(default)]
        strategy: RecoveryStrategy,
    },
    RecoverBlock {
        child: NodeId,
        open: NodeId,
        close: NodeId,
        value: PlanValue,
        context: Vec<Arc<str>>,
    },
    Eof,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegerOutput {
    Text,
    #[default]
    Int,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Endianness {
    Little,
    #[default]
    Big,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BitOrder {
    #[default]
    MsbFirst,
    LsbFirst,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VarintOutput {
    #[default]
    Int,
    Wide,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBoundary {
    BeginningOfLine,
    EndOfLine,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WhitespaceClass {
    Any,
    Horizontal,
    Vertical,
}

impl WhitespaceClass {
    pub fn matches(self, value: char, ascii_only: bool) -> bool {
        match self {
            Self::Any if ascii_only => value.is_ascii_whitespace(),
            Self::Any => value.is_whitespace(),
            Self::Horizontal => matches!(value, ' ' | '\t'),
            Self::Vertical => matches!(value, '\r' | '\n'),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IndentRelation {
    Equal,
    Greater,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainAssociativity {
    Left,
    Right,
    NonAssociative,
    /// 演算子パーサーが結合規則の番号と関数の組を返す。
    OperatorTagged,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct TernaryBranch {
    pub middle: NodeId,
    pub build: NodeId,
}

impl ChainAssociativity {
    pub const GROUPING_NOTE: &str = "括弧で演算のまとまりを明示してください";

    pub fn from_operator_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::Left),
            1 => Some(Self::Right),
            2 => Some(Self::NonAssociative),
            _ => None,
        }
    }

    pub fn following_operator_error(self, following: Self) -> Option<(&'static str, &'static str)> {
        if self == Self::NonAssociative || following == Self::NonAssociative {
            Some((
                "parse.operator.non_associative_chain",
                "非結合の演算子は同じ優先順位の演算子と連鎖できません",
            ))
        } else if self != following {
            Some((
                "parse.operator.associativity_conflict",
                "同じ優先順位の演算子で左結合と右結合が衝突しています",
            ))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LayoutProfile {
    pub indent_token: String,
    pub dedent_token: String,
    pub newline_token: String,
    pub offside: bool,
    #[serde(default)]
    pub allow_mixed_tabs: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StringLiteralKind {
    Escaped,
    Raw { hashes: u32 },
    Multiline { dedent: bool },
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecoveryStrategy {
    #[default]
    SkipUntil,
    Insert {
        token: String,
    },
    Delete,
    Delimiter {
        open: String,
        close: String,
    },
}

impl PlanNode {
    /// 子ノードが返した演算子関数を実行時に呼び出すかを返す。
    pub fn requires_dynamic_callback(&self) -> bool {
        matches!(
            self,
            Self::Chain { .. } | Self::UnaryOperators { .. } | Self::TernaryOperators { .. }
        )
    }

    pub(super) fn children(&self) -> Vec<NodeId> {
        match self {
            Self::Then { left, right }
            | Self::SkipLeft { left, right }
            | Self::SkipRight { left, right } => vec![*left, *right],
            Self::Choice { alternatives } => alternatives.clone(),
            Self::Attempt { child }
            | Self::Optional { child }
            | Self::Lookahead { child }
            | Self::NotFollowedBy { child, .. }
            | Self::Cut { child }
            | Self::Label { child, .. }
            | Self::Context { child, .. }
            | Self::Map { child, .. }
            | Self::TokenDecode { child, .. }
            | Self::Repeat { child, .. }
            | Self::LengthPrefixed { child, .. }
            | Self::Till { end: child }
            | Self::SyncTo { sync: child } => vec![*child],
            Self::ManyTill { item, end } => vec![*item, *end],
            Self::Chain { term, operator, .. } => vec![*term, *operator],
            Self::UnaryOperators {
                term,
                prefix,
                postfix,
            } => {
                let mut children = vec![*term];
                children.extend(prefix.iter().chain(postfix).copied());
                children
            }
            Self::TernaryOperators {
                term,
                head,
                branches,
            } => {
                let mut children = vec![*term, *head];
                children.extend(
                    branches
                        .iter()
                        .flat_map(|branch| [branch.middle, branch.build]),
                );
                children
            }
            Self::Separated {
                item, separator, ..
            } => vec![*item, *separator],
            Self::RecoverDefault { child, until, .. } => vec![*child, *until],
            Self::RecoverBlock {
                child, open, close, ..
            } => vec![*child, *open, *close],
            Self::RuleRef { .. }
            | Self::Literal { .. }
            | Self::NestedDelimited { .. }
            | Self::Identifier
            | Self::LineComment { .. }
            | Self::BlockComment { .. }
            | Self::CaseInsensitiveLiteral { .. }
            | Self::ByteAny
            | Self::ByteLiteral { .. }
            | Self::ByteRange { .. }
            | Self::TakeBytes { .. }
            | Self::Unsigned { .. }
            | Self::Signed { .. }
            | Self::UnsignedWide { .. }
            | Self::BitFields { .. }
            | Self::BitPattern { .. }
            | Self::Varint { .. }
            | Self::ZigZag { .. }
            | Self::Magic { .. }
            | Self::Crc32 { .. }
            | Self::RemainingBytes
            | Self::Integer { .. }
            | Self::Item
            | Self::CharSet { .. }
            | Self::Satisfy { .. }
            | Self::TokenAny
            | Self::TokenKind { .. }
            | Self::TokenLexeme { .. }
            | Self::TokenViewAny
            | Self::TokenViewKind { .. }
            | Self::TokenViewLexeme { .. }
            | Self::TokenPosition
            | Self::Boundary { .. }
            | Self::LineEnding
            | Self::Column
            | Self::Indent { .. }
            | Self::Layout { .. }
            | Self::LayoutToken { .. }
            | Self::Peek
            | Self::Whitespace { .. }
            | Self::TakeText { .. }
            | Self::TakeCodepoints { .. }
            | Self::TakeWhile { .. }
            | Self::Grapheme
            | Self::UnicodeClass { .. }
            | Self::ForbidBidiControls
            | Self::Float
            | Self::IntegerAuto
            | Self::StringLiteral { .. }
            | Self::CharLiteral
            | Self::Position
            | Self::Commit
            | Self::Value { .. }
            | Self::Fail { .. }
            | Self::Constant { .. }
            | Self::Eof
            | Self::Unknown => Vec::new(),
        }
    }

    pub fn operation_name(&self) -> &'static str {
        match self {
            Self::RuleRef { .. } => "rule_ref",
            Self::Literal { .. } => "literal",
            Self::NestedDelimited { .. } => "nested_delimited",
            Self::Identifier => "identifier",
            Self::LineComment { .. } => "line_comment",
            Self::BlockComment { .. } => "block_comment",
            Self::CaseInsensitiveLiteral { .. } => "case_insensitive_literal",
            Self::ByteAny => "byte_any",
            Self::ByteLiteral { .. } => "byte_literal",
            Self::ByteRange { .. } => "byte_range",
            Self::TakeBytes { .. } => "take_bytes",
            Self::Unsigned { .. } => "unsigned",
            Self::Signed { .. } => "signed",
            Self::UnsignedWide { .. } => "unsigned_wide",
            Self::BitFields { .. } => "bit_fields",
            Self::BitPattern { .. } => "bit_pattern",
            Self::Varint { .. } => "varint",
            Self::ZigZag { .. } => "zig_zag",
            Self::Magic { .. } => "magic",
            Self::Crc32 { .. } => "crc32",
            Self::RemainingBytes => "remaining_bytes",
            Self::LengthPrefixed { .. } => "length_prefixed",
            Self::Integer { .. } => "integer",
            Self::Item => "item",
            Self::CharSet { .. } => "char_set",
            Self::Satisfy { .. } => "satisfy",
            Self::TokenAny => "token_any",
            Self::TokenKind { .. } => "token_kind",
            Self::TokenLexeme { .. } => "token_lexeme",
            Self::TokenViewAny => "token_view_any",
            Self::TokenViewKind { .. } => "token_view_kind",
            Self::TokenViewLexeme { .. } => "token_view_lexeme",
            Self::TokenDecode { .. } => "token_decode",
            Self::TokenPosition => "token_position",
            Self::Boundary { .. } => "boundary",
            Self::LineEnding => "line_ending",
            Self::Column => "column",
            Self::Indent { .. } => "indent",
            Self::Layout { .. } => "layout",
            Self::LayoutToken { .. } => "layout_token",
            Self::Peek => "peek",
            Self::Whitespace { .. } => "whitespace",
            Self::TakeText { .. } => "take_text",
            Self::TakeCodepoints { .. } => "take_codepoints",
            Self::TakeWhile { .. } => "take_while",
            Self::Till { .. } => "till",
            Self::SyncTo { .. } => "sync_to",
            Self::Grapheme => "grapheme",
            Self::UnicodeClass { .. } => "unicode_class",
            Self::ForbidBidiControls => "forbid_bidi_controls",
            Self::Float => "float",
            Self::IntegerAuto => "integer_auto",
            Self::StringLiteral { .. } => "string_literal",
            Self::CharLiteral => "char_literal",
            Self::Position => "position",
            Self::Value { .. } => "value",
            Self::Fail { .. } => "fail",
            Self::Constant { .. } => "constant",
            Self::Then { .. } => "then",
            Self::SkipLeft { .. } => "skip_left",
            Self::SkipRight { .. } => "skip_right",
            Self::Choice { .. } => "choice",
            Self::Attempt { .. } => "attempt",
            Self::Optional { .. } => "optional",
            Self::Lookahead { .. } => "lookahead",
            Self::NotFollowedBy { .. } => "not_followed_by",
            Self::Commit => "commit",
            Self::Cut { .. } => "cut",
            Self::Label { .. } => "label",
            Self::Context { .. } => "context",
            Self::Map { .. } => "map",
            Self::Repeat { .. } => "repeat",
            Self::ManyTill { .. } => "many_till",
            Self::Chain { .. } => "chain",
            Self::UnaryOperators { .. } => "unary_operators",
            Self::TernaryOperators { .. } => "ternary_operators",
            Self::Separated { .. } => "separated",
            Self::RecoverDefault { .. } => "recover_default",
            Self::RecoverBlock { .. } => "recover_block",
            Self::Eof => "eof",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Unit,
    Bool,
    Char,
    Int,
    Float,
    Text,
    Bytes,
    Tuple,
    List,
    Record,
    Variant,
    #[default]
    Any,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CallbackRef {
    Named {
        symbol: String,
        #[serde(default)]
        input: ValueKind,
        #[serde(default)]
        output: ValueKind,
    },
    OpaqueClosure {
        identity: String,
        capability: String,
        #[serde(default)]
        input: ValueKind,
        #[serde(default)]
        output: ValueKind,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum PlanValue {
    Unit,
    Bool(bool),
    Char(char),
    Int(i64),
    Float(f64),
    Text(Arc<str>),
    Bytes(Vec<u8>),
    Tuple(Vec<PlanValue>),
    List(Vec<PlanValue>),
    Record(BTreeMap<String, PlanValue>),
    Variant {
        tag: String,
        values: Vec<PlanValue>,
    },
    Opaque {
        identity: String,
        capability: String,
    },
}

impl PlanValue {
    pub fn kind(&self) -> ValueKind {
        match self {
            Self::Unit => ValueKind::Unit,
            Self::Bool(_) => ValueKind::Bool,
            Self::Char(_) => ValueKind::Char,
            Self::Int(_) => ValueKind::Int,
            Self::Float(_) => ValueKind::Float,
            Self::Text(_) => ValueKind::Text,
            Self::Bytes(_) => ValueKind::Bytes,
            Self::Tuple(_) => ValueKind::Tuple,
            Self::List(_) => ValueKind::List,
            Self::Record(_) => ValueKind::Record,
            Self::Variant { .. } => ValueKind::Variant,
            Self::Opaque { .. } => ValueKind::Any,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct VerifyLimits {
    pub max_nodes: usize,
    pub max_edges: usize,
    pub max_depth: usize,
    pub max_constants: usize,
    pub max_constant_bytes: usize,
    pub max_source_mappings: usize,
    #[serde(default)]
    pub capabilities: BTreeSet<String>,
}

impl Default for VerifyLimits {
    fn default() -> Self {
        Self {
            max_nodes: 65_536,
            max_edges: 262_144,
            max_depth: 4_096,
            max_constants: 65_536,
            max_constant_bytes: 16 * 1024 * 1024,
            max_source_mappings: 65_536,
            capabilities: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionLimits {
    pub max_input_bytes: usize,
    pub max_steps: u64,
    pub max_call_depth: usize,
    pub max_diagnostics: usize,
    pub max_repeat_items: usize,
    pub max_expected_items: usize,
    pub max_context_depth: usize,
    pub max_recovery_scan: usize,
    #[serde(skip, default = "unbounded_count")]
    pub max_backtracks: u64,
    #[serde(skip, default = "unbounded_entries")]
    pub max_memo_entries: usize,
    #[serde(skip, default = "unbounded_count")]
    pub max_ast_nodes: u64,
    #[serde(skip)]
    pub public_limits: Option<std::sync::Arc<crate::public_limits::PublicLimits>>,
    #[serde(default = "default_recovery_enabled")]
    pub recovery_enabled: bool,
    #[serde(default)]
    pub ascii_whitespace_only: bool,
}

const fn unbounded_count() -> u64 {
    u64::MAX
}

const fn unbounded_entries() -> usize {
    usize::MAX
}

const fn default_recovery_enabled() -> bool {
    true
}

impl Default for ExecutionLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_steps: 10_000_000,
            max_call_depth: 4_096,
            max_diagnostics: 1_024,
            max_repeat_items: 1_000_000,
            max_expected_items: 128,
            max_context_depth: 64,
            max_recovery_scan: 1024 * 1024,
            max_backtracks: unbounded_count(),
            max_memo_entries: unbounded_entries(),
            max_ast_nodes: unbounded_count(),
            public_limits: None,
            recovery_enabled: true,
            ascii_whitespace_only: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Text,
    Bytes,
    Tokens,
}
