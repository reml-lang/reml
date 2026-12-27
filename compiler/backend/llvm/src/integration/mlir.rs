//! 実験用の型付き MIR から MLIR への変換。

use super::MirModuleSpec;
use crate::{TargetMachine, Triple};
use reml_api_ids::StdApiId;
use reml_analysis_model::fixed_integer_semantics::{integer_slice_borrow, FixedIntegerType};
use reml_mir::{
    integer_literal_value, normalize_mir_type_label, MirFunctionEnvelope, MirLoopAction,
    MirPatternKind, MirSumType, MirTaggedPatternKind, MirWireExpr, MirWireExprKind, MirWireStmt,
    MirWireStmtKind,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::{self, Write};
use std::path::Path;

mod abi;
mod adt;
mod array_pattern;
mod buffer;
mod closure;
mod debug;
mod defer;
mod effects;
mod iter;
mod list;
mod loop_expr;
mod numeric;
mod option_value;
mod panic_flow;
mod pattern;
mod propagate;
mod record;
mod result_value;
mod runtime_value;
mod slice;
mod text;
mod tuple;

type Function = MirFunctionEnvelope<MirWireExpr>;
type Scope<'a> = HashMap<&'a str, Binding>;
type Emit<T> = Result<T, Exit>;
const STRING_ABI: &str = "!llvm.struct<(ptr, i64)>";
const ARRAY_BOUNDS_MESSAGE: &str = "array index is out of range";
const INTEGER_OVERFLOW: &str = "integer overflow";
const DIVISION_BY_ZERO: &str = "division by zero";
const I64: ValueType = ValueType::Int(FixedIntegerType {
    signed: true,
    bits: 64,
});
const I32: ValueType = ValueType::Int(FixedIntegerType {
    signed: true,
    bits: 32,
});

#[derive(Clone, PartialEq, Eq)]
enum ValueType {
    Unit,
    TaskI64,
    AsyncError,
    AsyncErrorKind,
    F32,
    F64,
    Char,
    Text,
    Callback,
    Bool,
    Int(FixedIntegerType),
    Range(FixedIntegerType),
    Option(Box<ValueType>),
    Result {
        ok: Box<ValueType>,
        err: Box<ValueType>,
    },
    Adt {
        index: usize,
        arguments: Vec<ValueType>,
    },
    Record(Vec<(String, ValueType)>),
    Tuple(Vec<ValueType>),
    List(Box<ValueType>),
    Iter(Box<ValueType>),
    Buffer(Box<ValueType>),
    Slice {
        element: FixedIntegerType,
        mutable: bool,
    },
    Array {
        element: Box<ValueType>,
        length: i64,
    },
    OwnedSlice(Box<ValueType>),
}

struct TypeParser<'a> {
    sum_types: &'a [MirSumType],
    parameters: &'a [String],
    arguments: &'a [ValueType],
}

impl<'a> TypeParser<'a> {
    fn new(sum_types: &'a [MirSumType]) -> Self {
        Self {
            sum_types,
            parameters: &[],
            arguments: &[],
        }
    }

    fn parse(&self, label: &str) -> Result<ValueType, String> {
        let label = label.trim();
        if let Some((_, argument)) = self
            .parameters
            .iter()
            .zip(self.arguments)
            .find(|(parameter, _)| parameter.as_str() == label)
        {
            return Ok(argument.clone());
        }
        match label {
            "(i64) -> i64" | "(Int) -> Int" | "(Int64) -> Int64" => return Ok(ValueType::Callback),
            "f32" | "Float32" => return Ok(ValueType::F32),
            "f64" | "Float64" | "Float" => return Ok(ValueType::F64),
            "AsyncErrorKind" => return Ok(ValueType::AsyncErrorKind),
            "char" | "Char" => return Ok(ValueType::Char),
            "Str" | "String" | "string" => return Ok(ValueType::Text),
            _ => {}
        }
        if matches!(label, "Bool" | "bool") {
            return Ok(ValueType::Bool);
        }
        if let Some((element, mutable)) = integer_slice_borrow(label) {
            return Ok(ValueType::Slice { element, mutable });
        }
        if let Some(element) = label
            .strip_prefix("Option<")
            .and_then(|inner| inner.strip_suffix('>'))
        {
            return Ok(ValueType::Option(Box::new(self.parse_payload(element)?)));
        }
        if label.starts_with("Result<") {
            return result_value::parse_result_type(label, self);
        }
        if label.starts_with('{') {
            let fields = crate::codegen::labeled_record_fields(label)
                .ok_or_else(|| format!("レコードのフィールド型が不正です: {label}"))?;
            let fields = fields
                .into_iter()
                .map(|(name, ty)| Ok((name, self.parse_payload(&ty)?)))
                .collect::<Result<_, String>>()?;
            return Ok(ValueType::Record(fields));
        }
        if let Some((element, length)) = label
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .and_then(|inner| inner.rsplit_once(';'))
        {
            let length = length
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|length| *length >= 0)
                .ok_or_else(|| format!("固定長配列の長さが不正です: {label}"))?;
            let element = self.parse_owned(element)?;
            if element.is_managed() {
                return Err(format!("配列の要素型は未対応です: {label}"));
            }
            return Ok(ValueType::Array {
                element: Box::new(element),
                length,
            });
        }
        if let Some(element) = label
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            return Ok(ValueType::OwnedSlice(Box::new(self.parse_owned(element)?)));
        }
        if let Some(element) = label
            .strip_prefix("List<")
            .and_then(|inner| inner.strip_suffix('>'))
        {
            return Ok(ValueType::List(Box::new(self.parse_owned(element)?)));
        }
        if let Some(element) = label
            .strip_prefix("Iter<")
            .and_then(|inner| inner.strip_suffix('>'))
        {
            return Ok(ValueType::Iter(Box::new(self.parse_owned(element)?)));
        }
        if let Some(element) = label
            .strip_prefix("Buffer<")
            .and_then(|inner| inner.strip_suffix('>'))
        {
            return Ok(ValueType::Buffer(Box::new(self.parse_owned(element)?)));
        }
        if let Some(endpoint) = label
            .strip_prefix("Range<")
            .or_else(|| label.strip_prefix("RangeInclusive<"))
            .and_then(|inner| inner.strip_suffix('>'))
        {
            if let Ok(ValueType::Int(endpoint)) = self.parse_payload(endpoint) {
                return Ok(ValueType::Range(endpoint));
            }
            return Err(format!("型 {label} は未対応です"));
        }
        if let Some(integer) = FixedIntegerType::from_type_token(label) {
            return Ok(ValueType::Int(integer));
        }
        let (name, arguments) =
            crate::codegen::split_generic_type_token(label).unwrap_or((label, Vec::new()));
        if name == "Tuple" && label.contains('<') {
            if arguments.len() < 2 {
                return Err(format!("タプルには二つ以上の要素型が必要です: {label}"));
            }
            let elements = arguments
                .iter()
                .map(|argument| self.parse_payload(argument))
                .collect::<Result<_, _>>()?;
            return Ok(ValueType::Tuple(elements));
        }
        let Some((index, sum)) = self
            .sum_types
            .iter()
            .enumerate()
            .find(|(_, sum)| sum.name == name)
        else {
            if matches!(label, "Task<i64>" | "Task<Int64>") {
                return Ok(ValueType::TaskI64);
            }
            if label == "AsyncError" {
                return Ok(ValueType::AsyncError);
            }
            return Err(format!("型 {label} は未対応です"));
        };
        if arguments.len() != sum.type_parameters.len() {
            return Err(format!("型 {label} の型引数の個数が一致しません"));
        }
        let arguments = arguments
            .iter()
            .map(|argument| self.parse_payload(argument))
            .collect::<Result<_, _>>()?;
        Ok(ValueType::Adt { index, arguments })
    }

    fn parse_owned(&self, label: &str) -> Result<ValueType, String> {
        let ty = self.parse(label)?;
        if matches!(ty, ValueType::Slice { .. }) {
            return Err(format!("所有値には借用スライスを使えません: {label}"));
        }
        Ok(ty)
    }

    fn parse_payload(&self, label: &str) -> Result<ValueType, String> {
        if normalize_mir_type_label(label) == "()" {
            Ok(ValueType::Unit)
        } else {
            self.parse_owned(label)
        }
    }
}

impl ValueType {
    fn is_managed(&self) -> bool {
        matches!(
            self,
            Self::TaskI64
                | Self::Callback
                | Self::Text
                | Self::AsyncError
                | Self::AsyncErrorKind
                | Self::Option(_)
                | Self::Result { .. }
                | Self::Adt { .. }
                | Self::Record(_)
                | Self::Tuple(_)
                | Self::List(_)
                | Self::Iter(_)
                | Self::Buffer(_)
                | Self::OwnedSlice(_)
        )
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::F32 => formatter.write_str("f32"),
            Self::F64 => formatter.write_str("f64"),
            Self::Char => formatter.write_str("i32"),
            Self::Bool => formatter.write_str("i1"),
            Self::Int(integer) => write!(formatter, "i{}", integer.bits),
            Self::Range(integer) => {
                write!(
                    formatter,
                    "!llvm.struct<(i{bits}, i{bits})>",
                    bits = integer.bits
                )
            }
            Self::Unit
            | Self::TaskI64
            | Self::Callback
            | Self::Text
            | Self::AsyncError
            | Self::AsyncErrorKind
            | Self::Option(_)
            | Self::Result { .. }
            | Self::Adt { .. }
            | Self::Record(_)
            | Self::Tuple(_)
            | Self::List(_)
            | Self::Iter(_)
            | Self::Buffer(_)
            | Self::OwnedSlice(_) => formatter.write_str("!llvm.ptr"),
            Self::Slice { .. } => formatter.write_str(slice::SLICE_ABI),
            Self::Array { element, length } => {
                write!(formatter, "!llvm.array<{length} x {element}>")
            }
        }
    }
}

