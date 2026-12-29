//! Versioned MIR envelope shared by the frontend and backend.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use reml_api_ids::{EffectOpId, RuntimeCallId, StdApiId};

pub mod c_scalar;
pub mod collection_key;
pub mod extern_links;
pub mod native_io;

/// 直和型の書き込み借用を、一時的な読み取り借用に変える内部演算子。
pub const SUM_PLACE_READ: &str = "__reml_sum_place_read";

/// MIR schema family.
pub const MIR_SCHEMA_FAMILY: &str = "frontend-mir";
/// Current MIR schema version.
pub const MIR_SCHEMA_VERSION: &str = "frontend-mir/0.8";

pub const ITER_FOR_OPEN_SYMBOL: &str = "reml_iter_for_open_v1";
pub const ITER_FOR_NEXT_SYMBOL: &str = "reml_iter_for_next_v1";
/// Name of the current producer component.
pub const MIR_PRODUCER_NAME: &str = "reml-frontend";
/// Name of the MIR target contract expected by the backend.
pub const MIR_TARGET_CONTRACT_NAME: &str = "reml-backend-mir";
/// Version of the MIR target contract expected by the backend.
pub const MIR_TARGET_CONTRACT_VERSION: &str = "0.4";
/// Implicit Collector argument, named so it cannot collide with a source-level local binding.
pub const COLLECTOR_DICTIONARY_PARAMETER: &str = "__dict__Collector.witness";
/// plugin bootstrap payload version.
pub const MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION: &str = "reml.plugin.install-cache/1";
/// debug source attribution payload version.
pub const MIR_DEBUG_SCHEMA_VERSION: &str = "frontend-mir-debug/0.1";
/// 権限 ID と Stage を保持する要求の形式。
pub const MIR_CAPABILITY_REQUIREMENT_SCHEMA: &str = "reml.capability-requirement/2";
/// MIR の関数属性に残す権限要求の接頭辞。
pub const MIR_CAPABILITY_ATTRIBUTE_PREFIX: &str = "requires_capability:";
/// Structured representation of the current schema version.
pub const CURRENT_MIR_SCHEMA_VERSION: MirSchemaVersion = MirSchemaVersion { major: 0, minor: 8 };

/// `@requires_capability` と実行要求で照合する正準の権限 ID を検査する。
pub fn is_canonical_capability_id(value: &str) -> bool {
    value.split('.').all(|segment| {
        let mut bytes = segment.bytes();
        bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            && bytes.all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
            })
    })
}

/// 権限属性と MIR で照合する公開 Stage。宣言順は成熟度の低い順。
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CapabilityStage {
    Experimental,
    Beta,
    Stable,
}

impl CapabilityStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Experimental => "experimental",
            Self::Beta => "beta",
            Self::Stable => "stable",
        }
    }

    pub fn parse(stage: &str) -> Option<Self> {
        let stage = stage.trim();
        [Self::Experimental, Self::Beta, Self::Stable]
            .into_iter()
            .find(|candidate| stage.eq_ignore_ascii_case(candidate.as_str()))
    }
}

/// Audit information about the component that produced the MIR.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirProducer {
    pub name: String,
    pub version: String,
}

impl MirProducer {
    /// Creates producer metadata for the current frontend.
    pub fn frontend(version: impl Into<String>) -> Self {
        Self {
            name: MIR_PRODUCER_NAME.to_string(),
            version: version.into(),
        }
    }
}

/// Target contract supplied to the MIR reader.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirTargetContract {
    pub name: String,
    pub version: String,
}

impl MirTargetContract {
    /// Creates the contract for the current backend.
    pub fn current() -> Self {
        Self {
            name: MIR_TARGET_CONTRACT_NAME.to_string(),
            version: MIR_TARGET_CONTRACT_VERSION.to_string(),
        }
    }

    /// 名前と版を現行の読み込み契約に照合する。
    pub fn is_current(&self) -> bool {
        self.name == MIR_TARGET_CONTRACT_NAME && self.version == MIR_TARGET_CONTRACT_VERSION
    }
}

/// Minimal MIR envelope header shared by the frontend and backend.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirEnvelopeHeader {
    #[serde(default)]
    pub schema_version: Option<String>,
    #[serde(default)]
    pub producer: Option<MirProducer>,
    #[serde(default)]
    pub target_contract: Option<MirTargetContract>,
    #[serde(default)]
    pub module: Option<String>,
    #[serde(default)]
    pub diagnostics_metadata: BTreeMap<String, String>,
}

impl MirEnvelopeHeader {
    /// Creates the header emitted by the current frontend.
    pub fn current_frontend(producer_version: impl Into<String>) -> Self {
        Self {
            schema_version: Some(MIR_SCHEMA_VERSION.to_string()),
            producer: Some(MirProducer::frontend(producer_version)),
            target_contract: Some(MirTargetContract::current()),
            module: None,
            diagnostics_metadata: BTreeMap::new(),
        }
    }

    /// Determines the schema version's compatibility category.
    pub fn compatibility(&self) -> Result<MirSchemaCompatibility, MirSchemaVersionError> {
        classify_mir_schema_version(self.schema_version.as_deref())
    }
}

/// Primitive type tokens shared by the pilot implementation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirPrimitiveType {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Char,
    String,
    Pointer,
}

impl TryFrom<&str> for MirPrimitiveType {
    type Error = MirPilotSubsetError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value.trim() {
            "()" | "Unit" => Ok(Self::Unit),
            "Bool" | "bool" => Ok(Self::Bool),
            "Int8" | "i8" => Ok(Self::I8),
            "Int16" | "i16" => Ok(Self::I16),
            "Int32" | "i32" => Ok(Self::I32),
            "Int" | "Int64" | "i64" => Ok(Self::I64),
            "UInt8" | "u8" => Ok(Self::U8),
            "UInt16" | "u16" => Ok(Self::U16),
            "UInt32" | "u32" => Ok(Self::U32),
            "UInt" | "UInt64" | "u64" => Ok(Self::U64),
            "Float32" | "f32" => Ok(Self::F32),
            "Float" | "Float64" | "f64" => Ok(Self::F64),
            "Char" | "char" => Ok(Self::Char),
            "String" | "string" | "&str" => Ok(Self::String),
            "Pointer" | "pointer" | "ptr" => Ok(Self::Pointer),
            other => Err(MirPilotSubsetError::NonPrimitiveType {
                found: other.to_string(),
            }),
        }
    }
}

/// Base of an integer literal.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirIntBase {
    Base2,
    Base8,
    Base10,
    Base16,
}

/// Source form of a string literal.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirStringKind {
    Normal,
    Raw,
    Multiline,
    C,
}

/// Scalar literals covered by the Track A pilot.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirScalarLiteral {
    Int {
        #[serde(deserialize_with = "deserialize_integer_literal")]
        value: i128,
        raw: String,
        base: MirIntBase,
    },
    Float {
        raw: String,
    },
    Char {
        value: String,
    },
    String {
        value: String,
        string_kind: MirStringKind,
    },
    Bool {
        value: bool,
    },
    Unit,
}

/// Reads legacy signed JSON integers and unsigned JSON integers with the high bit set without losing precision.
pub fn integer_literal_value(value: &serde_json::Value) -> Option<i128> {
    value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from))
}

/// MIR に埋め込まれたバイト列を切り詰めずに読み取る。
pub fn byte_literal_value(value: &serde_json::Value) -> Option<Vec<u8>> {
    value
        .as_array()?
        .iter()
        .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
        .collect()
}

fn deserialize_integer_literal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i128, D::Error> {
    integer_literal_value(&serde_json::Value::deserialize(d)?)
        .ok_or_else(|| serde::de::Error::custom("MIR 整数リテラルの値が範囲外です"))
}

/// Expression variants covered by the Track A pilot.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirPilotExprKind {
    Literal {
        value: MirScalarLiteral,
    },
    Call {
        callee: usize,
        args: Vec<usize>,
    },
    Match {
        target: usize,
        arms: Vec<MirMatchArm>,
    },
    PerformCall {
        call: MirEffectCall,
    },
    Handle {
        target: usize,
        handler: MirHandlerDecl,
    },
    Resume {
        value: usize,
    },
    EffectBlock {
        body: usize,
    },
    Unsafe {
        body: usize,
    },
    Asm {
        template: String,
        outputs: Vec<MirAsmOutput>,
        inputs: Vec<MirAsmInput>,
        clobbers: Vec<String>,
        options: Vec<MirAsmOption>,
    },
    LlvmIr {
        result_type: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result_abi: Option<NativeOperandType>,
        template: String,
        inputs: Vec<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        input_types: Vec<NativeOperandType>,
    },
}

/// Minimal expression envelope shared by frontend and backend projections.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirPilotExpr {
    pub id: usize,
    pub ty: String,
    pub kind: MirPilotExprKind,
}

/// 一般化した生成結果のレイアウト表における、生成時と利用時の対応。
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirFactoryLayout {
    /// 生成時に空けておく、宣言順の型引数の位置。
    Deferred { slots: Vec<usize> },
    /// 利用時に補う型。生成時に固定した位置は `None`。
    Instantiation { types: Vec<Option<String>> },
}

/// Complete expression wire envelope for `frontend-mir/0.8`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirWireExpr {
    pub id: usize,
    #[serde(default)]
    pub span: Option<MirSpan>,
    #[serde(default)]
    pub ty: String,
    /// Standard API identifier resolved by type checking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub std_api_id: Option<StdApiId>,
    /// Stable identifier for an internal compiler runtime operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_call_id: Option<RuntimeCallId>,
    /// Trait dictionary ID used by the expression and preserved when the allocation body digest is round-tripped.
    #[serde(default)]
    pub dict_ref_ids: Vec<usize>,
    /// ラムダの型変数、または呼び出し時に渡す型引数。宣言の順序を保持する。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callable_layout_types: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_layout: Option<MirFactoryLayout>,
    pub kind: MirWireExprKind,
}