#[derive(Clone)]
struct Value {
    index: usize,
    ty: ValueType,
}

#[derive(Clone)]
enum Binding {
    Ssa(Value),
    Slot { address: Value, mutable: bool },
}

#[derive(Default)]
struct RuntimeUsage {
    options: Options,
    foreign: abi::Foreign,
    closures: closure::Closures,
    locations: debug::Locations,
    panic_checkpoint: bool,
    panic_raise: bool,
    propagate_panic: bool,
    defer_helpers: usize,
    array_index: bool,
    array_slice: bool,
    text: bool,
    print: bool,
    list: bool,
    adt: bool,
    record: bool,
    tuple_construction: bool,
    tuple_access: bool,
    iter: bool,
    option: bool,
    result: bool,
    buffer: bool,
    numeric: bool,
    runtime_values: bool,
}

enum Exit {
    Diagnostic(String),
    // 現在のブロックは終端し、後続の式へ進まない。
    Terminated,
}

impl From<String> for Exit {
    fn from(message: String) -> Self {
        Self::Diagnostic(message)
    }
}

#[derive(Clone, Copy)]
struct BlockLabel(usize);

impl fmt::Display for BlockLabel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "^reml_bb{}", self.0)
    }
}

#[derive(Clone)]
enum LoopResult {
    Conditional,
    Unit,
    Value(Value),
    Never,
}

#[derive(Clone)]
struct LoopTargets {
    condition: BlockLabel,
    exit: BlockLabel,
    scope: defer::ScopeMark,
    result: LoopResult,
    has_break: bool,
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "%v{}", self.index)
    }
}

#[derive(Clone)]
struct Signature {
    public: bool,
    symbol: String,
    params: Vec<ValueType>,
    result: ValueType,
}

impl Signature {
    fn new(index: usize, function: &Function, sum_types: &[MirSumType]) -> Result<Self, String> {
        let params = function
            .params
            .iter()
            .map(|param| TypeParser::new(sum_types).parse(&param.ty));
        let params = params.collect::<Result<Vec<_>, _>>()?;
        let result = TypeParser::new(sum_types).parse_payload(&function.return_type)?;
        let symbol = if function.is_public {
            abi::public_symbol(function, &params, &result)?
        } else {
            format!("@reml_mlir_fn{index}")
        };
        Ok(Self {
            public: function.is_public,
            symbol,
            params,
            result,
        })
    }
}

/// 実験経路で使う変換列。実行ドライバの記録とバックエンドの実引数で共有する。
pub fn pipeline(optimize: bool, debug_lines: bool) -> String {
    let suffix = if debug_lines {
        ",ensure-debug-info-scope-on-llvm-func"
    } else {
        ""
    };
    let prefix = if optimize {
        "canonicalize,sroa,mem2reg,canonicalize,cse,sccp,loop-invariant-code-motion,canonicalize,cse,"
    } else {
        ""
    };
    format!("builtin.module({prefix}convert-scf-to-cf,convert-arith-to-llvm,convert-cf-to-llvm,convert-func-to-llvm,reconcile-unrealized-casts{suffix})")
}

#[derive(Default, Clone, Copy)]
pub struct Options {
    /// 同期入力で、直接 LLVM と同じ位置にタスクの取消し確認を置いて比較する。
    pub poll_cancellation: bool,
    /// 型付き MIR の行・列をデバッグ行番号表に残す。
    pub debug_lines: bool,
    /// 右辺の先頭で同じ位置を検査済みなら書き込み時の再検査を省く。
    pub reuse_slice_check: bool,
}

/// 検証済みの型付き MIR を、ネイティブ AOT 向けの実験用 MLIR に変換する。
pub fn emit_module(path: &Path, target: &TargetMachine) -> Result<String, String> {
    emit_module_with_options(path, target, Options::default())
}

pub fn emit_module_with_options(
    path: &Path,
    target: &TargetMachine,
    options: Options,
) -> Result<String, String> {
    if !matches!(target.triple, Triple::AppleDarwinArm64 | Triple::LinuxGNU) {
        return Err("macOS arm64 または GNU/Linux x86-64 が必要です".into());
    }
    let spec = MirModuleSpec::from_file(path).map_err(|error| error.to_string())?;
    if !spec.module_bindings.is_empty()
        || !spec.active_patterns.is_empty()
        || !spec.c_structs.is_empty()
        || spec.sync_owner_types.iter().any(|ty| {
            if ty == "(Task<i64>, CancelReason) -> ()"
                && spec
                    .functions
                    .iter()
                    .flat_map(|f| &f.exprs)
                    .any(|e| effects::is_cancel(e.std_api_id))
            {
                return false;
            }
            !matches!(
                TypeParser::new(&spec.sum_types).parse(ty),
                Ok(ValueType::Buffer(_) | ValueType::TaskI64)
            )
        })
        || !spec.qualified_calls.is_empty()
        || !spec.impl_registry_duplicates.is_empty()
        || !spec.impl_registry_unresolved.is_empty()
        || !spec.plugin_bootstrap.is_empty()
        || !spec.runtime_symbols.is_empty()
        || !spec.metadata.is_empty()
        || !spec.test_descriptors.is_empty()
    {
        return Err("モジュールに未対応の宣言またはメタデータがあります".into());
    }

    effects::check_dictionaries(&spec)?;
    let foreign = abi::foreign_functions(&spec, target)?;
    let mut symbols: HashSet<_> = foreign.values().map(|s| s.symbol.clone()).collect();
    let tasks = options.poll_cancellation && spec.functions.iter().flat_map(|f|&f.exprs).any(|e| {
        matches!(&e.kind, MirWireExprKind::PerformCall {call} if call.effect.name == "effect.async.spawn")
    });
    let mut signatures = HashMap::new();
    for (index, function) in spec.functions.iter().enumerate() {
        if function.is_async
            || (function.is_unsafe && foreign.is_empty())
            || function.varargs
            || (function.is_public && (function.name == "main" || function.is_unsafe))
            || !function.attributes.is_empty()
            || !function.generic_layout_params.is_empty()
            || !function.capability_requirements.is_empty()
            || function.call_effects.as_ref().is_some_and(|row| {
                // 関数値を経由すると効果行は未確定になる。公開境界には出さず、
                // 本体と渡される関数を同一モジュール内で個別に検査する。
                (!row.complete && (function.is_public || !closure::has_callback(function)))
                    || row.effects.iter().any(|effect| {
                        !(matches!(effect.as_str(), "io" | "panic" | "mem" | "read" | "write")
                            || effects::has_handler(function, effect)
                            || (tasks && matches!(effect.as_str(), "scheduler" | "async"))
                            || (!foreign.is_empty() && matches!(effect.as_str(), "unsafe" | "ffi")))
                    })
            })
        {
            return Err(format!(
                "関数 {} の宣言または効果は未対応です",
                function.name
            ));
        }
        let signature = Signature::new(index, function, &spec.sum_types)
            .map_err(|error| format!("関数 {}: {error}", function.name))?;
        if !symbols.insert(signature.symbol.clone()) {
            return Err(format!("外部名 {} が重複しています", signature.symbol));
        }
        if signatures
            .insert(function.name.as_str(), signature)
            .is_some()
        {
            return Err(format!("関数 {} が重複しています", function.name));
        }
    }

    let main = signatures.get("main").ok_or("main 関数がありません")?;
    if !main.params.is_empty() || main.result != I64 {
        return Err("エントリーポイントには fn main() -> i64 が必要です".into());
    }

    let mut globals = Vec::new();
    let mut functions = String::new();
    let mut deferred = VecDeque::new();
    let mut runtime = RuntimeUsage {
        options,
        foreign,
        locations: debug::Locations::new(spec.debug.as_ref().filter(|_| options.debug_lines)),
        propagate_panic: tasks || spec.functions.iter().any(panic_flow::needs_panic_unwind),
        ..RuntimeUsage::default()
    };
    for function in &spec.functions {
        FunctionEmitter::new(
            function,
            &signatures,
            &spec.sum_types,
            &mut globals,
            &mut runtime,
            &mut deferred,
        )?
        .emit(&mut functions)?;
    }
    while let Some(action) = deferred.pop_front() {
        FunctionEmitter::new(
            action.function,
            &signatures,
            &spec.sum_types,
            &mut globals,
            &mut runtime,
            &mut deferred,
        )?
        .emit_deferred(action, &mut functions)?;
    }
    let mut module = format!(
        "module attributes {{llvm.target_triple = \"{}\", llvm.data_layout = \"{}\"}} {{\n",
        target.triple, target.data_layout.description
    );
    abi::declare(&mut module, &runtime.foreign);
    module.push_str("  llvm.func @reml_effect_stack_set_stack_base(!llvm.ptr)\n");
    if runtime.panic_checkpoint {
        module.push_str("  llvm.func @reml_panic_generation() -> i64\n");
    }
    if runtime.options.poll_cancellation {
        module.push_str("  llvm.func @reml_native_task_poll_cancellation_v1() -> i1\n");
    }
    if runtime.panic_checkpoint
        || runtime.propagate_panic
        || runtime.panic_raise
        || runtime.options.poll_cancellation
    {
        module.push_str("  llvm.func @reml_panic_finish()\n");
    }
    if runtime.panic_raise {
        module.push_str("  llvm.func @reml_panic_raise(!llvm.ptr, i64)\n");
    }
    if runtime.defer_helpers > 0 {
        module.push_str(
            "  llvm.func @reml_panic_cleanup_enter()\n  llvm.func @reml_panic_cleanup_leave()\n",
        );
    }
    if runtime.array_index {
        writeln!(
            module,
            "  llvm.mlir.global private constant @reml_mlir_array_bounds(\"{ARRAY_BOUNDS_MESSAGE}\")"
        )
        .unwrap();
    }
    if runtime.numeric {
        module.push_str(numeric::DECLARATIONS);
    }
    if runtime.text {
        text::declare(&mut module);
    }
    if runtime.print {
        writeln!(
            module,
            "  llvm.func @reml_std_io_println(!llvm.ptr) -> !llvm.ptr"
        )
        .unwrap();
    }
    if runtime.print || runtime.list || runtime.iter || runtime.buffer || runtime.runtime_values {
        module.push_str("  llvm.func @dec_ref(!llvm.ptr)\n");
    }
    if runtime.runtime_values {
        module.push_str(runtime_value::RUNTIME_DECLARATIONS);
    }
    if runtime.array_slice {
        module.push_str(array_pattern::RUNTIME_DECLARATIONS);
    }
    if runtime.list {
        module.push_str(list::RUNTIME_DECLARATIONS);
    }
    if runtime.adt {
        module.push_str(adt::RUNTIME_DECLARATIONS);
    }
    if runtime.record {
        module.push_str(record::RUNTIME_DECLARATIONS);
    }
    if runtime.tuple_construction {
        module.push_str("  llvm.func @reml_tuple_from(i64, !llvm.ptr) -> !llvm.ptr\n");
    }
    if runtime.tuple_access {
        module.push_str("  llvm.func @reml_tuple_get(!llvm.ptr, i64) -> !llvm.ptr\n");
    }
    if runtime.iter {
        iter::declare_runtime(&mut module);
    }
    if runtime.option {
        module.push_str(option_value::RUNTIME_DECLARATIONS);
    }
    if runtime.result {
        module.push_str(result_value::RUNTIME_DECLARATIONS);
    }
    if runtime.buffer {
        buffer::declare_runtime(&mut module);
    }
    for (index, text) in globals.iter().enumerate() {
        let escaped = text.bytes().fold(String::new(), |mut buffer, byte| {
            write!(buffer, "\\{byte:02X}").unwrap();
            buffer
        });
        writeln!(
            module,
            "  llvm.mlir.global private constant @reml_mlir_str{index}(\"{escaped}\\00\")"
        )
        .unwrap();
    }
    module.push_str(&functions);
    runtime.closures.declare(&mut module);

    // 既存の C ABI エントリーポイントと同じスタック初期化と終了値変換。
    let finish = if runtime.propagate_panic {
        "    llvm.call @reml_panic_finish() : () -> ()\n"
    } else {
        ""
    };
    let main_location = runtime.locations.get("main", None);
    write!(
        module,
        r#"  func.func @main(%argc: i32, %argv: !llvm.ptr) -> i32 {{
    %one = llvm.mlir.constant(1 : i64) : i64
    %stack = llvm.alloca %one x i8 : (i64) -> !llvm.ptr
    llvm.call @reml_effect_stack_set_stack_base(%stack) : (!llvm.ptr) -> ()
    %result = func.call {}() : () -> i64
{finish}    %status = arith.trunci %result : i64 to i32
    func.return %status : i32
  }}{main_location}
}}{main_location}
"#,
        main.symbol
    )
    .unwrap();
    if options.debug_lines {
        return Ok(debug::mark_generated(&module));
    }
    Ok(module)
}

struct FunctionEmitter<'a, 'output> {
    function: &'a Function,
    signatures: &'a HashMap<&'a str, Signature>,
    sum_types: &'a [MirSumType],
    expressions: HashMap<usize, &'a MirWireExpr>,
    active: HashSet<usize>,
    current_expr: Option<usize>,
    in_unsafe: bool,
    globals: &'output mut Vec<String>,
    slots: Vec<Value>,
    managed_slots: Vec<Value>,
    active_owners: Vec<Value>,
    active_defers: Vec<String>,
    active_scopes: Vec<defer::ScopeMark>,
    deferred: &'output mut VecDeque<defer::DeferredFunction<'a>>,
    runtime: &'output mut RuntimeUsage,
    result_type: Option<ValueType>,
    result_return_positions: HashSet<usize>,
    ir: String,
    indent: usize,
    next_value: usize,
    next_label: usize,
    use_cf_branches: bool,
    handlers: Vec<effects::Handler<'a>>,
    loop_targets: Vec<LoopTargets>,
}

impl<'a, 'output> FunctionEmitter<'a, 'output> {
    fn new(
        function: &'a Function,
        signatures: &'a HashMap<&'a str, Signature>,
        sum_types: &'a [MirSumType],
        globals: &'output mut Vec<String>,
        runtime: &'output mut RuntimeUsage,
        deferred: &'output mut VecDeque<defer::DeferredFunction<'a>>,
    ) -> Result<Self, String> {
        let mut expressions = HashMap::new();
        for expr in &function.exprs {
            if expressions.insert(expr.id, expr).is_some() {
                return Err(format!(
                    "関数 {} の MIR 式 {} が重複しています",
                    function.name, expr.id
                ));
            }
        }
        let use_cf_branches = runtime.propagate_panic
            || function.exprs.iter().any(|expr| {
                matches!(
                    expr.kind,
                    MirWireExprKind::Loop { .. }
                        | MirWireExprKind::LoopControl { .. }
                        | MirWireExprKind::WhileMatch { .. }
                        | MirWireExprKind::BreakValue { .. }
                        | MirWireExprKind::Return { .. }
                        | MirWireExprKind::Propagate { .. }
                        | MirWireExprKind::Match { .. }
                )
            });
        let result_type = signatures[function.name.as_str()].result.clone();
        let result_return_positions = if matches!(result_type, ValueType::Result { .. }) {
            result_value::return_positions(function, &expressions)
        } else {
            HashSet::new()
        };
        Ok(Self {
            function,
            signatures,
            sum_types,
            expressions,
            active: HashSet::new(),
            current_expr: None,
            in_unsafe: false,
            globals,
            slots: Vec::new(),
            managed_slots: Vec::new(),
            active_owners: Vec::new(),
            active_defers: Vec::new(),
            active_scopes: Vec::new(),
            deferred,
            runtime,
            result_type: Some(result_type),
            result_return_positions,
            ir: String::new(),
            indent: 4,
            next_value: function.params.len(),
            next_label: 0,
            use_cf_branches,
            handlers: Vec::new(),
            loop_targets: Vec::new(),
        })
    }

    fn emit(mut self, module: &mut String) -> Result<(), String> {
        let signature = &self.signatures[self.function.name.as_str()];
        let mut locals = Scope::new();
        let mut params = Vec::new();
        for (index, (param, ty)) in self
            .function
            .params
            .iter()
            .zip(&signature.params)
            .enumerate()
        {
            let value = Value {
                index,
                ty: ty.clone(),
            };
            params.push(format!("{value}: {ty}"));
            locals.insert(param.name.as_str(), Binding::Ssa(value));
        }
        if signature.result == ValueType::Unit {
            match self.unit_result(self.function.body, &locals) {
                Ok(()) => self.emit_unit_return(),
                Err(Exit::Diagnostic(message)) => return Err(message),
                Err(Exit::Terminated) => {}
            }
            self.write_function(
                module,
                &signature.symbol,
                &params,
                signature.public.then_some(&signature.result),
            );
            return Ok(());
        }
        let result = match self.value(self.function.body, &locals) {
            Ok(value) => Some(value),
            Err(Exit::Diagnostic(message)) => return Err(message),
            Err(Exit::Terminated) => None,
        };
        if let Some(value) = &result {
            if value.ty != signature.result {
                return Err(format!(
                    "関数 {} の戻り値の型が一致しません",
                    self.function.name
                ));
            }
            self.emit_return_value(value);
        }
        self.write_function(module, &signature.symbol, &params, Some(&signature.result));
        Ok(())
    }

    fn write_function(
        self,
        module: &mut String,
        symbol: &str,
        params: &[String],
        result: Option<&ValueType>,
    ) {
        let result = result.map(|ty| format!(" -> {ty}")).unwrap_or_default();
        let visibility = if self.function.is_public
            && self.result_type.is_some()
            && !symbol.starts_with("@reml_mlir_lambda")
        {
            ""
        } else {
            "private "
        };
        writeln!(
            module,
            "  func.func {visibility}{symbol}({}){result} {{",
            params.join(", ")
        )
        .unwrap();
        if !self.slots.is_empty() || !self.managed_slots.is_empty() {
            module.push_str("    %slot_count = llvm.mlir.constant(1 : i64) : i64\n");
        }
        // 反復中の束縛も、領域の確保は関数の入口で一度だけ行う。
        for slot in self.slots {
            writeln!(
                module,
                "    {slot} = llvm.alloca %slot_count x {} : (i64) -> !llvm.ptr",
                slot.ty
            )
            .unwrap();
        }
        if !self.managed_slots.is_empty() {
            module.push_str("    %null_ref = llvm.mlir.zero : !llvm.ptr\n");
            for slot in self.managed_slots {
                writeln!(
                    module,
                    "    {slot} = llvm.alloca %slot_count x !llvm.ptr : (i64) -> !llvm.ptr\n    llvm.store %null_ref, {slot} : !llvm.ptr, !llvm.ptr"
                )
                .unwrap();
            }
        }
        module.push_str(&self.ir);
        let location = self.runtime.locations.get(&self.function.name, None);
        writeln!(module, "  }}{location}").unwrap();
    }