/// 格納要素の借用を表す MIR の受け手と結果を照合する。
pub fn validate_storage_projection<'a>(
    call: &MirWireExpr,
    expression: impl FnOnce(usize) -> Option<&'a MirWireExpr>,
) -> Result<(), &'static str> {
    use reml_api_ids::{BUFFER_BORROW_AT, READ_VIEW_BORROW_AT, SLOT_BORROW};

    let Some(id) = call.std_api_id else {
        return Ok(());
    };
    let (container, arity) = if id == StdApiId::from_canonical_path(SLOT_BORROW) {
        ("&Slot", 1)
    } else if id == StdApiId::from_canonical_path(BUFFER_BORROW_AT) {
        ("&Buffer", 2)
    } else if id == StdApiId::from_canonical_path(READ_VIEW_BORROW_AT) {
        ("&ReadView", 2)
    } else {
        return Ok(());
    };
    let MirWireExprKind::Call { args, .. } = &call.kind else {
        return Ok(());
    };
    let element = args
        .first()
        .copied()
        .and_then(expression)
        .and_then(|receiver| {
            let (name, arguments) = receiver.ty.split_once('<')?;
            (name == container).then_some(arguments.strip_suffix('>')?)
        });
    let result = call.ty.strip_prefix('&');
    let supported = result
        .and_then(|ty| ty.split_once('<'))
        .is_some_and(|(name, args)| {
            matches!(name, "Slot" | "Buffer" | "ReadView" | "Table") && args.ends_with('>')
        });
    if args.len() == arity && supported && element == result {
        Ok(())
    } else {
        Err("格納要素の借用には、受け手の要素型と一致する読み取り借用型が必要です")
    }
}

/// Table の更新と読み取りが短期借用を受け取ることを照合する。
pub fn validate_table_receiver<'a>(
    call: &MirWireExpr,
    expression: impl FnOnce(usize) -> Option<&'a MirWireExpr>,
) -> Result<(), &'static str> {
    use reml_api_ids::{
        TABLE_CONTAINS_KEY, TABLE_FREEZE, TABLE_GET, TABLE_INSERT, TABLE_ITER, TABLE_LEN,
        TABLE_REMOVE, TABLE_SHARE, TABLE_UPDATE,
    };

    let Some(id) = call.std_api_id else {
        return Ok(());
    };
    let operation = [
        TABLE_INSERT,
        TABLE_REMOVE,
        TABLE_GET,
        TABLE_CONTAINS_KEY,
        TABLE_LEN,
        TABLE_UPDATE,
        TABLE_ITER,
        TABLE_FREEZE,
        TABLE_SHARE,
    ]
    .into_iter()
    .find(|path| id == StdApiId::from_canonical_path(path));
    let Some(operation) = operation else {
        return Ok(());
    };
    let MirWireExprKind::Call { args, .. } = &call.kind else {
        return Ok(());
    };
    let prefix = if matches!(
        operation,
        TABLE_INSERT | TABLE_REMOVE | TABLE_UPDATE | TABLE_SHARE
    ) {
        "&write Table<"
    } else {
        "&Table<"
    };
    let receiver_matches = args
        .first()
        .copied()
        .and_then(expression)
        .is_some_and(|value| value.ty.starts_with(prefix) && value.ty.ends_with('>'));
    let result_matches =
        !matches!(operation, TABLE_INSERT | TABLE_UPDATE) || call.ty == "Unit" || call.ty == "()";
    let arity = match operation {
        TABLE_INSERT | TABLE_UPDATE => 3,
        TABLE_REMOVE | TABLE_GET | TABLE_CONTAINS_KEY => 2,
        _ => 1,
    };
    if args.len() == arity && receiver_matches && result_matches {
        Ok(())
    } else {
        Err("Table の格納操作に短期借用が必要です。Table.insert が別名を返す旧 MIR は再生成してください。")
    }
}

/// 位置と失敗を明示する契約への移行前に生成されたバイト切り出しを検出する。
pub fn validate_text_byte_slice(call: &MirWireExpr) -> Result<(), &'static str> {
    let Some(id) = call.std_api_id else {
        return Ok(());
    };
    if id != StdApiId::from_canonical_path("std.text.slice_by_byte")
        && id != StdApiId::from_canonical_path("std.text.slice_from_byte")
    {
        return Ok(());
    }
    let MirWireExprKind::Call { args, .. } = &call.kind else {
        return Ok(());
    };
    if args.len() == 2 && call.ty.starts_with("Result<") {
        Ok(())
    } else {
        Err("文字列のバイト切り出しは UTF-8 位置と Result を使います。旧 MIR を再生成してください。")
    }
}

/// Buffer の走査が保持する読み取り借用を取得する。
pub const BUFFER_READ_BORROW_SYMBOL: &str = "reml_buffer_borrow_read_checked_v1";

/// 生成節の非公開バッファからリストを確定する。公開の buffer.freeze と異なり、
/// この呼び出し後に元のバッファは使わない。ネイティブでは同じ ABI を利用する。
pub const LIST_FINISH_SYMBOL: &str = "reml_buffer_freeze_checked_v1";

/// 可変格納型の移行前に生成された shuffle 呼び出しを検出する。
pub fn validate_shuffle_buffer<'a>(
    call: &MirWireExpr,
    expression: impl FnOnce(usize) -> Option<&'a MirWireExpr>,
) -> Result<(), &'static str> {
    if call.std_api_id != Some(StdApiId::from_canonical_path("std.random.shuffle")) {
        return Ok(());
    }
    let MirWireExprKind::Call { args, .. } = &call.kind else {
        return Ok(());
    };
    let valid = match args.as_slice() {
        [_, buffer] => expression(*buffer).is_some_and(|value| {
            let ty = value.ty.strip_prefix("&write ").unwrap_or(&value.ty);
            ty.starts_with("Buffer<") && ty.ends_with('>')
        }),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err("std.random.shuffle の第2引数には書き込み可能な Buffer<T> が必要です")
    }
}

/// 最も内側のループから抜けるか、その次の反復へ進む。
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirLoopAction {
    Break,
    Continue,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirWireExprKind {
    AsCast {
        expr: usize,
        target: MirCastTarget,
    },
    FormatCall {
        template: String,
        #[serde(default)]
        args: Vec<usize>,
    },
    Block {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        statements: Vec<MirWireStmt>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        defers: Vec<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        defer_lifo: Vec<usize>,
    },
    Return {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<usize>,
    },
    Propagate {
        expr: usize,
    },
    Panic {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        argument: Option<usize>,
    },
    Lambda {
        #[serde(default)]
        params: Vec<MirLambdaParam>,
        body: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        captures: Vec<MirLambdaCapture>,
    },
    Rec {
        target: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ident: Option<Value>,
    },
    Match {
        target: usize,
        arms: Vec<MirMatchArm>,
        lowering: MirMatchLoweringPlan,
    },
    Call {
        callee: usize,
        #[serde(default)]
        args: Vec<usize>,
        /// `extern` binding name resolved in the frontend's type environment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extern_binding: Option<String>,
    },
    Binary {
        #[serde(default)]
        operator: String,
        left: usize,
        right: usize,
    },
    IfElse {
        condition: usize,
        then_branch: usize,
        else_branch: usize,
    },
    While {
        condition: usize,
        body: usize,
    },
    /// Evaluate the match target before entering the iteration's control scope.
    WhileMatch {
        matched: usize,
    },
    Loop {
        body: usize,
    },
    For {
        pattern: MirPattern,
        iterator: usize,
        body: usize,
        witness: Value,
        /// 配列を一度評価し、共通の while とブロックで反復する式。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lowered: Option<usize>,
    },
    LoopControl {
        action: MirLoopAction,
    },
    BreakValue {
        value: usize,
    },
    IterOpen {
        source: usize,
    },
    IterNext {
        cursor: usize,
    },
    ArrayLength {
        target: usize,
    },
    PerformCall {
        call: MirEffectCall,
    },
    Handle {
        target: usize,
        handler: MirHandlerDecl,
    },
    Resume {
        value: usize,
    },
    EffectBlock {
        body: usize,
    },
    Async {
        body: usize,
        #[serde(default, skip_serializing_if = "is_false")]
        is_move: bool,
    },
    Await {
        expr: usize,
    },
    Unsafe {
        body: usize,
    },
    Asm {
        template: String,
        outputs: Vec<MirAsmOutput>,
        inputs: Vec<MirAsmInput>,
        clobbers: Vec<String>,
        options: Vec<MirAsmOption>,
    },
    LlvmIr {
        result_type: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result_abi: Option<NativeOperandType>,
        template: String,
        inputs: Vec<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        input_types: Vec<NativeOperandType>,
    },
    FieldAccess {
        target: usize,
        field: String,
    },
    TupleAccess {
        target: usize,
        index: usize,
    },
    Tuple {
        elements: Vec<usize>,
    },
    Array {
        elements: Vec<usize>,
    },
    ArrayRepeat {
        value: usize,
        length: u64,
    },
    Record {
        fields: Vec<MirRecordField>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        type_name: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        c_struct: bool,
    },
    Index {
        target: usize,
        index: usize,
    },
    Identifier {
        ident: Value,
    },
    ExternAddress {
        binding: String,
    },
    /// C の呼出規約で Reml の関数を呼ぶ中継の番地。
    FunctionAddress {
        function: usize,
    },
    Literal {
        value: Value,
    },
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirCastTarget {
    SignedInt { bits: u16 },
    UnsignedInt { bits: u16 },
    Float { bits: u16 },
    Bool,
    Char,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirLambdaParam {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ty: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirLambdaCapture {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ty: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mutable: bool,
}

/// Field name and typed initializer in a record construction.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirRecordField {
    pub name: String,
    pub value: usize,
}

/// モジュール内の直和型と、コンストラクタの引数型。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirSumType {
    pub name: String,
    /// 宣言順の型変数。バリアントの引数型から同じ表記で参照する。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_parameters: Vec<String>,
    pub variants: Vec<MirSumVariant>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirSumVariant {
    pub name: String,
    pub parameters: Vec<String>,
}

/// Rewrites identifiers in type labels, treating qualified names as single identifiers and preserving record keys.
pub fn rewrite_type_identifiers(
    label: &str,
    mut replace: impl FnMut(&str) -> Option<String>,
) -> String {
    let mut result = String::with_capacity(label.len());
    let mut rest = label;
    while !rest.is_empty() {
        let end = rest
            .find(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '.' | '\'')))
            .unwrap_or(rest.len());
        if end == 0 {
            let ch = rest.chars().next().expect("空文字列は処理済み");
            result.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        let (name, tail) = rest.split_at(end);
        let after = tail.trim_start();
        if !after.starts_with(':') || after.starts_with("::") {
            if let Some(replacement) = replace(name) {
                result.push_str(&replacement);
                rest = tail;
                continue;
            }
        }
        result.push_str(name);
        rest = tail;
    }
    result
}

/// 型ラベルの数値型とUnitをMIRの表記に揃える。
pub fn normalize_mir_type_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut token = String::new();
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            if !token.is_empty() {
                out.push_str(normalize_mir_type_ident(&token));
                token.clear();
            }
            out.push(ch);
        }
    }
    if !token.is_empty() {
        out.push_str(normalize_mir_type_ident(&token));
    }
    out
}