    fn line(&mut self, operation: fmt::Arguments<'_>) {
        let start = self.ir.len();
        write!(self.ir, "{:indent$}{operation}", "", indent = self.indent).unwrap();
        // 領域を持つ命令は閉じ括弧の後だけに位置を付ける。ブロックラベルは命令ではない。
        let text = self.ir[start..].trim();
        if self.runtime.options.debug_lines && !text.ends_with('{') && !text.ends_with(':') {
            let location = self
                .runtime
                .locations
                .get(&self.function.name, self.current_expr);
            self.ir.push_str(location);
        }
        self.ir.push('\n');
    }

    fn fresh(&mut self, ty: ValueType) -> Value {
        Value {
            index: self.new_value_index(),
            ty,
        }
    }

    fn new_value_index(&mut self) -> usize {
        let index = self.next_value;
        self.next_value += 1;
        index
    }

    fn new_label(&mut self) -> BlockLabel {
        let label = BlockLabel(self.next_label);
        self.next_label += 1;
        label
    }
    fn expression(&self, id: usize) -> Result<&'a MirWireExpr, String> {
        self.expressions
            .get(&id)
            .copied()
            .ok_or_else(|| format!("関数 {} の MIR 式 {id} がありません", self.function.name))
    }

    fn error(&self, expr: &MirWireExpr, message: impl fmt::Display) -> Exit {
        let span = expr.span.unwrap_or(self.function.span);
        format!(
            "関数 {} の MIR 式 {} (バイト {}..{}): {message}",
            self.function.name, expr.id, span.start, span.end
        )
        .into()
    }

    fn value(&mut self, id: usize, locals: &Scope<'a>) -> Emit<Value> {
        let expr = self.expression(id)?;
        if !self.active.insert(id) {
            return Err(self.error(expr, "式の参照が循環しています"));
        }
        let outer = self.current_expr.replace(id);
        let result = self.lower_value(expr, locals);
        self.current_expr = outer;
        self.active.remove(&id);
        result
    }

    fn check_expression_contract(&self, expr: &MirWireExpr) -> Emit<()> {
        if (expr.std_api_id.is_some()
            && !numeric::is_round(expr.std_api_id)
            && !effects::is_join(expr.std_api_id)
            && !effects::is_cancel(expr.std_api_id)
            && iter::Source::from_id(expr.std_api_id).is_none()
            && buffer::Operation::from_id(expr.std_api_id).is_none())
            || expr.runtime_call_id.is_some()
            || !expr.callable_layout_types.is_empty()
            || expr.factory_layout.is_some()
        {
            return Err(self.error(expr, "未対応の呼び出し契約です"));
        }
        Ok(())
    }

    fn lower_value(&mut self, expr: &'a MirWireExpr, locals: &Scope<'a>) -> Emit<Value> {
        self.check_expression_contract(expr)?;
        if let MirWireExprKind::Propagate { expr: operand } = expr.kind {
            return self.propagate_value(expr, operand, locals);
        }
        if expr.ty == "Never"
            || matches!(
                expr.kind,
                MirWireExprKind::LoopControl { .. }
                    | MirWireExprKind::BreakValue { .. }
                    | MirWireExprKind::Return { .. }
                    | MirWireExprKind::Panic { .. }
            )
        {
            self.lower_unit(expr, locals)?;
            return Err(self.error(expr, "発散する式が通常に完了しました"));
        }
        if normalize_mir_type_label(&expr.ty) == "()" {
            self.lower_unit(expr, locals)?;
            // 束縛などで値が必要なときだけ、既存の単位値の表現を使う。
            let unit = self.fresh(ValueType::Unit);
            self.line(format_args!("{unit} = llvm.mlir.zero : !llvm.ptr"));
            return Ok(unit);
        }
        let ty = TypeParser::new(self.sum_types)
            .parse(&expr.ty)
            .map_err(|error| self.error(expr, error))?;
        let result = match &expr.kind {
            MirWireExprKind::AsCast {
                expr: operand,
                target,
            } => {
                let input = self.value(*operand, locals)?;
                self.numeric_cast(expr, input, *target, &ty)?
            }
            MirWireExprKind::Literal { .. } if ty == ValueType::Text => {
                let text = self.string_literal(expr)?;
                self.box_text_literal(text)
            }
            MirWireExprKind::Literal { value } => {
                let literal = match (&ty, value["kind"].as_str()) {
                    (ValueType::Int(integer), Some("int")) => {
                        integer_literal_value(&value["value"])
                            .filter(|number| {
                                integer
                                    .bounds()
                                    .is_some_and(|(min, max)| (min..=max).contains(number))
                            })
                            .map(|number| number.to_string())
                    }
                    (ValueType::F32, Some("float")) => value["raw"]
                        .as_str()
                        .and_then(|s| s.replace('_', "").parse::<f32>().ok())
                        .map(|x| format!("0x{:08X}", x.to_bits())),
                    (ValueType::F64, Some("float")) => value["raw"]
                        .as_str()
                        .and_then(|s| s.replace('_', "").parse::<f64>().ok())
                        .map(|x| format!("0x{:016X}", x.to_bits())),
                    (ValueType::Char, Some("char")) => value["value"]
                        .as_str()
                        .and_then(|s| s.parse::<char>().ok())
                        .map(|c| (c as u32).to_string()),
                    (ValueType::Bool, Some("bool")) => value["value"]
                        .as_bool()
                        .map(|value| u8::from(value).to_string()),
                    _ => None,
                }
                .ok_or_else(|| self.error(expr, "リテラルが型に適合しません"))?;
                let result = self.fresh(ty.clone());
                self.line(format_args!("{result} = arith.constant {literal} : {ty}"));
                result
            }
            MirWireExprKind::Identifier { ident }
                if matches!(ty, ValueType::Option(_))
                    && ident["name"].as_str() == Some("None")
                    && !locals.contains_key("None") =>
            {
                self.option_none(ty.clone())
            }
            MirWireExprKind::Identifier { ident } => {
                if ty == ValueType::Callback
                    && ident["name"]
                        .as_str()
                        .is_some_and(|s| !locals.contains_key(s))
                {
                    return self.closure(expr, locals, false);
                }
                if let Some(variant) = ident["name"]
                    .as_str()
                    .filter(|name| {
                        !locals.contains_key(*name) && !self.signatures.contains_key(*name)
                    })
                    .and_then(|name| self.adt_variant(&ty, name))
                {
                    return self.adt_constructor(expr, &ty, variant, &[], locals);
                }
                let mut value = self.load_local(expr, locals)?;
                if slice::can_reborrow(&value.ty, &ty) {
                    value.ty = ty.clone();
                }
                value
            }
            MirWireExprKind::Lambda { .. } if ty == ValueType::Callback => {
                self.closure(expr, locals, false)?
            }
            MirWireExprKind::Handle { target, handler } if ty == I64 => {
                self.handle_operation(expr, *target, handler, locals)?
            }
            MirWireExprKind::PerformCall { call } if ty == I64 => {
                self.perform_local(expr, call, locals)?
            }
            MirWireExprKind::PerformCall { call } if ty == ValueType::TaskI64 => {
                self.spawn_task(expr, call, locals)?
            }
            MirWireExprKind::Call {
                args,
                extern_binding: None,
                ..
            } if effects::is_join(expr.std_api_id) => self.join_task(expr, args, locals, &ty)?,
            MirWireExprKind::Unsafe { body } if !self.runtime.foreign.is_empty() => {
                let previous = std::mem::replace(&mut self.in_unsafe, true);
                let value = self.value(*body, locals);
                self.in_unsafe = previous;
                value?
            }
            MirWireExprKind::Call {
                args,
                extern_binding: Some(binding),
                ..
            } => self
                .foreign_call(expr, binding, args, locals, &ty)?
                .ok_or_else(|| self.error(expr, "外部関数に戻り値がありません"))?,
            MirWireExprKind::Block {
                tail: Some(tail), ..
            } => {
                let value = self.in_block_value_scope(expr.id, |emitter| {
                    let locals = emitter.block_scope(expr, locals)?;
                    emitter.value(*tail, &locals)
                })?;
                self.track_managed(value)
            }
            MirWireExprKind::IfElse { .. } => self
                .conditional(expr, locals, Some(&ty))?
                .ok_or_else(|| self.error(expr, "分岐結果がありません"))?,
            MirWireExprKind::Match { target, arms, .. } => self
                .match_container(expr, *target, arms, locals, Some(&ty))?
                .ok_or_else(|| self.error(expr, "照合結果がありません"))?,
            MirWireExprKind::Loop { body } => {
                let result = self.fresh(ty.clone());
                self.unconditional_loop(*body, LoopResult::Value(result), locals)?
                    .ok_or_else(|| self.error(expr, "loop の結果がありません"))?
            }
            MirWireExprKind::Binary {
                operator,
                left,
                right,
            } => self.binary(expr, operator, *left, *right, locals)?,
            MirWireExprKind::Record {
                fields,
                c_struct: false,
                ..
            } => self.record_literal(expr, &ty, fields, locals)?,
            MirWireExprKind::FieldAccess { target, field } => {
                let record = self.value(*target, locals)?;
                self.record_field(expr, &record, field)?
            }
            MirWireExprKind::Tuple { elements } => {
                self.tuple_literal(expr, &ty, elements, locals)?
            }
            MirWireExprKind::TupleAccess { target, index } => {
                let target = self.value(*target, locals)?;
                self.tuple_element(expr, &target, *index)?
            }
            MirWireExprKind::Array { elements } if matches!(ty, ValueType::List(_)) => {
                self.list_literal(&ty, elements, locals)?
            }
            MirWireExprKind::Array { elements } => {
                self.array_literal(expr, &ty, elements, locals)?
            }
            MirWireExprKind::ArrayLength { target } => {
                let target = self.value(*target, locals)?;
                match target.ty {
                    ValueType::Array { length, .. } => self.integer_constant(length, I64),
                    ValueType::Slice { .. } => self.slice_length(&target),
                    ValueType::OwnedSlice(_) => self.sequence_length(&target),
                    _ => return Err(self.error(expr, "長さの取得には配列かスライスが必要です")),
                }
            }
            MirWireExprKind::Index { target, index } => {
                self.array_index(*target, *index, locals)?
            }
            MirWireExprKind::IterOpen { source } => self.iter_open(expr, *source, locals)?,
            MirWireExprKind::IterNext { cursor } => self.iter_next(expr, *cursor, locals)?,
            MirWireExprKind::Call {
                callee,
                args,
                extern_binding: None,
            } => {
                let callee = self.expression(*callee)?;
                if ty == I64
                    && (Self::local_binding(callee, locals).is_some()
                        || !matches!(callee.kind, MirWireExprKind::Identifier { .. }))
                {
                    return self.indirect_call(expr, callee.id, args, locals);
                }
                if numeric::is_round(expr.std_api_id) {
                    return self.round_to(expr, callee, args, locals, &ty);
                }
                if let Some(source) = iter::Source::from_id(expr.std_api_id) {
                    return self.iter_source(expr, &ty, source, callee, args, locals);
                }
                if let Some(operation) = self.buffer_operation(expr, callee)? {
                    return self.buffer_value(expr, &ty, operation, args, locals);
                }
                let MirWireExprKind::Identifier { ident } = &callee.kind else {
                    return Err(self.error(expr, "直接呼び出しのみ対応しています"));
                };
                if let Some(name) = ident["name"].as_str().filter(|name| {
                    !locals.contains_key(*name) && !self.signatures.contains_key(*name)
                }) {
                    match &ty {
                        ValueType::Option(_) if name == "Some" => {
                            return self.option_some(expr, &ty, args, locals)
                        }
                        ValueType::Result { .. } => {
                            if let Some(variant) = result_value::Variant::from_name(name) {
                                return self.result_constructor(expr, &ty, variant, args, locals);
                            }
                        }
                        ValueType::Adt { .. } => {
                            if let Some(variant) = self.adt_variant(&ty, name) {
                                return self.adt_constructor(expr, &ty, variant, args, locals);
                            }
                        }
                        _ => {}
                    }
                }
                self.direct_call(expr, ident, args, locals, &ty)?
                    .ok_or_else(|| self.error(expr, "呼び出しの戻り値が必要です"))?
            }
            _ => return Err(self.error(expr, "式は実験経路の対象外です")),
        };
        if result.ty != ty {
            return Err(self.error(expr, "式の型が一致しません"));
        }
        Ok(result)
    }

    fn direct_call(
        &mut self,
        expr: &MirWireExpr,
        ident: &serde_json::Value,
        args: &[usize],
        locals: &Scope<'a>,
        expected: &ValueType,
    ) -> Emit<Option<Value>> {
        let signature = ident["name"]
            .as_str()
            .filter(|name| !locals.contains_key(name))
            .and_then(|name| self.signatures.get(name))
            .ok_or_else(|| self.error(expr, "MIR 内の呼び出し先が見つかりません"))?;
        if signature.params.len() != args.len() {
            return Err(self.error(expr, "引数の数が一致しません"));
        }
        let values = args
            .iter()
            .zip(&signature.params)
            .map(|(id, ty)| {
                let value = if matches!(ty, ValueType::Slice { .. }) {
                    self.slice_argument(*id, ty, locals)?
                } else {
                    self.value(*id, locals)?
                };
                if value.ty != *ty {
                    return Err(self.error(expr, "引数の型が一致しません"));
                }
                Ok(value.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let types = signature
            .params
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        if signature.result != *expected {
            return Err(self.error(expr, "呼び出しの戻り値型が一致しません"));
        }
        let call = format!(
            "func.call {}({}) : ({})",
            signature.symbol,
            values.join(", "),
            types.join(", ")
        );
        let result = (*expected != ValueType::Unit || signature.public)
            .then(|| self.fresh(expected.clone()));
        let emit = |emitter: &mut Self| match &result {
            Some(value) => emitter.line(format_args!("{value} = {call} -> {expected}")),
            None => emitter.line(format_args!("{call} -> ()")),
        };
        if self.runtime.propagate_panic {
            self.checked_runtime_call(emit);
        } else {
            emit(self);
        }
        Ok(result.map(|value| self.track_managed(value)))
    }

    fn binary(
        &mut self,
        expr: &MirWireExpr,
        operator: &str,
        left_id: usize,
        right_id: usize,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let left = self.value(left_id, locals)?;
        let right = self.value(right_id, locals)?;
        if left.ty != right.ty {
            return Err(self.error(expr, "二項演算のオペランドの型が一致しません"));
        }
        match left.ty {
            ValueType::F32 | ValueType::F64 => {
                return self.float_binary(expr, operator, &left, &right)
            }
            ValueType::Text => return self.text_binary(expr, operator, &left, &right),
            _ => {}
        }
        if let (".." | "..=", ValueType::Int(endpoint)) = (operator, &left.ty) {
            // 範囲の端点をインラインに保持する。ローカル束縛や関数間の受け渡しも値渡し。
            let ty = ValueType::Range(*endpoint);
            let empty = self.fresh(ty.clone());
            let with_start = self.fresh(ty.clone());
            let range = self.fresh(ty.clone());
            self.line(format_args!("{empty} = llvm.mlir.undef : {ty}"));
            self.line(format_args!(
                "{with_start} = llvm.insertvalue {left}, {empty}[0] : {ty}"
            ));
            self.line(format_args!(
                "{range} = llvm.insertvalue {right}, {with_start}[1] : {ty}"
            ));
            return Ok(range);
        }
        if let ValueType::Int(integer) = left.ty {
            match operator {
                "+" => return Ok(self.integer_with_overflow("add", integer, &left, &right)),
                "-" => return Ok(self.integer_with_overflow("sub", integer, &left, &right)),
                "*" => return Ok(self.integer_with_overflow("mul", integer, &left, &right)),
                "/" | "%" => {
                    let constant = match &self.expression(right_id)?.kind {
                        MirWireExprKind::Literal { value } => {
                            integer_literal_value(&value["value"])
                        }
                        _ => None,
                    };
                    return Ok(self.checked_div_rem(
                        operator == "/",
                        integer,
                        &left,
                        &right,
                        constant,
                    ));
                }
                _ => {}
            }
        }
        let predicate = match (operator, &left.ty) {
            ("==", ValueType::Bool | ValueType::Char | ValueType::Int(_)) => "eq",
            ("!=", ValueType::Bool | ValueType::Char | ValueType::Int(_)) => "ne",
            ("<", ValueType::Char) => "ult",
            ("<=", ValueType::Char) => "ule",
            (">", ValueType::Char) => "ugt",
            (">=", ValueType::Char) => "uge",
            ("<", ValueType::Int(integer)) => {
                if integer.signed {
                    "slt"
                } else {
                    "ult"
                }
            }
            ("<=", ValueType::Int(integer)) => {
                if integer.signed {
                    "sle"
                } else {
                    "ule"
                }
            }
            (">", ValueType::Int(integer)) => {
                if integer.signed {
                    "sgt"
                } else {
                    "ugt"
                }
            }
            (">=", ValueType::Int(integer)) => {
                if integer.signed {
                    "sge"
                } else {
                    "uge"
                }
            }
            _ => return Err(self.error(expr, format_args!("演算 {operator} は未対応です"))),
        };
        let result = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{result} = arith.cmpi {predicate}, {left}, {right} : {}",
            left.ty
        ));
        Ok(result)
    }

    fn integer_constant(&mut self, number: impl fmt::Display, ty: ValueType) -> Value {
        let value = self.fresh(ty.clone());
        self.line(format_args!("{value} = arith.constant {number} : {ty}"));
        value
    }

    fn array_literal(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        elements: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let ValueType::Array { element, length } = ty else {
            return Err(self.error(expr, "固定長配列のリテラルが必要です"));
        };
        if i64::try_from(elements.len()).ok() != Some(*length) {
            return Err(self.error(expr, "配列の長さと要素数が一致しません"));
        }
        let mut array = self.fresh(ty.clone());
        self.line(format_args!("{array} = llvm.mlir.undef : {ty}"));
        for (position, id) in elements.iter().enumerate() {
            let value = self.value(*id, locals)?;
            if &value.ty != element.as_ref() {
                return Err(self.error(self.expression(*id)?, "配列要素の型が一致しません"));
            }
            let updated = self.fresh(ty.clone());
            self.line(format_args!(
                "{updated} = llvm.insertvalue {value}, {array}[{position}] : {ty}"
            ));
            array = updated;
        }
        Ok(array)
    }

    fn array_index(&mut self, target: usize, index: usize, locals: &Scope<'a>) -> Emit<Value> {
        let target_expr = self.expression(target)?;
        let index_expr = self.expression(index)?;
        let ty = TypeParser::new(self.sum_types)
            .parse(&target_expr.ty)
            .map_err(|error| self.error(target_expr, error))?;
        if let ValueType::OwnedSlice(element) = &ty {
            let slice = self.value(target, locals)?;
            let index = self.value(index, locals)?;
            if index.ty != I64 {
                return Err(self.error(index_expr, "スライスの添字には i64 が必要です"));
            }
            let length = self.sequence_length(&slice);
            self.check_array_bounds(&index, &length);
            return Ok(self.sequence_item(&slice, &index, element));
        }
        let (element, address, length) = match &ty {
            ValueType::Array { element, length } => {
                let address = match Self::local_binding(target_expr, locals) {
                    Some(Binding::Slot { address, mutable })
                        if !mutable
                            || matches!(
                                index_expr.kind,
                                MirWireExprKind::Literal { .. }
                                    | MirWireExprKind::Identifier { .. }
                            ) =>
                    {
                        self.check_expression_contract(target_expr)?;
                        if address.ty != ty {
                            return Err(self.error(target_expr, "配列の型が一致しません"));
                        }
                        address.clone()
                    }
                    // 添字式が配列を書き換え得る場合も、先に評価した配列を保持する。
                    _ => {
                        let array = self.value(target, locals)?;
                        self.store_in_slot(&array)
                    }
                };
                (
                    element.as_ref().clone(),
                    address.to_string(),
                    self.integer_constant(*length, I64),
                )
            }
            ValueType::Slice { element, .. } => {
                let slice = self.value(target, locals)?;
                (
                    ValueType::Int(*element),
                    self.slice_data(&slice),
                    self.slice_length(&slice),
                )
            }
            _ => {
                return Err(self.error(
                    target_expr,
                    "添字での読み取りには固定長配列か借用スライスが必要です",
                ))
            }
        };
        let index = self.value(index, locals)?;
        if index.ty != I64 {
            return Err(self.error(index_expr, "配列と借用スライスの添字には i64 が必要です"));
        }

        self.check_array_bounds(&index, &length);
        let result = self.fresh(element.clone());
        let suffix = result.index;
        let (indices, pointee) = if matches!(ty, ValueType::Slice { .. }) {
            (index.to_string(), &element)
        } else {
            (format!("0, {index}"), &ty)
        };
        self.line(format_args!(
            "%element_{suffix} = llvm.getelementptr {address}[{indices}] : (!llvm.ptr, i64) -> !llvm.ptr, {pointee}"
        ));
        self.line(format_args!(
            "{result} = llvm.load %element_{suffix} : !llvm.ptr -> {element}"
        ));
        Ok(result)
    }

    fn check_array_bounds(&mut self, index: &Value, length: &Value) {
        let invalid = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{invalid} = arith.cmpi uge, {index}, {length} : i64"
        ));
        self.panic_if(&invalid, self.scope_mark(), None, Self::raise_array_bounds);
    }

    fn raise_array_bounds(&mut self) {
        self.runtime.array_index = true;
        let suffix = self.new_value_index();
        self.line(format_args!(
            "%bounds_{suffix} = llvm.mlir.addressof @reml_mlir_array_bounds : !llvm.ptr"
        ));
        self.raise_message(&format!("%bounds_{suffix}"), ARRAY_BOUNDS_MESSAGE.len());
    }

    fn integer_with_overflow(
        &mut self,
        op: &str,
        integer: FixedIntegerType,
        left: &Value,
        right: &Value,
    ) -> Value {
        let sign = if integer.signed { 's' } else { 'u' };
        let ty = &left.ty;
        let pair_ty = format!("!llvm.struct<({ty}, i1)>");
        let pair = format!("%integer_with_overflow_{}", self.new_value_index());
        self.line(format_args!(
            "{pair} = \"llvm.intr.{sign}{op}.with.overflow\"({left}, {right}) : ({ty}, {ty}) -> {pair_ty}"
        ));
        let overflow = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{overflow} = llvm.extractvalue {pair}[1] : {pair_ty}"
        ));
        self.panic_if_integer(&overflow, INTEGER_OVERFLOW);
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = llvm.extractvalue {pair}[0] : {pair_ty}"
        ));
        result
    }

    fn checked_div_rem(
        &mut self,
        divide: bool,
        integer: FixedIntegerType,
        left: &Value,
        right: &Value,
        constant: Option<i128>,
    ) -> Value {
        let ty = &left.ty;
        let op = match (divide, integer.signed) {
            (true, true) => "sdiv",
            (true, false) => "udiv",
            (false, true) => "srem",
            (false, false) => "urem",
        };
        match constant {
            Some(0) => {
                let failed = self.integer_constant(1, ValueType::Bool);
                self.panic_if_integer(&failed, DIVISION_BY_ZERO);
                // 失敗時は継続の型を満たす仮の値だけを生成する。
                return self.integer_constant(0, ty.clone());
            }
            Some(-1) if integer.signed && !divide => {
                return self.integer_constant(0, ty.clone());
            }
            Some(divisor) if !integer.signed || divisor != -1 => {
                return self.integer_div_rem(op, left, right);
            }
            _ => {}
        }

        let is_zero = self.integer_equal_constant(right, 0);
        let check_overflow = integer.signed && divide;
        let failed = if check_overflow {
            let (minimum, _) = integer.bounds().expect("固定幅整数");
            let is_minimum = self.integer_equal_constant(left, minimum);
            let is_minus_one = self.integer_equal_constant(right, -1);
            let overflow = self.fresh(ValueType::Bool);
            self.line(format_args!(
                "{overflow} = arith.andi {is_minimum}, {is_minus_one} : i1"
            ));
            let invalid = self.fresh(ValueType::Bool);
            self.line(format_args!(
                "{invalid} = arith.ori {is_zero}, {overflow} : i1"
            ));
            invalid
        } else {
            is_zero.clone()
        };
        self.panic_if_value(
            &failed,
            ty,
            |emitter| {
                if check_overflow {
                    emitter.raise_division_failure(&is_zero);
                } else {
                    emitter.raise_integer_failure(DIVISION_BY_ZERO);
                }
            },
            |emitter| {
                if integer.signed && !divide {
                    // -1 を 1 に置き換え、LLVM でも MIN % -1 の結果を 0 にする。
                    let is_minus_one = emitter.integer_equal_constant(right, -1);
                    let one = emitter.integer_constant(1, ty.clone());
                    let divisor = emitter.fresh(ty.clone());
                    emitter.line(format_args!(
                        "{divisor} = arith.select {is_minus_one}, {one}, {right} : {ty}"
                    ));
                    emitter.integer_div_rem(op, left, &divisor)
                } else {
                    emitter.integer_div_rem(op, left, right)
                }
            },
        )
    }

    fn integer_equal_constant(&mut self, value: &Value, constant: i128) -> Value {
        let ty = &value.ty;
        let constant = self.integer_constant(constant, ty.clone());
        let result = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{result} = arith.cmpi eq, {value}, {constant} : {ty}"
        ));
        result
    }

    fn integer_div_rem(&mut self, op: &str, left: &Value, right: &Value) -> Value {
        let ty = &left.ty;
        let result = self.fresh(ty.clone());
        self.line(format_args!("{result} = llvm.{op} {left}, {right} : {ty}"));
        result
    }

    fn panic_if_integer(&mut self, failed: &Value, message: &str) {
        self.panic_if(failed, self.scope_mark(), None, |emitter| {
            emitter.raise_integer_failure(message);
        });
    }

    fn raise_integer_failure(&mut self, message: &str) {
        let data = self.string_address(message);
        self.raise_message(&data, message.len());
    }

    fn raise_division_failure(&mut self, is_zero: &Value) {
        let zero_data = self.string_address(DIVISION_BY_ZERO);
        let overflow_data = self.string_address(INTEGER_OVERFLOW);
        let data = format!("%division_panic_data_{}", self.new_value_index());
        self.line(format_args!(
            "{data} = llvm.select {is_zero}, {zero_data}, {overflow_data} : i1, !llvm.ptr"
        ));
        let zero_length = self.integer_constant(DIVISION_BY_ZERO.len(), I64);
        let overflow_length = self.integer_constant(INTEGER_OVERFLOW.len(), I64);
        let length = self.fresh(I64);
        self.line(format_args!(
            "{length} = arith.select {is_zero}, {zero_length}, {overflow_length} : i64"
        ));
        self.raise_message_with_length(&data, &length);
    }

    fn block_scope(&mut self, block: &'a MirWireExpr, locals: &Scope<'a>) -> Emit<Scope<'a>> {
        let MirWireExprKind::Block {
            statements,
            defers,
            defer_lifo,
            ..
        } = &block.kind
        else {
            unreachable!("ブロック式の MIR が必要です");
        };
        // 登録位置を持たない旧形式では、制御移動時に到達済みの予約を判定できない。
        if (!defers.is_empty() || !defer_lifo.is_empty())
            && !statements
                .iter()
                .any(|stmt| matches!(stmt.kind, MirWireStmtKind::Defer { .. }))
        {
            return Err(self.error(block, "defer の登録位置を表す MIR 文が必要です"));
        }
        let mut locals = locals.clone();
        for statement in statements {
            self.statement(statement, &mut locals)?;
        }
        Ok(locals)
    }

    fn statement(&mut self, statement: &'a MirWireStmt, locals: &mut Scope<'a>) -> Emit<()> {
        match &statement.kind {
            MirWireStmtKind::Let {
                pattern,
                value,
                mutable,
            } => match &pattern.kind {
                MirPatternKind::Tagged(MirTaggedPatternKind::Var { name }) => {
                    let value = self.in_value_scope(|emitter| emitter.value(*value, locals))?;
                    let binding = if value.ty.is_managed() {
                        Binding::Slot {
                            address: self.owned_slot(&value),
                            mutable: *mutable,
                        }
                    } else if *mutable || matches!(value.ty, ValueType::Array { .. }) {
                        Binding::Slot {
                            address: self.store_in_slot(&value),
                            mutable: *mutable,
                        }
                    } else {
                        Binding::Ssa(value)
                    };
                    locals.insert(name, binding);
                    Ok(())
                }
                MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard) => {
                    self.in_scope(|emitter| emitter.discard(*value, locals))
                }
                _ => Err(self.error(self.expression(*value)?, "束縛パターンは未対応です")),
            },
            MirWireStmtKind::Assign { target, value } => {
                let target = self.expression(*target)?;
                if let MirWireExprKind::Index {
                    target: sequence,
                    index,
                } = target.kind
                {
                    return self
                        .in_scope(|emitter| emitter.write_slice(sequence, index, *value, locals));
                }
                if !matches!(target.kind, MirWireExprKind::Identifier { .. }) {
                    return Err(self.error(target, "局所変数への代入のみ対応しています"));
                }
                let Some(Binding::Slot {
                    address,
                    mutable: true,
                }) = Self::local_binding(target, locals)
                else {
                    return Err(self.error(target, "代入先に可変束縛が必要です"));
                };
                self.in_scope(|emitter| {
                    let value = emitter.value(*value, locals)?;
                    if value.ty != address.ty {
                        return Err(emitter.error(target, "代入する値の型が一致しません"));
                    }
                    if value.ty.is_managed() {
                        emitter.retain_managed(&value);
                        emitter.release_slot(address);
                    }
                    emitter.store(address, &value);
                    Ok(())
                })
            }
            MirWireStmtKind::Expr { expr } => {
                self.in_scope(|emitter| emitter.discard(*expr, locals))
            }
            MirWireStmtKind::Defer { expr } => {
                self.register_defer(*expr, locals);
                Ok(())
            }
            _ => {
                let span = statement.span.unwrap_or(self.function.span);
                Err(format!(
                    "関数 {} のバイト {}..{} の文は未対応です",
                    self.function.name, span.start, span.end
                )
                .into())
            }
        }
    }

    fn local_binding<'scope>(
        expr: &MirWireExpr,
        locals: &'scope Scope<'a>,
    ) -> Option<&'scope Binding> {
        let MirWireExprKind::Identifier { ident } = &expr.kind else {
            return None;
        };
        locals.get(ident["name"].as_str()?)
    }

    fn load_local(&mut self, expr: &MirWireExpr, locals: &Scope<'a>) -> Emit<Value> {
        let binding = Self::local_binding(expr, locals)
            .ok_or_else(|| self.error(expr, "局所変数が見つかりません"))?;
        let value = self.read_binding(binding);
        self.retain_managed(&value);
        Ok(self.track_managed(value))
    }

    fn read_binding(&mut self, binding: &Binding) -> Value {
        match binding {
            Binding::Ssa(value) => value.clone(),
            Binding::Slot { address, .. } => {
                let value = self.fresh(address.ty.clone());
                self.line(format_args!(
                    "{value} = llvm.load {address} : !llvm.ptr -> {}",
                    address.ty
                ));
                value
            }
        }
    }

    fn store_in_slot(&mut self, value: &Value) -> Value {
        let address = self.fresh(value.ty.clone());
        self.slots.push(address.clone());
        self.store(&address, value);
        address
    }

    fn store(&mut self, slot: &Value, value: &Value) {
        self.line(format_args!(
            "llvm.store {value}, {slot} : {}, !llvm.ptr",
            slot.ty
        ));
    }

    fn discard(&mut self, id: usize, locals: &Scope<'a>) -> Emit<()> {
        let expr = self.expression(id)?;
        if normalize_mir_type_label(&expr.ty) == "()"
            || expr.ty == "Never"
            || matches!(
                expr.kind,
                MirWireExprKind::LoopControl { .. }
                    | MirWireExprKind::BreakValue { .. }
                    | MirWireExprKind::Return { .. }
                    | MirWireExprKind::Panic { .. }
            )
        {
            self.check_expression_contract(expr)?;
            if !self.active.insert(id) {
                return Err(self.error(expr, "式の参照が循環しています"));
            }
            let outer = self.current_expr.replace(id);
            let result = self.lower_unit(expr, locals);
            self.current_expr = outer;
            self.active.remove(&id);
            return result;
        }
        let println = StdApiId::from_canonical_path("std.io.println");
        if expr.std_api_id != Some(println) {
            self.value(id, locals)?;
            return Ok(());
        }
        let MirWireExprKind::Call {
            args,
            callee,
            extern_binding: None,
        } = &expr.kind
        else {
            return Err(self.error(expr, "未対応の println 呼び出しです"));
        };
        let [arg] = args.as_slice() else {
            return Err(self.error(expr, "println の引数は一つである必要があります"));
        };
        if self.expression(*callee)?.std_api_id != Some(println) {
            return Err(self.error(expr, "println の呼び出し先が一致しません"));
        }
        let input = self.value(*arg, locals)?;
        if input.ty != ValueType::Text {
            return Err(self.error(expr, "println には文字列が必要です"));
        }
        self.runtime.print = true;
        let suffix = self.new_value_index();
        self.line(format_args!(
            "%output_{suffix} = llvm.call @reml_std_io_println({input}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        self.line(format_args!(
            "llvm.call @dec_ref(%output_{suffix}) : (!llvm.ptr) -> ()"
        ));
        Ok(())
    }

    fn string_literal(&self, expr: &'a MirWireExpr) -> Emit<&'a str> {
        let MirWireExprKind::Literal { value } = &expr.kind else {
            return Err(self.error(expr, "文字列リテラルが必要です"));
        };
        value["value"]
            .as_str()
            .filter(|_| value["kind"].as_str() == Some("string"))
            .ok_or_else(|| self.error(expr, "文字列リテラルが必要です"))
    }

    fn string_address(&mut self, text: &str) -> String {
        let global = self.globals.len();
        self.globals.push(text.to_owned());
        let address = format!("%text_{}", self.new_value_index());
        self.line(format_args!(
            "{address} = llvm.mlir.addressof @reml_mlir_str{global} : !llvm.ptr"
        ));
        address
    }

    fn lower_unit(&mut self, expr: &'a MirWireExpr, locals: &Scope<'a>) -> Emit<()> {
        match &expr.kind {
            MirWireExprKind::Unsafe { body } if !self.runtime.foreign.is_empty() => {
                let previous = std::mem::replace(&mut self.in_unsafe, true);
                let result = self.discard(*body, locals);
                self.in_unsafe = previous;
                result?;
            }
            MirWireExprKind::Call {
                args,
                extern_binding: Some(binding),
                ..
            } => {
                self.foreign_call(expr, binding, args, locals, &ValueType::Unit)?;
            }
            MirWireExprKind::Call {
                args,
                extern_binding: None,
                ..
            } if effects::is_cancel(expr.std_api_id) => self.cancel_task(expr, args, locals)?,
            MirWireExprKind::Block { tail, .. } => {
                self.in_scope(|emitter| {
                    let locals = emitter.block_scope(expr, locals)?;
                    if let Some(tail) = tail {
                        emitter.discard(*tail, &locals)?;
                    }
                    Ok(())
                })?;
            }
            MirWireExprKind::While { condition, body } => {
                self.while_loop(*condition, *body, locals)?;
            }
            MirWireExprKind::WhileMatch { matched } => {
                self.while_match(expr, *matched, locals)?;
            }
            MirWireExprKind::Loop { body } => {
                let result = if expr.ty == "Never" {
                    LoopResult::Never
                } else {
                    LoopResult::Unit
                };
                self.unconditional_loop(*body, result, locals)?;
            }
            MirWireExprKind::For {
                iterator,
                witness,
                lowered: Some(lowered),
                ..
            } => {
                let supported = match witness["source_kind"].as_str() {
                    Some("integer_range" | "inclusive_integer_range") => true,
                    Some("slice") => matches!(
                        TypeParser::new(self.sum_types).parse(&self.expression(*iterator)?.ty),
                        Ok(ValueType::Array { .. } | ValueType::List(_) | ValueType::Slice { .. })
                    ),
                    Some("buffer") => matches!(
                        TypeParser::new(self.sum_types).parse(&self.expression(*iterator)?.ty),
                        Ok(ValueType::Buffer(_))
                    ),
                    Some("bytes") => true,
                    _ => false,
                };
                if !supported {
                    return Err(self.error(
                        expr,
                        "for の反復対象には整数範囲・固定長配列・借用スライス・List・Buffer が必要です",
                    ));
                }
                // フロントエンドの展開は本体に入る前に位置を更新する。
                self.discard(*lowered, locals)?;
            }
            MirWireExprKind::IfElse { .. } => {
                self.conditional(expr, locals, None)?;
            }
            MirWireExprKind::Match { target, arms, .. } => {
                if self.expression(*target)?.std_api_id == Some(list::POP_FRONT) {
                    self.in_scope(|emitter| emitter.list_step(expr, *target, arms, locals))?;
                } else {
                    self.match_container(expr, *target, arms, locals, None)?;
                }
            }
            MirWireExprKind::Call {
                callee,
                args,
                extern_binding: None,
            } if buffer::Operation::from_id(expr.std_api_id) == Some(buffer::Operation::Set) => {
                self.buffer_set(expr, *callee, args, locals)?;
            }
            MirWireExprKind::Call {
                callee,
                args,
                extern_binding: None,
            } => {
                let MirWireExprKind::Identifier { ident } = &self.expression(*callee)?.kind else {
                    return Err(self.error(expr, "直接呼び出しのみ対応しています"));
                };
                self.direct_call(expr, ident, args, locals, &ValueType::Unit)?;
            }
            MirWireExprKind::LoopControl {
                action: MirLoopAction::Break,
            } => return self.break_loop(expr, None, locals),
            MirWireExprKind::LoopControl {
                action: MirLoopAction::Continue,
            } => return self.continue_loop(expr),
            MirWireExprKind::BreakValue { value } => {
                return self.break_loop(expr, Some(*value), locals)
            }
            MirWireExprKind::Return { value } => return self.lower_return(expr, *value, locals),
            MirWireExprKind::Propagate { expr: operand } => {
                self.propagate_value(expr, *operand, locals)?;
            }
            MirWireExprKind::Panic { argument } => return self.raise_panic(*argument),
            MirWireExprKind::TupleAccess { target, index } => {
                let target = self.value(*target, locals)?;
                if self.tuple_element(expr, &target, *index)?.ty != ValueType::Unit {
                    return Err(self.error(expr, "タプルの要素型が Unit と一致しません"));
                }
            }
            MirWireExprKind::Identifier { .. } if normalize_mir_type_label(&expr.ty) == "()" => {
                if self.load_local(expr, locals)?.ty != ValueType::Unit {
                    return Err(self.error(expr, "Unit の束縛が必要です"));
                }
            }
            MirWireExprKind::Literal { value } if value["kind"].as_str() == Some("unit") => {}
            _ => return Err(self.error(expr, "式は実験経路の対象外です")),
        }
        Ok(())
    }

    fn lower_return(
        &mut self,
        expr: &MirWireExpr,
        operand: Option<usize>,
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let result_type = self
            .result_type
            .clone()
            .ok_or_else(|| self.error(expr, "defer の後始末から関数を return できません"))?;
        if result_type == ValueType::Unit {
            if let Some(id) = operand {
                self.unit_result(id, locals)?;
            }
            self.emit_unit_return();
            return Err(Exit::Terminated);
        }
        let operand = operand.ok_or_else(|| self.error(expr, "return に戻り値が必要です"))?;
        let value = self.value(operand, locals)?;
        if value.ty != result_type {
            return Err(self.error(expr, "return の値が関数の戻り値型と一致しません"));
        }
        self.emit_return_value(&value);
        Err(Exit::Terminated)
    }

    fn unit_result(&mut self, id: usize, locals: &Scope<'a>) -> Emit<()> {
        let expr = self.expression(id)?;
        if normalize_mir_type_label(&expr.ty) != "()" && expr.ty != "Never" {
            return Err(self.error(expr, "戻り値には Unit が必要です"));
        }
        self.discard(id, locals)
    }

    fn emit_unit_return(&mut self) {
        self.cleanup_scope(defer::ScopeMark::default());
        self.unit_terminator();
    }

    fn unit_terminator(&mut self) {
        // 公開 Reml 関数は直接 LLVM と同じ null を返す。C の void と後始末は値を返さない。
        if self.function.is_public && self.result_type == Some(ValueType::Unit) {
            let unit = self.fresh(ValueType::Unit);
            self.line(format_args!("{unit} = llvm.mlir.zero : !llvm.ptr"));
            self.line(format_args!("func.return {unit} : !llvm.ptr"));
        } else {
            self.line(format_args!("func.return"));
        }
    }

    fn emit_return_value(&mut self, value: &Value) {
        self.cleanup_return(value);
        self.line(format_args!("func.return {value} : {}", value.ty));
    }

    fn condition(&mut self, id: usize, locals: &Scope<'a>) -> Emit<Value> {
        let condition = self.in_scope(|emitter| emitter.value(id, locals))?;
        if condition.ty != ValueType::Bool {
            return Err(self.error(self.expression(id)?, "条件には Bool が必要です"));
        }
        Ok(condition)
    }

    fn conditional(
        &mut self,
        expr: &'a MirWireExpr,
        locals: &Scope<'a>,
        ty: Option<&ValueType>,
    ) -> Emit<Option<Value>> {
        let MirWireExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } = &expr.kind
        else {
            unreachable!("if の MIR が必要です");
        };
        let condition = self.condition(*condition, locals)?;
        let result = ty.map(|ty| self.fresh(ty.clone()));
        let arms = [*then_branch, *else_branch];
        if self.use_cf_branches {
            self.conditional_cf(condition, arms, locals, result.as_ref())?;
        } else {
            match &result {
                Some(result) => self.line(format_args!(
                    "{result} = scf.if {condition} -> ({}) {{",
                    result.ty
                )),
                None => self.line(format_args!("scf.if {condition} {{")),
            }
            for (index, arm) in arms.into_iter().enumerate() {
                if index > 0 {
                    self.line(format_args!("}} else {{"));
                }
                self.indent += 2;
                if let Some(value) = self.arm(arm, locals, ty)? {
                    self.line(format_args!("scf.yield {value} : {}", value.ty));
                }
                self.indent -= 2;
            }
            self.line(format_args!("}}"));
        }
        Ok(result.map(|value| self.track_managed(value)))
    }

    fn arm(
        &mut self,
        id: usize,
        locals: &Scope<'a>,
        ty: Option<&ValueType>,
    ) -> Emit<Option<Value>> {
        let Some(ty) = ty else {
            self.in_scope(|emitter| emitter.discard(id, locals))?;
            return Ok(None);
        };
        self.in_value_scope(|emitter| {
            let value = emitter.value(id, locals)?;
            if &value.ty != ty {
                return Err(emitter.error(emitter.expression(id)?, "分岐結果の型が一致しません"));
            }
            Ok(value)
        })
        .map(Some)
    }

    fn conditional_cf(
        &mut self,
        condition: Value,
        arms: [usize; 2],
        locals: &Scope<'a>,
        result: Option<&Value>,
    ) -> Emit<()> {
        let yes = self.new_label();
        let no = self.new_label();
        let join = self.new_label();
        self.line(format_args!("cf.cond_br {condition}, {yes}, {no}"));
        let mut reaches_join = false;
        for (label, arm) in [yes, no].into_iter().zip(arms) {
            self.line(format_args!("{label}:"));
            match self.arm(arm, locals, result.map(|value| &value.ty)) {
                Ok(Some(value)) => {
                    self.line(format_args!("cf.br {join}({value} : {})", value.ty));
                    reaches_join = true;
                }
                Ok(None) => {
                    self.line(format_args!("cf.br {join}"));
                    reaches_join = true;
                }
                Err(Exit::Terminated) => {}
                Err(error) => return Err(error),
            }
        }
        if !reaches_join {
            return Err(Exit::Terminated);
        }
        match result {
            Some(value) => self.line(format_args!("{join}({value}: {}):", value.ty)),
            None => self.line(format_args!("{join}:")),
        }
        Ok(())
    }

    fn while_loop(&mut self, condition: usize, body: usize, locals: &Scope<'a>) -> Emit<()> {
        // cf の分岐先は同じ region に置く。脱出を含む関数の if と while は
        // 関数本体のブロックに展開する。
        if self.use_cf_branches {
            self.cf_loop(
                |emitter, targets| {
                    let predicate = emitter.condition(condition, locals)?;
                    let entry = emitter.new_label();
                    let exit = targets.exit;
                    emitter.line(format_args!("cf.cond_br {predicate}, {entry}, {exit}"));
                    emitter.line(format_args!("{entry}:"));
                    Ok(())
                },
                |emitter, ()| emitter.discard(body, locals),
            )?;
        } else {
            self.line(format_args!("scf.while : () -> () {{"));
            self.indent += 2;
            self.cancellation_checkpoint();
            let predicate = self.condition(condition, locals)?;
            self.line(format_args!("scf.condition({predicate})"));
            self.indent -= 2;
            self.line(format_args!("}} do {{"));
            self.indent += 2;
            self.in_scope(|emitter| emitter.discard(body, locals))?;
            self.line(format_args!("scf.yield"));
            self.indent -= 2;
            self.line(format_args!("}}"));
        }
        Ok(())
    }

    fn cf_loop<T>(
        &mut self,
        condition: impl FnOnce(&mut Self, &LoopTargets) -> Emit<T>,
        body: impl FnOnce(&mut Self, T) -> Emit<()>,
    ) -> Emit<()> {
        let targets = self.loop_head(LoopResult::Conditional);
        let exit = targets.exit;
        // 条件式に含まれるループ制御は、外側のループを対象とする。
        let prepared = match condition(self, &targets) {
            Ok(prepared) => prepared,
            Err(error) => {
                return self.close_scope(targets.scope, Err(error));
            }
        };
        self.emit_loop_body(targets, |emitter| body(emitter, prepared))?;
        self.line(format_args!("{exit}:"));
        Ok(())
    }
}