fn normalize_mir_type_ident(token: &str) -> &str {
    match token {
        "Int8" => "i8",
        "Int16" => "i16",
        "Int32" => "i32",
        "Int" | "Int64" => "i64",
        "UInt8" => "u8",
        "UInt16" => "u16",
        "UInt32" => "u32",
        "UInt" | "UInt64" => "u64",
        "Float32" => "f32",
        "Float" | "Float64" => "f64",
        "Unit" => "()",
        _ => token,
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirWireStmt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<MirSpan>,
    pub kind: MirWireStmtKind,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirWireStmtKind {
    Let {
        pattern: MirPattern,
        value: usize,
        #[serde(default)]
        mutable: bool,
    },
    Expr {
        expr: usize,
    },
    Assign {
        target: usize,
        value: usize,
    },
    Defer {
        expr: usize,
    },
    Expect {
        condition: usize,
    },
    Require {
        condition: usize,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirMatchLoweringPlan {
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<MirSpan>,
    #[serde(default)]
    pub target_type: Option<String>,
    #[serde(default)]
    pub arm_count: Option<usize>,
    #[serde(default)]
    pub arms: Vec<MirMatchArmLowering>,
    /// Exhaustiveness evidence sealed by the frontend. Consumers can preserve its wire form and digest without interpreting it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Value>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirMatchArmLowering {
    pub pattern: MirPatternLowering,
    #[serde(default)]
    pub has_guard: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirPatternLowering {
    pub label: String,
    #[serde(default)]
    pub miss_on_none: bool,
    #[serde(default)]
    pub always_matches: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<MirPatternLowering>,
}

/// Module bindings are input to code generation, so all four fields are required.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirModuleBinding {
    pub name: String,
    pub span: MirSpan,
    pub ty: String,
    pub function: String,
}

/// Diagnostic code shared by source analysis and runtime module initialization cycle checks.
pub const MODULE_INITIALIZATION_CYCLE: &str = "language.module.initialization_cycle";

/// Diagnostic message for reading a binding that is still being initialized.
pub fn module_initialization_reentry(name: &str) -> String {
    format!("初期化中のモジュール束縛 {name} を参照しました")
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirDictRef {
    #[serde(default)]
    pub id: Option<usize>,
    #[serde(default)]
    pub impl_id: Option<String>,
    #[serde(default)]
    pub requirements: Vec<String>,
    #[serde(default)]
    pub ty: Option<String>,
    #[serde(default)]
    pub span: Option<MirSpan>,
    /// Lossless trait witness constructed by the canonical solver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness: Option<MirTraitWitness>,
}

/// Shared MIR representation of `reml.trait-witness/1`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MirTraitWitness {
    pub schema: String,
    pub trait_definition_package: String,
    pub trait_module_path: String,
    pub trait_declaration_name: String,
    pub trait_declaration_id: String,
    pub trait_schema_version: u16,
    pub trait_identity: String,
    pub impl_identity: String,
    pub self_type: String,
    #[serde(default)]
    pub explicit_args: Vec<String>,
    #[serde(default)]
    pub substitution: Vec<MirTraitWitnessBinding>,
    #[serde(default)]
    pub method_slots: Vec<MirTraitWitnessSlot>,
    #[serde(default)]
    pub const_slots: Vec<MirTraitWitnessSlot>,
    #[serde(default)]
    pub associated_type_slots: Vec<MirTraitWitnessSlot>,
    #[serde(default)]
    pub nested_witnesses: Vec<MirTraitWitness>,
}

/// Generic substitution in a trait witness.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirTraitWitnessBinding {
    pub parameter: String,
    pub ty: String,
}

/// Slot in a trait witness that is independent of source order.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirTraitWitnessSlot {
    pub id: String,
    pub name: String,
    pub implementation: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirImplSpec {
    #[serde(rename = "trait", default)]
    pub trait_name: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub associated_types: Vec<MirAssociatedType>,
    #[serde(default)]
    pub associated_consts: Vec<MirAssociatedConst>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub span: Option<MirSpan>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirAssociatedType {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub ty: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirAssociatedConst {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub ty: Option<String>,
    #[serde(default)]
    pub binding: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirQualifiedCallKind {
    TypeMethod,
    TypeAssoc,
    TraitMethod,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirQualifiedCall {
    #[serde(default)]
    pub kind: MirQualifiedCallKind,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub impl_id: Option<String>,
    #[serde(default)]
    pub identity: Option<MirResolvedCallIdentity>,
    #[serde(default)]
    pub evaluation: Option<MirCallEvaluationPlan>,
    #[serde(default)]
    pub receiver_ty: Option<String>,
    #[serde(default)]
    pub impl_candidates: Vec<String>,
    #[serde(default)]
    pub span: Option<MirSpan>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirResolvedCallIdentity {
    pub owner_kind: String,
    pub package_id: String,
    pub def_id: String,
    #[serde(default)]
    pub declaring_trait_id: Option<String>,
    #[serde(default)]
    pub trait_arguments: Vec<String>,
    #[serde(default)]
    pub self_type: Option<String>,
    #[serde(default)]
    pub witness_id: Option<String>,
    pub item_kind: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirCallEvaluationPlan {
    pub receiver_evaluations: u8,
    #[serde(default)]
    pub argument_order: Vec<u32>,
}

/// Source byte span shared by the frontend and backend.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirSpan {
    pub start: u32,
    pub end: u32,
}

/// Validated plugin bootstrap payload passed to the runtime.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirPluginBootstrap {
    pub schema_version: String,
    pub plugin_id: String,
    pub plugin_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_hash: Option<String>,
    pub manifest_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_manifest_path: Option<String>,
    pub capabilities: Vec<MirPluginCapability>,
    #[serde(default)]
    pub entrypoints: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    #[serde(default)]
    pub runtime_artifacts: Vec<MirPluginRuntimeArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_mode: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirPluginCapability {
    pub id: String,
    pub stage: String,
    pub declared_effects: Vec<String>,
}

/// Execution artifact identity required to bootstrap public plugin invocation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirPluginRuntimeArtifact {
    pub kind: String,
    pub target: String,
    pub path_or_uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_profile: Option<String>,
}

/// Debug attribution contract that associates MIR nodes with source ranges.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugInfo {
    pub schema_version: String,
    pub sources: Vec<MirDebugSource>,
    pub functions: Vec<MirDebugFunction>,
    pub locations: Vec<MirDebugLocation>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugSource {
    pub id: u32,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_relative_path: Option<String>,
    pub line_starts: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugFunction {
    pub name: String,
    pub source: MirDebugRange,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugLocation {
    pub id: usize,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mir_id: Option<usize>,
    pub source: MirDebugRange,
    pub scope: MirDebugScope,
    /// Source offsets where the lines of an `asm` template start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asm_lines: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugScope {
    pub function: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirDebugRange {
    pub file_id: u32,
    pub start: u32,
    pub end: u32,
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

/// Canonical parameter in a function envelope.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirParameter {
    pub name: String,
    pub span: MirSpan,
    pub ty: String,
}

/// Canonical ABI identity retained by a top-level extern.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MirExternAbi {
    #[serde(rename = "C")]
    C,
    #[serde(rename = "system")]
    System,
}

/// Extern identity envelope without a callable signature.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirExternBinding {
    pub name: String,
    pub span: MirSpan,
    pub abi: MirExternAbi,
    pub symbol: String,
    #[serde(default)]
    pub params: Vec<MirExternParameter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_type: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub varargs: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling_convention: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<String>,
    /// Normalized ownership contract for `reml.ffi-ownership/1`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ownership_contracts: Vec<MirFfiOwnershipContract>,
    /// Libraries requested with `@link`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<extern_links::MirExternLink>,
}

impl MirExternBinding {
    pub fn has_borrowed_callback(&self) -> bool {
        self.params
            .iter()
            .any(|param| c_scalar::CFunctionPointer::from_callback_type_token(&param.ty).is_some())
    }

    /// Fixed-arity C signature convertible to a function pointer, with no ownership contract.
    pub fn c_address_signature(&self) -> Option<c_scalar::CFunctionPointer> {
        if self.abi != MirExternAbi::C
            || self.varargs
            || self.ownership.is_some()
            || !self.ownership_contracts.is_empty()
            || !matches!(self.calling_convention.as_deref(), None | Some("c"))
        {
            return None;
        }
        c_scalar::CFunctionPointer::from_signature(
            self.params.iter().map(|param| param.ty.as_str()),
            self.return_type.as_deref().unwrap_or("Unit"),
        )
    }
}

/// Subject of an extern ownership contract.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirFfiOwnershipSubject {
    Parameter { index: usize, name: String },
    Return,
}

/// The unit used by the C length argument.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum MirFfiLengthUnit {
    Elements,
    Bytes,
}

/// The C library's contract when a length is zero.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum MirFfiEmptyBuffer {
    Null,
    NonNull,
    Reject,
}

/// Links a borrowed address to the C argument carrying its length.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MirFfiBufferContract {
    pub length_index: usize,
    pub length_name: String,
    pub unit: MirFfiLengthUnit,
    pub empty: MirFfiEmptyBuffer,
}

/// Versioned FFI ownership contract for a parameter or return value.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirFfiOwnershipContract {
    pub schema_version: String,
    pub extern_name: String,
    pub subject: MirFfiOwnershipSubject,
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutability: Option<String>,
    #[serde(default)]
    pub nullable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffer: Option<MirFfiBufferContract>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocator_domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destructor_symbol: Option<String>,
}

/// Canonical parameter envelope for a top-level extern.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirExternParameter {
    pub name: String,
    pub ty: String,
}

/// inline asm output operand.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirAsmOutput {
    pub constraint: String,
    pub target: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operand_type: Option<NativeOperandType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writeback: Option<NativeWritebackMode>,
}

/// ABI type of a native embedding operand.
///
/// The frontend resolves the representation and passes it through the MIR wire contract,
/// so the backend does not have to interpret source type name strings.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeOperandType {
    Integer {
        bits: u16,
        signedness: NativeIntegerSignedness,
    },
    Float {
        bits: u16,
    },
    Pointer {
        address_space: u32,
        mutability: NativePointerMutability,
    },
    Aggregate {
        layout_id: String,
        pass_mode: NativeAggregatePassMode,
    },
    Unit,
}

/// Signedness contract for a native integer operand.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeIntegerSignedness {
    Signed,
    Unsigned,
}

/// Mutability contract for a native pointer operand.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativePointerMutability {
    Const,
    Mut,
}

/// ABI passing mode for an aggregate operand.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeAggregatePassMode {
    Direct,
    Indirect,
}

/// Writeback mode that preserves ownership of inline assembly outputs.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeWritebackMode {
    Scalar,
    Pointer,
    Reference,
    AggregateIndirect,
}

/// inline asm input operand.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirAsmInput {
    pub constraint: String,
    pub expr: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operand_type: Option<NativeOperandType>,
}

/// Set of inline assembly options explicitly interpreted by the backend.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MirAsmOption {
    #[serde(rename = "volatile")]
    Volatile,
    #[serde(rename = "sideeffect")]
    SideEffect,
    #[serde(rename = "alignstack")]
    AlignStack,
    #[serde(rename = "align_stack")]
    AlignStackAlias,
}

/// Canonical identifier that preserves source attribution.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirIdentifier {
    pub name: String,
    pub span: MirSpan,
}

/// canonical effect operation call.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirEffectCall {
    pub effect_op_id: EffectOpId,
    pub effect: MirIdentifier,
    /// Resolved effect owner, when recorded by the frontend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub argument: usize,
}

/// inline effect handler declaration.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirHandlerDecl {
    pub name: String,
    /// Resolved owner for a standard effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub entries: Vec<MirHandlerEntry>,
    pub span: MirSpan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect_meta: Option<MirEffectMeta>,
}

/// inline handler entry.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirHandlerEntry {
    Operation {
        name: String,
        params: Vec<MirParameter>,
        body: usize,
        span: MirSpan,
    },
    Return {
        value_ident: String,
        body: usize,
        span: MirSpan,
    },
}

/// Optional effect contract metadata associated with a handler.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirEffectMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_id: Option<String>,
}

/// Executable body shared by functions and active patterns.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirExecutableBodyEnvelope<E> {
    pub name: String,
    pub span: MirSpan,
    pub params: Vec<MirParameter>,
    pub body: usize,
    pub exprs: Vec<E>,
    pub dict_ref_ids: Vec<usize>,
}

/// Canonical active pattern kind.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirActivePatternKind {
    Partial,
    Total,
}

/// Return representation of an active pattern.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "carrier", rename_all = "snake_case")]
pub enum MirActiveReturnCarrier {
    OptionLike,
    Value,
}

/// Internal active pattern symbol in a namespace separate from functions.
pub fn active_pattern_symbol(name: &str) -> String {
    format!("__active_pattern__{name}")
}

/// canonical active pattern definition envelope.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirActivePatternEnvelope<E> {
    #[serde(flatten)]
    pub executable: MirExecutableBodyEnvelope<E>,
    pub kind: MirActivePatternKind,
    pub return_carrier: MirActiveReturnCarrier,
    pub has_miss_path: bool,
}

/// Canonical jump target in a pattern match.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirJumpTarget {
    NextArm,
}

/// shared recursive pattern node.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirPattern {
    pub span: MirSpan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    pub kind: MirPatternKind,
}

/// Shared pattern kind distinguishing active newtype shapes from ordinary tagged patterns.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum MirPatternKind {
    Active(MirActivePatternCall),
    Tagged(MirTaggedPatternKind),
}

/// Canonical tagged pattern variant emitted by the frontend.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirTaggedPatternKind {
    Wildcard,
    Var {
        name: String,
    },
    Literal {
        value: MirScalarLiteral,
    },
    Tuple {
        elements: Vec<MirPattern>,
    },
    Record {
        fields: Vec<MirPatternRecordField>,
        has_rest: bool,
    },
    Constructor {
        name: String,
        args: Vec<MirPattern>,
    },
    Binding {
        name: String,
        pattern: Box<MirPattern>,
    },
    Or {
        variants: Vec<MirPattern>,
    },
    Slice(MirSlicePattern),
    Range {
        #[serde(skip_serializing_if = "Option::is_none")]
        start: Option<Box<MirPattern>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<Box<MirPattern>>,
        inclusive: bool,
    },
    Regex {
        pattern: String,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirPatternRecordField {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Box<MirPattern>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirSlicePattern {
    pub head: Vec<MirPattern>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<MirSliceRest>,
    pub tail: Vec<MirPattern>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirSliceRest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirActivePatternCall {
    pub name: String,
    pub kind: MirActivePatternKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument: Option<Box<MirPattern>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_binding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub miss_target: Option<MirJumpTarget>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MirMatchArm {
    pub pattern: MirPattern,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub body: usize,
}

/// Shared function envelope that supports gradual migration of expression variants.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MirFunctionEnvelope<E> {
    /// Identity of the source function definition established by the frontend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_public: bool,
    #[serde(default)]
    pub span: MirSpan,
    #[serde(default)]
    pub attributes: Vec<String>,
    /// Allocation summary wire schema. Writers use `reml.allocation-summary/1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocation_summary_schema: Option<String>,
    /// Conservative allocation summary based on `reml.allocation-summary/1`.
    #[serde(default, skip_serializing_if = "MirAllocationSummary::is_unknown")]
    pub allocation_summary: MirAllocationSummary,
    /// Source or unknown boundary used to derive the summary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allocation_evidence: Vec<MirAllocationEvidence>,
    /// SHA-256 digest binding the name, parameters, return type, body, and expressions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocation_body_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<MirCapabilityRequirement>,
    /// Canonical effect row explicitly declared in the source signature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_effects: Vec<String>,
    /// 呼び出し元へ公開する効果。注釈があればその上限を公開する。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<String>>,
    /// 関数型の潜在効果。既存形式では独立した効果メタデータとして出力される。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_effects: Option<reml_analysis_model::effect_row::CallableEffectRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_details: Option<reml_analysis_model::effect_row::FunctionEffectDetails>,
    #[serde(default)]
    pub params: Vec<MirParameter>,
    /// Hidden ABI requirement for callers to supply the target layout used by generic raw operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generic_layout_params: Vec<MirGenericLayoutParam>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub varargs: bool,
    pub return_type: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_async: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_unsafe: bool,
    pub body: usize,
    pub exprs: Vec<E>,
    #[serde(default)]
    pub dict_ref_ids: Vec<usize>,
}

impl<E> MirFunctionEnvelope<E> {
    /// 公開型の行を優先し、旧形式で確定できる情報からも行を復元する。
    pub fn resolve_call_effects(&mut self) -> Result<(), &'static str> {
        use reml_analysis_model::effect_row::CallableEffectRow;

        let recoverable = self
            .effect_details
            .as_ref()
            .map(|details| {
                let declared = details.declared_upper_bound.as_deref();
                CallableEffectRow::new(
                    declared.unwrap_or(&details.inferred_effects).to_vec(),
                    declared.is_some() || details.inference_complete,
                )
            })
            .or_else(|| {
                (!self.declared_effects.is_empty())
                    .then(|| CallableEffectRow::new(self.declared_effects.clone(), true))
            });
        if let Some(row) = &self.call_effects {
            row.validate_projection(self.effects.as_deref(), None)?;
            if let Some(previous) = &recoverable {
                row.validate_projection(Some(&previous.effects), Some(previous.complete))?;
            }
        } else if let Some(recovered) = recoverable {
            recovered.validate_projection(self.effects.as_deref(), None)?;
            self.call_effects = Some(recovered);
        } else if let Some(effects) = &self.effects {
            // 古い行の既知部分を実行時の互換経路に引き継ぐ。
            self.call_effects = Some(CallableEffectRow::new(effects.clone(), false));
        }
        Ok(())
    }

    /// 実行経路の検査で参照する効果集合。
    pub fn callable_effects(&self) -> &[String] {
        self.call_effects
            .as_ref()
            .map(|row| row.effects.as_slice())
            .or(self.effects.as_deref())
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[test]
fn call_effect_rows_distinguish_complete_legacy_metadata_and_missing_information() {
    let mut wire = serde_json::json!({
        "name": "call", "return_type": "Unit", "body": 0, "exprs": [],
        "declared_effects": ["ffi", "io"], "effects": ["ffi", "io"],
    });
    let mut function: MirFunctionEnvelope<Value> = serde_json::from_value(wire.clone()).unwrap();
    function.resolve_call_effects().unwrap();
    assert_eq!(function.callable_effects(), ["io", "ffi"]);
    assert!(function.call_effects.unwrap().complete);

    wire.as_object_mut().unwrap().remove("declared_effects");
    let mut function: MirFunctionEnvelope<Value> = serde_json::from_value(wire.clone()).unwrap();
    function.resolve_call_effects().unwrap();
    assert_eq!(function.callable_effects(), ["io", "ffi"]);
    assert!(!function.call_effects.unwrap().complete);

    wire["call_effects"] = serde_json::json!({ "effects": ["io"], "complete": true });
    let mut function: MirFunctionEnvelope<Value> = serde_json::from_value(wire.clone()).unwrap();
    assert!(function.resolve_call_effects().is_err());

    wire["call_effects"]["effects"] = serde_json::json!(["io", "ffi"]);
    let mut function: MirFunctionEnvelope<Value> = serde_json::from_value(wire).unwrap();
    function.resolve_call_effects().unwrap();
    assert!(function.call_effects.unwrap().complete);
}

/// Versioned hidden parameter declaration that supplies the resolved target layout to a generic function.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirGenericLayoutParam {
    /// Wire schema. Current writers use `reml.generic-layout-param/1`.
    pub schema_version: String,
    /// Quantified type variable in the function scheme.
    pub type_variable: String,
    /// Name of the existing dictionary parameter when `Copy` is required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_witness_param: Option<String>,
    /// Canonical `Copy` obligation identity, including built-ins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_witness_trait: Option<String>,
    /// Names of the dictionary parameters that select an implementation for this type variable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dictionary_params: Vec<String>,
}

/// Conservative summary of whether the function may allocate on the heap at runtime.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirAllocationSummary {
    NoAlloc,
    MayAlloc,
    #[default]
    Unknown,
}

/// Stable categories of sources identified by allocation analysis.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirAllocationSourceKind {
    HeapIntrinsic,
    CollectionGrowth,
    TextGrowth,
    ClosureEscape,
    RuntimeBridge,
    StdlibBuiltin,
    PluginBridge,
    ExternCall,
    ForeignAllocator,
    ImplicitLowering,
    IndirectCall,
    TransitiveCallee,
}

/// Representation of `reml.allocation-source/1` shared by diagnostics and artifacts.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirAllocationEvidence {
    pub schema_version: String,
    pub stable_id: String,
    pub kind: MirAllocationSourceKind,
    pub disposition: MirAllocationSummary,
    pub span: MirSpan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<String>,
    pub contract_owner: String,
}

/// Computes the function body digest bound to the allocation summary.
pub fn mir_function_allocation_body_sha256(function: &Value) -> Result<String, serde_json::Error> {
    allocation_body_sha256(|key| function.get(key).cloned())
}

/// Computes the same digest from a function before it is serialized.
pub fn serialized_mir_function_allocation_body_sha256(
    function: &impl Serialize,
) -> Result<String, serde_json::Error> {
    let mut function = serde_json::to_value(function)?;
    allocation_body_sha256(|key| function.get_mut(key).map(Value::take))
}

fn allocation_body_sha256(
    mut field: impl FnMut(&str) -> Option<Value>,
) -> Result<String, serde_json::Error> {
    let mut canonical = serde_json::Map::new();
    for key in ["name", "params", "return_type", "body", "exprs"] {
        canonical.insert(key.to_string(), field(key).unwrap_or(Value::Null));
    }
    // MIR producers and consumers can omit defaults in the same wire contract or
    // serialize them as `null` or empty collections. Drop nested defaults so the digest
    // seals the semantic body independently of these encoding choices.
    for value in canonical.values_mut() {
        normalize_allocation_digest_value(value, true);
    }
    let bytes = serde_json::to_vec(&Value::Object(canonical))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn normalize_allocation_digest_value(value: &mut Value, preserve_container: bool) {
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_allocation_digest_value(item, false);
            }
        }
        Value::Object(object) => {
            for child in object.values_mut() {
                normalize_allocation_digest_value(child, false);
            }
            // Canonical effect identity is carried by `effect_op_id` and `effect`.
            // フロントエンド由来の補助情報は、共有MIRへの読み替えで省かれる。
            // 実行時に使う演算IDと効果名はダイジェストに残す。
            if object.contains_key("effect_op_id")
                && object.contains_key("effect")
                && object.contains_key("argument")
            {
                object.remove("owner");
                object.remove("operation");
                object.remove("handler_identity");
            }
            object.retain(|key, child| {
                key != "span"
                    && (preserve_container
                        || !matches!(child, Value::Null)
                            && !matches!(child, Value::Array(items) if items.is_empty())
                            && !matches!(child, Value::Object(fields) if fields.is_empty()))
            });
            object.sort_keys();
        }
        _ => {}
    }
}

impl<E: Serialize> MirFunctionEnvelope<E> {
    /// Allocation artifact validation shared by execution consumers.
    pub fn validate_allocation_contract(&self) -> Result<(), &'static str> {
        if self
            .allocation_summary_schema
            .as_deref()
            .is_some_and(|schema| schema != "reml.allocation-summary/1")
        {
            return Err("allocation_summary.schema_unsupported");
        }
        if self
            .allocation_evidence
            .iter()
            .any(|evidence| evidence.schema_version != "reml.allocation-source/1")
        {
            return Err("allocation_source.schema_unsupported");
        }
        let carries_summary = self.allocation_summary_schema.is_some()
            || self.allocation_summary != MirAllocationSummary::Unknown
            || self.allocation_body_sha256.is_some()
            || !self.allocation_evidence.is_empty();
        let no_alloc = self
            .attributes
            .iter()
            .any(|attribute| attribute == "no_alloc");
        if no_alloc && self.allocation_summary != MirAllocationSummary::NoAlloc {
            return Err("allocation_summary.contract_unproven");
        }
        if self.allocation_summary == MirAllocationSummary::NoAlloc
            && self
                .allocation_evidence
                .iter()
                .any(|evidence| evidence.disposition != MirAllocationSummary::NoAlloc)
        {
            return Err("allocation_summary.evidence_mismatch");
        }
        if carries_summary {
            if self.allocation_summary_schema.as_deref() != Some("reml.allocation-summary/1") {
                return Err("allocation_summary.schema_missing");
            }
            let expected = self
                .allocation_body_sha256
                .as_deref()
                .ok_or("allocation_summary.body_digest_missing")?;
            let actual = serialized_mir_function_allocation_body_sha256(self)
                .map_err(|_| "allocation_summary.body_digest_invalid")?;
            if expected != actual {
                return Err("allocation_summary.body_digest_mismatch");
            }
        }
        Ok(())
    }
}

impl MirAllocationSummary {
    fn is_unknown(&self) -> bool {
        *self == Self::Unknown
    }
}

/// Capability requirements exposed by the function at the artifact and runtime boundary.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MirCapabilityRequirement {
    pub schema_version: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub stage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_grant_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_grant_source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_effective_grants: Vec<String>,
}

impl MirCapabilityRequirement {
    /// 関数属性に残したIDとStageが権限要求に対応するか確認する。
    pub fn matches_attribute(&self, attribute: &str) -> bool {
        let Some((id, stage)) = attribute
            .strip_prefix(MIR_CAPABILITY_ATTRIBUTE_PREFIX)
            .and_then(|payload| payload.strip_prefix("id="))
            .and_then(|payload| payload.split_once(";stage="))
        else {
            return false;
        };
        self.id.as_deref() == Some(id)
            && CapabilityStage::parse(stage)
                .is_some_and(|stage| CapabilityStage::parse(&self.stage) == Some(stage))
    }

    /// コンパイル時に記録した Stage が要求を満たすか確認する。
    pub fn has_compile_grant(&self, required: CapabilityStage) -> bool {
        self.compile_grant_stage
            .as_deref()
            .and_then(CapabilityStage::parse)
            .is_some_and(|actual| actual >= required)
    }

    /// 記録された grant に同じ ID と要求を満たす Stage があるか確認する。
    pub fn has_recorded_runtime_grant(&self, id: &str, required: CapabilityStage) -> bool {
        self.recorded_runtime_grant_stage(id)
            .is_some_and(|actual| actual >= required)
    }

    /// 成果物に記録された同一 ID の付与から、最も成熟した Stage を取得する。
    pub fn recorded_runtime_grant_stage(&self, id: &str) -> Option<CapabilityStage> {
        self.runtime_effective_grants
            .iter()
            .filter_map(|grant| {
                let (actual_id, stage) = grant
                    .rsplit_once(['@', ':'])
                    .unwrap_or((grant.as_str(), "stable"));
                (actual_id == id)
                    .then(|| CapabilityStage::parse(stage))
                    .flatten()
            })
            .max()
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Failure to project onto the pilot subset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirPilotSubsetError {
    NonPrimitiveType { found: String },
    OutsidePilot { kind: String },
    UnsupportedVariant { kind: String },
}

impl fmt::Display for MirPilotSubsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonPrimitiveType { found } => write!(f, "primitive型ではありません: {found}"),
            Self::OutsidePilot { kind } => write!(f, "pilot対象外のMIR variantです: {kind}"),
            Self::UnsupportedVariant { kind } => {
                write!(f, "未対応のMIR pilot variantです: {kind}")
            }
        }
    }
}

impl Error for MirPilotSubsetError {}

/// Major and minor MIR schema version.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MirSchemaVersion {
    pub major: u16,
    pub minor: u16,
}

/// Compatibility category accepted by the backend reader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MirSchemaCompatibility {
    /// Exact match for the current version.
    Current,
}

/// Reason the MIR schema version was rejected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirSchemaVersionError {
    MissingVersion,
    InvalidFormat {
        found: String,
    },
    UnsupportedFamily {
        found: String,
    },
    UnsupportedVersion {
        found: MirSchemaVersion,
        supported: MirSchemaVersion,
    },
}

impl MirSchemaVersionError {
    /// Stable code independent of the transport.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::MissingVersion | Self::InvalidFormat { .. } => "mir.schema_version.invalid",
            Self::UnsupportedFamily { .. } | Self::UnsupportedVersion { .. } => {
                "mir.schema_version.unsupported"
            }
        }
    }
}

impl fmt::Display for MirSchemaVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingVersion => write!(f, "MIR schema versionがありません"),
            Self::InvalidFormat { found } => {
                write!(f, "不正なMIR schema version形式です: {found}")
            }
            Self::UnsupportedFamily { found } => write!(
                f,
                "未対応のMIR schema familyです: {found}（対応: {MIR_SCHEMA_FAMILY}）"
            ),
            Self::UnsupportedVersion { found, supported } => write!(
                f,
                "未対応のMIR schema versionです: {}.{}（対応: {}.{}）",
                found.major, found.minor, supported.major, supported.minor
            ),
        }
    }
}

impl Error for MirSchemaVersionError {}

/// Parses `frontend-mir/<major>.<minor>` into a structured version.
pub fn parse_mir_schema_version(value: &str) -> Result<MirSchemaVersion, MirSchemaVersionError> {
    let Some((family, version)) = value.split_once('/') else {
        return Err(MirSchemaVersionError::InvalidFormat {
            found: value.to_string(),
        });
    };
    if family != MIR_SCHEMA_FAMILY {
        return Err(MirSchemaVersionError::UnsupportedFamily {
            found: family.to_string(),
        });
    }
    let Some((major, minor)) = version.split_once('.') else {
        return Err(MirSchemaVersionError::InvalidFormat {
            found: value.to_string(),
        });
    };
    if minor.contains('.') || major.is_empty() || minor.is_empty() {
        return Err(MirSchemaVersionError::InvalidFormat {
            found: value.to_string(),
        });
    }
    let major = major
        .parse::<u16>()
        .map_err(|_| MirSchemaVersionError::InvalidFormat {
            found: value.to_string(),
        })?;
    let minor = minor
        .parse::<u16>()
        .map_err(|_| MirSchemaVersionError::InvalidFormat {
            found: value.to_string(),
        })?;
    Ok(MirSchemaVersion { major, minor })
}

/// Classifies versions according to the current backend reader's compatibility policy.
///
/// Requires an exact match for the current version and rejects missing versions or unknown minor versions.
pub fn classify_mir_schema_version(
    value: Option<&str>,
) -> Result<MirSchemaCompatibility, MirSchemaVersionError> {
    let Some(value) = value else {
        return Err(MirSchemaVersionError::MissingVersion);
    };
    let found = parse_mir_schema_version(value)?;
    if found != CURRENT_MIR_SCHEMA_VERSION {
        return Err(MirSchemaVersionError::UnsupportedVersion {
            found,
            supported: CURRENT_MIR_SCHEMA_VERSION,
        });
    }
    Ok(MirSchemaCompatibility::Current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_projection_wire_rejects_broken_references_and_wrong_element_types() {
        // インタプリタと LLVM が同じ検査を使う。関数の式番号で受け手を引く。
        let header: MirEnvelopeHeader =
            serde_json::from_str(r#"{"schema_version":"frontend-mir/0.8"}"#).unwrap();
        assert_eq!(header.compatibility(), Ok(MirSchemaCompatibility::Current));
        let receiver: MirWireExpr = serde_json::from_value(serde_json::json!({
            "id": 1, "ty": "&Slot<Slot<Int>>",
            "kind": {"kind": "identifier", "ident": {"name": "slot", "span": {"start":0,"end":4}}}
        }))
        .unwrap();
        let encoded = serde_json::json!({
            "id": 2, "span": null, "ty": "&Slot<Int>", "dict_ref_ids": [],
            "std_api_id": StdApiId::from_canonical_path("std.collections.slot.borrow"),
            "kind": {"kind": "call", "callee": 0, "args": [1]}
        });
        let call: MirWireExpr = serde_json::from_value(encoded.clone()).unwrap();
        let resolve = |id| (id == receiver.id).then_some(&receiver);
        assert_eq!(serde_json::to_value(&call).unwrap(), encoded);
        assert_eq!(validate_storage_projection(&call, resolve), Ok(()));
        let mut broken = encoded;
        broken["kind"]["args"][0] = 42.into();
        let dangling: MirWireExpr = serde_json::from_value(broken).unwrap();
        assert!(validate_storage_projection(&dangling, resolve).is_err());
        let wrong_type = MirWireExpr {
            ty: "&Slot<Bool>".into(),
            ..call
        };
        assert!(validate_storage_projection(&wrong_type, resolve).is_err());
    }

    #[test]
    fn current_is_classified_and_missing_is_rejected() {
        assert_eq!(
            classify_mir_schema_version(Some(MIR_SCHEMA_VERSION)),
            Ok(MirSchemaCompatibility::Current)
        );
        assert_eq!(
            classify_mir_schema_version(None),
            Err(MirSchemaVersionError::MissingVersion)
        );
    }

    #[test]
    fn record_only_wire_revision_is_rejected() {
        assert!(matches!(
            classify_mir_schema_version(Some("frontend-mir/0.4")),
            Err(MirSchemaVersionError::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn trait_witness_payload_is_preserved_losslessly() {
        let value = serde_json::json!({
            "id": 7,
            "impl_id": "Copy<>::Int",
            "requirements": [],
            "ty": "Int",
            "span": {"start": 4, "end": 8},
            "witness": {
                "schema": "reml.trait-witness/1",
                "trait_definition_package": "std",
                "trait_module_path": "std.prelude",
                "trait_declaration_name": "Copy",
                "trait_declaration_id": "std::Copy",
                "trait_schema_version": 1,
                "trait_identity": "std::std.prelude::Copy#std::Copy",
                "impl_identity": "Copy<>::Int",
                "self_type": "Int",
                "explicit_args": [],
                "substitution": [{"parameter": "T", "ty": "Int"}],
                "method_slots": [],
                "const_slots": [],
                "associated_type_slots": [],
                "nested_witnesses": []
            }
        });
        let dict: MirDictRef = serde_json::from_value(value.clone()).expect("typed witness");
        let witness = dict.witness.as_ref().expect("witness must be retained");
        assert_eq!(witness.trait_declaration_name, "Copy");
        assert_eq!(witness.self_type, "Int");
        assert_eq!(serde_json::to_value(dict).expect("serialize"), value);
    }

    #[test]
    fn full_wire_function_and_resolution_contracts_round_trip() {
        let value = serde_json::json!({
            "name": "main",
            "span": {"start": 0, "end": 10},
            "attributes": [],
            "params": [{"name": "x", "span": {"start": 1, "end": 2}, "ty": "i64"}],
            "return_type": "i64",
            "body": 2,
            "exprs": [
                {"id": 0, "span": {"start": 1, "end": 2}, "ty": "i64", "dict_ref_ids": [], "kind": {"kind": "identifier", "ident": {"name": "x", "span": {"start": 1, "end": 2}}}},
                {"id": 1, "span": {"start": 3, "end": 4}, "ty": "i64", "dict_ref_ids": [], "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}},
                {"id": 2, "span": {"start": 1, "end": 4}, "ty": "i64", "dict_ref_ids": [], "kind": {"kind": "binary", "operator": "+", "left": 0, "right": 1}}
            ],
            "dict_ref_ids": []
        });
        let function: MirFunctionEnvelope<MirWireExpr> =
            serde_json::from_value(value.clone()).expect("full wire function");
        assert_eq!(serde_json::to_value(function).unwrap(), value);

        let binding = MirModuleBinding {
            name: "answer".into(),
            span: MirSpan { start: 0, end: 6 },
            ty: "i64".into(),
            function: "main".into(),
        };
        let encoded = serde_json::to_string(&binding).unwrap();
        assert_eq!(
            serde_json::from_str::<MirModuleBinding>(&encoded).unwrap(),
            binding
        );
    }

    #[test]
    fn allocation_digest_survives_full_wire_roundtrip_with_omitted_fields() {
        let mut value = serde_json::json!({
            "name": "main",
            "span": {"start": 0, "end": 20},
            "attributes": [],
            "allocation_summary_schema": "reml.allocation-summary/1",
            "allocation_summary": "may_alloc",
            "params": [],
            "return_type": "Int",
            "body": 2,
            "exprs": [
                {"id": 0, "span": {"start": 1, "end": 2}, "ty": "Int", "dict_ref_ids": [], "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}},
                {"id": 1, "span": {"start": 3, "end": 10}, "ty": "Int", "dict_ref_ids": [], "kind": {"kind": "match", "target": 0, "arms": [{"pattern": {"span": {"start": 3, "end": 4}, "kind": {"kind": "wildcard"}}, "body": 0}], "lowering": {"owner": "main", "span": {"start": 3, "end": 10}, "target_type": "Int", "arm_count": 1, "arms": [{"pattern": {"label": "wildcard", "miss_on_none": false, "always_matches": true}, "has_guard": false}]}}},
                {"id": 2, "span": {"start": 0, "end": 20}, "ty": "Int", "dict_ref_ids": [], "kind": {"kind": "block", "statements": [{"span": {"start": 3, "end": 10}, "kind": {"kind": "expr", "expr": 1}}], "tail": 0}}
            ],
            "dict_ref_ids": []
        });
        let digest = mir_function_allocation_body_sha256(&value).expect("raw digest");
        value["allocation_body_sha256"] = serde_json::Value::String(digest);
        let function: MirFunctionEnvelope<MirWireExpr> =
            serde_json::from_value(value).expect("full wire function");
        assert_eq!(function.validate_allocation_contract(), Ok(()));
    }

    #[test]
    fn allocation_summary_rejects_evidence_that_disagrees_with_no_alloc() {
        let mut value = serde_json::json!({
            "name": "guarded",
            "span": {"start": 0, "end": 1},
            "params": [],
            "return_type": "Int",
            "body": 0,
            "exprs": [],
            "attributes": ["no_alloc"],
            "allocation_summary_schema": "reml.allocation-summary/1",
            "allocation_summary": "no_alloc",
            "allocation_evidence": [{
                "schema_version": "reml.allocation-source/1",
                "stable_id": "source",
                "kind": "implicit_lowering",
                "disposition": "may_alloc",
                "span": {"start": 0, "end": 1},
                "contract_owner": "guarded"
            }]
        });
        value["allocation_body_sha256"] =
            serde_json::Value::String(mir_function_allocation_body_sha256(&value).unwrap());
        for disposition in ["may_alloc", "unknown"] {
            value["allocation_evidence"][0]["disposition"] = disposition.into();
            let function: MirFunctionEnvelope<MirWireExpr> =
                serde_json::from_value(value.clone()).unwrap();
            assert_eq!(
                function.validate_allocation_contract(),
                Err("allocation_summary.evidence_mismatch")
            );
        }
    }

    #[test]
    fn allocation_digest_treats_explicit_nested_empty_defaults_as_equivalent() {
        let omitted = serde_json::json!({
            "name": "scoped",
            "params": [],
            "return_type": "Result<Int, AsyncError>",
            "body": 1,
            "exprs": [
                {"id": 0, "ty": "(TaskScope) -> Result<Int, AsyncError>", "kind": {"kind": "lambda", "params": [{"name": "scope", "ty": "TaskScope", "span": {"start": 1, "end": 2}}], "body": 1}},
                {"id": 1, "ty": "Result<Int, AsyncError>", "kind": {"kind": "block", "tail": 0}}
            ]
        });
        let explicit = serde_json::json!({
            "name": "scoped",
            "params": [],
            "return_type": "Result<Int, AsyncError>",
            "body": 1,
            "exprs": [
                {"kind": {"captures": [], "body": 1, "params": [{"ty": "TaskScope", "name": "scope"}], "kind": "lambda"}, "ty": "(TaskScope) -> Result<Int, AsyncError>", "id": 0},
                {"id": 1, "ty": "Result<Int, AsyncError>", "kind": {"kind": "block", "statements": [], "tail": 0}}
            ]
        });

        assert_eq!(
            mir_function_allocation_body_sha256(&omitted).unwrap(),
            mir_function_allocation_body_sha256(&explicit).unwrap()
        );
    }

    #[test]
    fn allocation_digest_keeps_effect_identity_across_wire_encodings() {
        let legacy = serde_json::json!({
            "name": "evaluate",
            "params": [],
            "return_type": "Int64",
            "body": 1,
            "exprs": [
                {"id": 0, "ty": "()", "kind": {"kind": "literal", "value": {"kind": "unit"}}},
                {"id": 1, "ty": "Int64", "kind": {"kind": "perform_call", "call": {
                    "effect_op_id": 7,
                    "effect": {"name": "State::get", "span": {"start": 4, "end": 14}},
                    "argument": 0,
                    "owner": "State",
                    "operation": "get",
                    "handler_identity": "State"
                }}}
            ]
        });
        let canonical = serde_json::json!({
            "name": "evaluate",
            "params": [],
            "return_type": "Int64",
            "body": 1,
            "exprs": [
                {"id": 0, "ty": "()", "kind": {"kind": "literal", "value": {"kind": "unit"}}},
                {"id": 1, "ty": "Int64", "kind": {"kind": "perform_call", "call": {
                    "effect_op_id": 7,
                    "effect": {"name": "State::get"},
                    "argument": 0
                }}}
            ]
        });

        assert_eq!(
            mir_function_allocation_body_sha256(&legacy).unwrap(),
            mir_function_allocation_body_sha256(&canonical).unwrap()
        );
        let mut changed = canonical.clone();
        changed["exprs"][1]["kind"]["call"]["effect_op_id"] = serde_json::json!(8);
        assert_ne!(
            mir_function_allocation_body_sha256(&canonical).unwrap(),
            mir_function_allocation_body_sha256(&changed).unwrap()
        );
    }

    #[test]
    fn roundtrip_omits_default_immutable_lambda_capture() {
        let capture: MirLambdaCapture = serde_json::from_value(serde_json::json!({
            "name": "reader",
            "ty": "Reader"
        }))
        .expect("lambda capture");
        assert_eq!(
            serde_json::to_value(capture).unwrap(),
            serde_json::json!({"name": "reader", "ty": "Reader"})
        );
    }

    #[test]
    fn old_and_future_versions_are_rejected() {
        for version in [
            "frontend-mir/0.2",
            "frontend-mir/0.3",
            "frontend-mir/0.5",
            "frontend-mir/0.6",
            "frontend-mir/0.7",
            "frontend-mir/0.9",
            "frontend-mir/1.0",
        ] {
            assert!(matches!(
                classify_mir_schema_version(Some(version)),
                Err(MirSchemaVersionError::UnsupportedVersion { .. })
            ));
        }
    }

    #[test]
    fn malformed_and_foreign_family_are_distinct() {
        assert!(matches!(
            classify_mir_schema_version(Some("frontend-mir/0.2.1")),
            Err(MirSchemaVersionError::InvalidFormat { .. })
        ));
        assert!(matches!(
            classify_mir_schema_version(Some("backend-mir/0.2")),
            Err(MirSchemaVersionError::UnsupportedFamily { .. })
        ));
    }

    #[test]
    fn envelope_header_and_pilot_expr_roundtrip() {
        let header = MirEnvelopeHeader::current_frontend("0.0.0");
        let encoded = serde_json::to_string(&header).expect("header should serialize");
        let decoded: MirEnvelopeHeader =
            serde_json::from_str(&encoded).expect("header should deserialize");
        assert_eq!(decoded, header);
        assert_eq!(decoded.compatibility(), Ok(MirSchemaCompatibility::Current));

        let expr = MirPilotExpr {
            id: 3,
            ty: "i64".to_string(),
            kind: MirPilotExprKind::Call {
                callee: 1,
                args: vec![2],
            },
        };
        let encoded = serde_json::to_string(&expr).expect("expr should serialize");
        let decoded: MirPilotExpr =
            serde_json::from_str(&encoded).expect("expr should deserialize");
        assert_eq!(decoded, expr);

        let while_expr = MirWireExpr {
            id: 4,
            span: None,
            ty: "()".into(),
            std_api_id: None,
            runtime_call_id: None,
            dict_ref_ids: Vec::new(),
            callable_layout_types: Vec::new(),
            factory_layout: None,
            kind: MirWireExprKind::While {
                condition: 1,
                body: 2,
            },
        };
        let encoded = serde_json::to_string(&while_expr).expect("while should serialize");
        let decoded: MirWireExpr =
            serde_json::from_str(&encoded).expect("while should deserialize");
        assert_eq!(decoded, while_expr);
    }

    #[test]
    fn integer_literal_wire_reads_legacy_signed_input_and_u64_max_exactly() {
        for value in [i128::from(i64::MIN), 42, i128::from(u64::MAX)] {
            let wire =
                format!(r#"{{"kind":"int","value":{value},"raw":"{value}","base":"base10"}}"#);
            let literal = MirScalarLiteral::Int {
                value,
                raw: value.to_string(),
                base: MirIntBase::Base10,
            };
            let json: Value = serde_json::from_str(&wire).unwrap();
            assert_eq!(serde_json::to_value(&literal).unwrap(), json);
            assert_eq!(
                serde_json::from_value::<MirScalarLiteral>(json).unwrap(),
                literal
            );
            assert_eq!(
                serde_json::from_str::<MirScalarLiteral>(&wire).unwrap(),
                literal
            );
        }
    }

    #[test]
    fn primitive_type_tokens_are_fail_closed() {
        assert_eq!(MirPrimitiveType::try_from("i64"), Ok(MirPrimitiveType::I64));
        assert_eq!(MirPrimitiveType::try_from("Int8"), Ok(MirPrimitiveType::I8));
        assert_eq!(MirPrimitiveType::try_from("u32"), Ok(MirPrimitiveType::U32));
        assert_eq!(
            MirPrimitiveType::try_from("Float32"),
            Ok(MirPrimitiveType::F32)
        );
        assert!(matches!(
            MirPrimitiveType::try_from("List<i64>"),
            Err(MirPilotSubsetError::NonPrimitiveType { .. })
        ));
    }

    #[test]
    fn function_parameter_envelope_roundtrip() {
        let function = MirFunctionEnvelope {
            definition: None,
            name: "add".to_string(),
            is_public: true,
            span: MirSpan { start: 0, end: 12 },
            attributes: Vec::new(),
            allocation_summary_schema: Some("reml.allocation-summary/1".to_string()),
            allocation_summary: MirAllocationSummary::NoAlloc,
            allocation_evidence: Vec::new(),
            allocation_body_sha256: None,
            capability_requirements: Vec::new(),
            declared_effects: Vec::new(),
            effects: None,
            effect_details: None,
            call_effects: None,
            params: vec![MirParameter {
                name: "value".to_string(),
                span: MirSpan { start: 4, end: 9 },
                ty: "i64".to_string(),
            }],
            generic_layout_params: Vec::new(),
            varargs: false,
            return_type: "i64".to_string(),
            is_async: false,
            is_unsafe: false,
            body: 0,
            exprs: vec![MirPilotExpr {
                id: 0,
                ty: "i64".to_string(),
                kind: MirPilotExprKind::Literal {
                    value: MirScalarLiteral::Int {
                        value: 1,
                        raw: "1".to_string(),
                        base: MirIntBase::Base10,
                    },
                },
            }],
            dict_ref_ids: Vec::new(),
        };
        let encoded = serde_json::to_string(&function).expect("function should serialize");
        assert!(!encoded.contains("calling_conv"));
        let decoded: MirFunctionEnvelope<MirPilotExpr> =
            serde_json::from_str(&encoded).expect("function should deserialize");
        assert_eq!(decoded, function);
    }

    #[test]
    fn generic_layout_parameter_roundtrip_preserves_copy_identity() {
        let layout = MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".to_string(),
            type_variable: "'t7".to_string(),
            copy_witness_param: Some("__dict_copy_t7".to_string()),
            copy_witness_trait: Some("language.prelude::Copy".to_string()),
            dictionary_params: Vec::new(),
        };
        let encoded = serde_json::to_string(&layout).expect("layout parameter should serialize");
        let decoded: MirGenericLayoutParam =
            serde_json::from_str(&encoded).expect("layout parameter should deserialize");
        assert_eq!(decoded, layout);
    }

    #[test]
    fn effect_handler_variants_roundtrip_without_losing_metadata() {
        let span = MirSpan { start: 1, end: 9 };
        let handler = MirHandlerDecl {
            name: "Counter".into(),
            owner: None,
            entries: vec![
                MirHandlerEntry::Operation {
                    name: "next".into(),
                    params: vec![MirParameter {
                        name: "resume".into(),
                        span,
                        ty: "fn(i64) -> i64".into(),
                    }],
                    body: 3,
                    span,
                },
                MirHandlerEntry::Return {
                    value_ident: "value".into(),
                    body: 4,
                    span,
                },
            ],
            span,
            effect_meta: Some(MirEffectMeta {
                effect_tag: Some("io".into()),
                stage: Some("experimental".into()),
                capability_id: Some("runtime.effects".into()),
            }),
        };
        let variants = vec![
            MirPilotExprKind::PerformCall {
                call: MirEffectCall {
                    effect_op_id: EffectOpId::from_manifest_key("Counter::next"),
                    effect: MirIdentifier {
                        name: "Counter::next".into(),
                        span,
                    },
                    owner: None,
                    argument: 0,
                },
            },
            MirPilotExprKind::Handle { target: 1, handler },
            MirPilotExprKind::Resume { value: 2 },
            MirPilotExprKind::EffectBlock { body: 5 },
        ];
        let encoded = serde_json::to_string(&variants).expect("effect variants should serialize");
        let decoded: Vec<MirPilotExprKind> =
            serde_json::from_str(&encoded).expect("effect variants should deserialize");
        assert_eq!(decoded, variants);
        assert!(encoded.contains("runtime.effects"));
    }

    #[test]
    fn extern_and_native_variants_roundtrip() {
        let span = MirSpan { start: 1, end: 8 };
        let extern_item = MirExternBinding {
            name: "puts".into(),
            span,
            abi: MirExternAbi::C,
            symbol: "puts".into(),
            params: vec![MirExternParameter {
                name: "text".into(),
                ty: "Ptr<U8>".into(),
            }],
            return_type: Some("Int".into()),
            varargs: false,
            calling_convention: Some("c".into()),
            target: None,
            ownership: None,
            ownership_contracts: vec![MirFfiOwnershipContract {
                schema_version: "reml.ffi-ownership/1".into(),
                extern_name: "puts".into(),
                subject: MirFfiOwnershipSubject::Parameter {
                    index: 0,
                    name: "text".into(),
                },
                mode: "borrowed".into(),
                lifetime: Some("call".into()),
                mutability: Some("const".into()),
                nullable: false,
                buffer: None,
                allocator_domain: None,
                destructor_symbol: None,
            }],
            links: vec![extern_links::MirExternLink::Library("c".into())],
        };
        let encoded = serde_json::to_string(&extern_item).expect("extern should serialize");
        assert!(encoded.contains("\"abi\":\"C\""));
        assert!(encoded.contains("reml.ffi-ownership/1"));
        assert_eq!(
            serde_json::from_str::<MirExternBinding>(&encoded).unwrap(),
            extern_item
        );
        let variants = vec![
            MirPilotExprKind::Unsafe { body: 0 },
            MirPilotExprKind::Asm {
                template: "nop".into(),
                outputs: vec![MirAsmOutput {
                    constraint: "=r".into(),
                    target: 0,
                    operand_type: Some(NativeOperandType::Integer {
                        bits: 64,
                        signedness: NativeIntegerSignedness::Signed,
                    }),
                    writeback: Some(NativeWritebackMode::Scalar),
                }],
                inputs: vec![MirAsmInput {
                    constraint: "r".into(),
                    expr: 0,
                    operand_type: Some(NativeOperandType::Integer {
                        bits: 64,
                        signedness: NativeIntegerSignedness::Signed,
                    }),
                }],
                clobbers: vec!["memory".into()],
                options: vec![MirAsmOption::Volatile],
            },
            MirPilotExprKind::LlvmIr {
                result_type: "i64".into(),
                result_abi: Some(NativeOperandType::Integer {
                    bits: 64,
                    signedness: NativeIntegerSignedness::Signed,
                }),
                template: "%0 = add i64 $0, 1".into(),
                inputs: vec![0],
                input_types: vec![NativeOperandType::Integer {
                    bits: 64,
                    signedness: NativeIntegerSignedness::Signed,
                }],
            },
        ];
        let encoded = serde_json::to_string(&variants).expect("native variants should serialize");
        assert_eq!(
            serde_json::from_str::<Vec<MirPilotExprKind>>(&encoded).unwrap(),
            variants
        );
        assert!(serde_json::from_str::<MirAsmOption>("\"future\"").is_err());
    }

    #[test]
    fn native_operand_types_roundtrip_as_tagged_contracts() {
        let types = vec![
            NativeOperandType::Integer {
                bits: 64,
                signedness: NativeIntegerSignedness::Signed,
            },
            NativeOperandType::Float { bits: 32 },
            NativeOperandType::Pointer {
                address_space: 0,
                mutability: NativePointerMutability::Const,
            },
            NativeOperandType::Aggregate {
                layout_id: "tuple.i64.i64".into(),
                pass_mode: NativeAggregatePassMode::Indirect,
            },
            NativeOperandType::Unit,
        ];
        let encoded = serde_json::to_string(&types).expect("native operand types should serialize");
        let decoded: Vec<NativeOperandType> =
            serde_json::from_str(&encoded).expect("native operand types should deserialize");
        assert_eq!(decoded, types);
        assert!(encoded.contains("\"kind\":\"integer\""));
        assert!(encoded.contains("\"signedness\":\"signed\""));
        assert!(encoded.contains("\"pass_mode\":\"indirect\""));
    }

    #[test]
    fn plugin_and_debug_envelopes_roundtrip() {
        let plugin = MirPluginBootstrap {
            schema_version: MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION.into(),
            plugin_id: "plugin.demo".into(),
            plugin_version: "0.1.0".into(),
            bundle_hash: Some("sha256:demo".into()),
            manifest_path: "plugin/reml.toml".into(),
            bundle_manifest_path: None,
            capabilities: vec![MirPluginCapability {
                id: "plugin.demo.audit".into(),
                stage: "beta".into(),
                declared_effects: vec!["audit".into()],
            }],
            entrypoints: vec!["plugin.echo".into()],
            abi_version: Some("reml.bytes.v1".into()),
            runtime_artifacts: vec![MirPluginRuntimeArtifact {
                kind: "wasm".into(),
                target: "native".into(),
                path_or_uri: "plugin/plugin.wasm".into(),
                abi_version: None,
                digest: Some("sha256:demo".into()),
                capability_profile: Some("safe".into()),
            }],
            integrity_status: Some("integrity_checked".into()),
            signature_status: None,
            policy_mode: Some("strict".into()),
        };
        let range = MirDebugRange {
            file_id: 1,
            start: 0,
            end: 4,
            start_line: 1,
            start_column: 1,
            end_line: 1,
            end_column: 5,
        };
        let debug = MirDebugInfo {
            schema_version: MIR_DEBUG_SCHEMA_VERSION.into(),
            sources: vec![MirDebugSource {
                id: 1,
                path: "/workspace/main.reml".into(),
                workspace_relative_path: Some("main.reml".into()),
                line_starts: vec![0],
            }],
            functions: vec![MirDebugFunction {
                name: "main".into(),
                source: range,
            }],
            locations: vec![MirDebugLocation {
                id: 1,
                kind: "expr".into(),
                mir_id: Some(0),
                source: range,
                scope: MirDebugScope {
                    function: "main".into(),
                },
                asm_lines: vec![0],
            }],
        };
        let encoded = serde_json::to_string(&(plugin.clone(), debug.clone()))
            .expect("metadata envelopes should serialize");
        let decoded: (MirPluginBootstrap, MirDebugInfo) =
            serde_json::from_str(&encoded).expect("metadata envelopes should deserialize");
        assert_eq!(decoded, (plugin, debug));
        assert!(encoded.contains("schemaVersion"));
    }

    #[test]
    fn active_envelope_and_all_pattern_variants_roundtrip() {
        let span = MirSpan { start: 0, end: 1 };
        let leaf = || MirPattern {
            span,
            ty: None,
            kind: MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard),
        };
        let patterns = vec![
            leaf(),
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Var { name: "x".into() }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Literal {
                    value: MirScalarLiteral::Unit,
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Tuple {
                    elements: vec![leaf()],
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Record {
                    fields: vec![MirPatternRecordField {
                        key: "x".into(),
                        value: Some(Box::new(leaf())),
                    }],
                    has_rest: true,
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Constructor {
                    name: "Some".into(),
                    args: vec![leaf()],
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Binding {
                    name: "x".into(),
                    pattern: Box::new(leaf()),
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Or {
                    variants: vec![leaf(), leaf()],
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Slice(MirSlicePattern {
                    head: vec![leaf()],
                    rest: Some(MirSliceRest {
                        binding: Some("tail".into()),
                    }),
                    tail: vec![],
                })),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Range {
                    start: Some(Box::new(leaf())),
                    end: None,
                    inclusive: true,
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Tagged(MirTaggedPatternKind::Regex {
                    pattern: "a+".into(),
                }),
            },
            MirPattern {
                span,
                ty: None,
                kind: MirPatternKind::Active(MirActivePatternCall {
                    name: "IsFoo".into(),
                    kind: MirActivePatternKind::Partial,
                    argument: Some(Box::new(leaf())),
                    input_binding: None,
                    miss_target: Some(MirJumpTarget::NextArm),
                }),
            },
        ];
        let encoded = serde_json::to_string(&patterns).expect("patterns should serialize");
        let decoded: Vec<MirPattern> =
            serde_json::from_str(&encoded).expect("patterns should deserialize");
        assert_eq!(decoded, patterns);

        let active = MirActivePatternEnvelope {
            executable: MirExecutableBodyEnvelope {
                name: "IsFoo".into(),
                span,
                params: vec![],
                body: 0,
                exprs: vec![MirPilotExpr {
                    id: 0,
                    ty: "()".into(),
                    kind: MirPilotExprKind::Literal {
                        value: MirScalarLiteral::Unit,
                    },
                }],
                dict_ref_ids: vec![],
            },
            kind: MirActivePatternKind::Partial,
            return_carrier: MirActiveReturnCarrier::OptionLike,
            has_miss_path: true,
        };
        let encoded = serde_json::to_string(&active).expect("active should serialize");
        let decoded: MirActivePatternEnvelope<MirPilotExpr> =
            serde_json::from_str(&encoded).expect("active should deserialize");
        assert_eq!(decoded, active);
    }
}
