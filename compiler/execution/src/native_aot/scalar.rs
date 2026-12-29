//! Lowers typed MIR to the control flow shared by the two backends.

mod bindings;
mod callback;
mod closure;
mod cranelift;
mod io;
mod math;
mod qbe;
mod sequence;
mod specialize;
mod tagged;

use super::{CodegenError, NativeBackend};
use reml_analysis_model::fixed_integer_semantics::{
    mutable_integer_slice_element, FixedIntegerOperator, FixedIntegerType,
};
use reml_api_ids::StdApiId;
use reml_llvm_backend::integration::{NativeAotExtern, NativeAotModule};
use reml_mir::c_scalar::{
    borrowed_pointee, foreign_pointer_argument, CFunctionPointer, COwnedPointer, CParameterType,
    CReturnType, CScalarSignature, CScalarType,
};
use reml_mir::collection_key::split_fields;
use reml_mir::native_io::NativeIoMethod;
use reml_mir::{
    CapabilityStage, MirActivePatternKind, MirCastTarget, MirFunctionEnvelope, MirPattern,
    MirPatternKind, MirRecordField, MirScalarLiteral, MirSumType, MirTaggedPatternKind,
    MirWireExpr, MirWireExprKind, MirWireStmtKind,
};
use serde_json::Value as JsonValue;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type WireFunction = MirFunctionEnvelope<MirWireExpr>;
type Value = usize;
type Slot = usize;
type BlockId = usize;

const INT64: FixedIntegerType = FixedIntegerType {
    signed: true,
    bits: 64,
};
const JSON_STRINGIFY_API: StdApiId = StdApiId::from_canonical_path("std.encode.json.stringify");
const RAW_ADDR_OF_API: StdApiId = StdApiId::from_canonical_path("std.interop.c.raw.addr_of");

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarType {
    Int(FixedIntegerType),
    Float32,
    Float64,
    Str,
    Bool,
    Char,
    Unit,
    CFunctionPointer(usize),
    CallbackHandle(usize),
    FfiType,
    FfiSignature,
    FfiError,
    FfiErrorKind,
    RawPointer(CScalarType),
    ForeignPointer(CScalarType),
    Tuple(usize),
    Array(usize),
    ArrayBorrow(usize, bool),
    Record(usize),
    Sum(usize),
    Option(usize),
    Result(usize),
    Closure(usize),
    Generator(usize),
    Iter(usize),
    List(usize),
    Vector(usize),
    Set(usize),
    Map(usize),
    CollectErrorKind,
    ArithmeticError,
    ClampError,
    TryCollectError(usize),
    Diagnostic,
    ParseError,
    AuditJson,
    Path,
    Bytes,
    Reader,
    Writer,
    IoError,
    Boxed,
}

impl ScalarType {
    fn c_scalar(ty: CScalarType) -> Self {
        match ty {
            CScalarType::Integer(value) => Self::Int(value),
            CScalarType::Bool => Self::Bool,
            CScalarType::Float32 => Self::Float32,
            CScalarType::Float64 => Self::Float64,
        }
    }

    fn parse(token: &str) -> Result<Self, String> {
        match token {
            "f32" | "Float32" => Ok(Self::Float32),
            "f64" | "Float64" | "Float" => Ok(Self::Float64),
            "Str" => Ok(Self::Str),
            "Bool" | "bool" => Ok(Self::Bool),
            "Char" => Ok(Self::Char),
            "()" | "Unit" => Ok(Self::Unit),
            "Diagnostic" => Ok(Self::Diagnostic),
            "ParseError" => Ok(Self::ParseError),
            "ArithmeticError" => Ok(Self::ArithmeticError),
            "ClampError" => Ok(Self::ClampError),
            "Path" => Ok(Self::Path),
            "Bytes" => Ok(Self::Bytes),
            "Reader" => Ok(Self::Reader),
            "Writer" => Ok(Self::Writer),
            "IoError" => Ok(Self::IoError),
            "FfiType" => Ok(Self::FfiType),
            "FfiFnSig" => Ok(Self::FfiSignature),
            "FfiError" | "std.interop.c.FfiError" => Ok(Self::FfiError),
            "FfiErrorKind" | "std.interop.c.FfiErrorKind" => Ok(Self::FfiErrorKind),
            _ => FixedIntegerType::from_type_token(token)
                .map(Self::Int)
                .ok_or_else(|| format!("未対応の型 {token}")),
        }
    }

    fn is_float(self) -> bool {
        matches!(self, Self::Float32 | Self::Float64)
    }

    fn is_unsigned(self) -> bool {
        matches!(self, Self::Int(ty) if !ty.signed)
    }

    fn is_owned(self) -> bool {
        matches!(self, Self::Str | Self::Boxed) || self.is_aggregate()
    }

    fn is_aggregate(self) -> bool {
        matches!(
            self,
            Self::Tuple(_)
                | Self::Array(_)
                | Self::Record(_)
                | Self::Sum(_)
                | Self::Option(_)
                | Self::Result(_)
                | Self::Closure(_)
                | Self::Generator(_)
                | Self::Iter(_)
                | Self::List(_)
                | Self::Vector(_)
                | Self::Set(_)
                | Self::Map(_)
                | Self::CollectErrorKind
                | Self::ArithmeticError
                | Self::ClampError
                | Self::TryCollectError(_)
                | Self::Diagnostic
                | Self::ParseError
                | Self::AuditJson
                | Self::Path
                | Self::Bytes
                | Self::Reader
                | Self::Writer
                | Self::IoError
                | Self::ForeignPointer(_)
                | Self::CallbackHandle(_)
                | Self::FfiType
                | Self::FfiSignature
                | Self::FfiError
                | Self::FfiErrorKind
        )
    }

    fn is_nullable(self) -> bool {
        matches!(self, Self::Unit | Self::Option(_) | Self::List(_))
    }

    fn boxing_symbols(self) -> (&'static str, &'static str) {
        match self {
            Self::Int(integer) if !integer.signed => ("reml_box_u64", "reml_unbox_i64"),
            Self::CFunctionPointer(_) => ("reml_box_u64", "reml_unbox_i64"),
            Self::Int(_) => ("reml_box_i64", "reml_unbox_i64"),
            Self::Float32 | Self::Float64 => ("reml_box_float", "reml_unbox_float"),
            Self::Bool => ("reml_box_bool", "reml_unbox_bool"),
            Self::Char => ("reml_box_char", "reml_unbox_char"),
            Self::Str => ("reml_box_string", "reml_unbox_string"),
            _ => unreachable!("box 命令の型は lowering で確定する"),
        }
    }
}

#[derive(Default)]
struct TypeTable {
    tuples: Vec<Vec<ScalarType>>,
    arrays: Vec<ScalarType>,
    sequence_elements: Vec<ScalarType>,
    entries: Vec<[ScalarType; 2]>,
    try_collect_errors: Vec<[ScalarType; 3]>,
    records: Vec<Vec<(String, ScalarType)>>,
    named_fields: BTreeMap<String, Vec<(String, String)>>,
    named_records: BTreeMap<String, ScalarType>,
    sums: Vec<MirSumType>,
    sum_key_fields: Vec<Option<Vec<ScalarType>>>,
    sum_indices: BTreeMap<String, usize>,
    constructor_tags: BTreeMap<String, i32>,
    options: Vec<ScalarType>,
    results: Vec<[ScalarType; 2]>,
    callables: Vec<CallableType>,
    c_function_pointers: Vec<CScalarSignature>,
}

impl TypeTable {
    fn from_module(module: &NativeAotModule) -> Result<Self, String> {
        let mut table = Self {
            sums: module.sum_types.clone(),
            constructor_tags: module.constructor_tags.clone(),
            ..Self::default()
        };
        for (index, sum) in table.sums.iter().enumerate() {
            if sum.name.is_empty() || table.sum_indices.insert(sum.name.clone(), index).is_some() {
                return Err("直和型名が不正または重複しています".into());
            }
            let mut names = std::collections::BTreeSet::new();
            if sum
                .variants
                .iter()
                .any(|variant| variant.name.is_empty() || !names.insert(variant.name.as_str()))
            {
                return Err(format!(
                    "直和型 {} のコンストラクタ名が不正または重複しています",
                    sum.name
                ));
            }
        }
        for function in &module.functions {
            let exprs: BTreeMap<_, _> = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
            for expr in &function.exprs {
                let MirWireExprKind::Record { fields, .. } = &expr.kind else {
                    continue;
                };
                let mut layout = BTreeMap::new();
                for field in fields {
                    let value = exprs.get(&field.value).ok_or_else(|| {
                        format!(
                            "関数 {}: レコードの初期化式 {} がありません",
                            function.name, field.value
                        )
                    })?;
                    if field.name.is_empty()
                        || layout
                            .insert(field.name.clone(), value.ty.clone())
                            .is_some()
                    {
                        return Err(format!(
                            "関数 {}: レコードのフィールド名が不正です",
                            function.name
                        ));
                    }
                }
                if expr.ty.starts_with('{') {
                    continue;
                }
                let layout: Vec<_> = layout.into_iter().collect();
                match table.named_fields.entry(expr.ty.clone()) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(layout);
                    }
                    std::collections::btree_map::Entry::Occupied(entry)
                        if *entry.get() == layout => {}
                    _ => return Err(format!("レコード型 {} の配置が一致しません", expr.ty)),
                }
            }
        }
        for sum in &module.sum_types {
            let fields = if sum.type_parameters.is_empty() {
                sum.variants
                    .iter()
                    .flat_map(|variant| &variant.parameters)
                    .map(|ty| table.parse(ty, 0))
                    .collect::<Result<Vec<_>, _>>()
                    .ok()
            } else {
                None
            };
            table.sum_key_fields.push(fields);
        }
        Ok(table)
    }

    fn parse(&mut self, token: &str, level: usize) -> Result<ScalarType, String> {
        let token = token.trim();
        if level >= 256 {
            return Err("集約型の入れ子が深すぎます".into());
        }
        if let Some(index) = self.sum_indices.get(token) {
            return Ok(ScalarType::Sum(*index));
        }
        if let Some((base, rest)) = token.split_once('<') {
            if let Some(raw_args) = rest.strip_suffix('>') {
                if let Some(&template_idx) = self.sum_indices.get(base.trim()) {
                    let template = self.sums[template_idx].clone();
                    if !template.type_parameters.is_empty() {
                        let args = split_fields(raw_args)?;
                        if args.len() == template.type_parameters.len() {
                            let subst: BTreeMap<&str, &str> = template
                                .type_parameters
                                .iter()
                                .map(String::as_str)
                                .zip(args.iter().copied())
                                .collect();
                            let instantiated = MirSumType {
                                name: template.name.clone(),
                                type_parameters: Vec::new(),
                                variants: template
                                    .variants
                                    .iter()
                                    .map(|variant| reml_mir::MirSumVariant {
                                        name: variant.name.clone(),
                                        parameters: variant
                                            .parameters
                                            .iter()
                                            .map(|param| {
                                                reml_mir::rewrite_type_identifiers(param, |id| {
                                                    subst.get(id).map(|arg| (*arg).to_string())
                                                })
                                            })
                                            .collect(),
                                    })
                                    .collect(),
                            };
                            let new_index = self.sums.len();
                            self.sums.push(instantiated.clone());
                            self.sum_key_fields.push(None);
                            self.sum_indices.insert(token.to_string(), new_index);
                            let fields = instantiated
                                .variants
                                .iter()
                                .flat_map(|variant| &variant.parameters)
                                .map(|ty| self.parse(ty, level + 1))
                                .collect::<Result<Vec<_>, _>>()
                                .ok();
                            self.sum_key_fields[new_index] = fields;
                            return Ok(ScalarType::Sum(new_index));
                        }
                    }
                }
            }
        }
        if let Some(signature) = CFunctionPointer::from_type_token(token) {
            if level != 0 {
                return Err(
                    "集約値に入れた C の関数ポインタには LLVM AOT を指定してください".into(),
                );
            }
            return self.c_function_pointer(&signature);
        }
        if let Some(signature) = CFunctionPointer::from_callback_type_token(token) {
            return self.callback_handle(&signature);
        }
        if let Some(argument) = foreign_pointer_argument(token) {
            return CScalarType::from_type_token(argument)
                .map(ScalarType::ForeignPointer)
                .ok_or_else(|| format!("未対応の ForeignPtr 参照先型 {argument}"));
        }
        if let Some((_, pointee)) = borrowed_pointee(token) {
            if level != 0 {
                return Err("集約値または関数値に含まれる raw ポインタ型は未対応です".into());
            }
            return Ok(ScalarType::RawPointer(pointee));
        }
        if let Some((params, result)) = closure::split_callable_type(token) {
            let params = split_fields(params)?
                .into_iter()
                .map(|ty| self.parse(ty, level + 1))
                .collect::<Result<Vec<_>, _>>()?;
            let result = self.parse(result, level + 1)?;
            return Ok(ScalarType::Closure(intern_layout(
                &mut self.callables,
                CallableType { params, result },
            )));
        }
        if let Some((array, mutable)) =
            reml_analysis_model::fixed_integer_semantics::FixedIntegerArrayType::borrow_from_type_token(
                token,
            )
        {
            let layout = intern_layout(&mut self.arrays, ScalarType::Int(array.element));
            return Ok(ScalarType::ArrayBorrow(layout, mutable));
        }
        if let Some(element) = mutable_integer_slice_element(token) {
            let layout = intern_layout(&mut self.arrays, ScalarType::Int(element));
            return Ok(ScalarType::ArrayBorrow(layout, true));
        }
        if let Some(element) = token
            .strip_prefix("&[")
            .and_then(|ty| ty.strip_suffix(']'))
            .and_then(FixedIntegerType::from_type_token)
        {
            let layout = intern_layout(&mut self.arrays, ScalarType::Int(element));
            return Ok(ScalarType::ArrayBorrow(layout, false));
        }
        let element = token
            .strip_prefix('[')
            .and_then(|ty| ty.strip_suffix(']'))
            .map(|inner| {
                inner
                    .rsplit_once(';')
                    .filter(|(_, length)| length.trim().parse::<u64>().is_ok())
                    .map_or(inner, |(element, _)| element.trim())
            })
            .or_else(|| {
                token
                    .strip_prefix("Array<")
                    .or_else(|| token.strip_prefix("Slice<"))
                    .and_then(|ty| ty.strip_suffix('>'))
            });
        if let Some(element) = element {
            let element = self.parse(element, level + 1)?;
            return Ok(ScalarType::Array(intern_layout(&mut self.arrays, element)));
        }
        for (prefix, carrier) in [
            (
                "Generator<",
                ScalarType::Generator as fn(usize) -> ScalarType,
            ),
            ("Iter<", ScalarType::Iter),
            ("List<", ScalarType::List),
            ("Vec<", ScalarType::Vector),
            ("Set<", ScalarType::Set),
        ] {
            if let Some(element) = token
                .strip_prefix(prefix)
                .and_then(|ty| ty.strip_suffix('>'))
            {
                let element = self.parse(element, level + 1)?;
                return Ok(carrier(intern_layout(&mut self.sequence_elements, element)));
            }
        }
        if let Some(payload) = token
            .strip_prefix("Option<")
            .and_then(|ty| ty.strip_suffix('>'))
        {
            let payload = self.parse(payload, level + 1)?;
            return Ok(ScalarType::Option(intern_layout(
                &mut self.options,
                payload,
            )));
        }
        if let Some(payload) = token
            .strip_prefix("Result<")
            .and_then(|ty| ty.strip_suffix('>'))
        {
            let [ok, err] = split_fields(payload)?[..] else {
                return Err("Result の型引数の個数が不正です".into());
            };
            let layout = [self.parse(ok, level + 1)?, self.parse(err, level + 1)?];
            return Ok(ScalarType::Result(intern_layout(&mut self.results, layout)));
        }
        if let Some(fields) = token.strip_prefix('{').and_then(|ty| ty.strip_suffix('}')) {
            let fields = split_fields(fields)?
                .into_iter()
                .map(|field| {
                    let (name, ty) = field.split_once(':').ok_or("レコードの型表記が不正です")?;
                    Ok((name.trim().to_string(), ty.trim().to_string()))
                })
                .collect::<Result<Vec<_>, String>>()?;
            return self.record(fields, level);
        }
        if let Some(endpoint) = token
            .strip_prefix("Range<")
            .and_then(|ty| ty.strip_suffix('>'))
        {
            let endpoint = self.parse(endpoint, level + 1)?;
            return Ok(ScalarType::Tuple(intern_layout(
                &mut self.tuples,
                vec![endpoint; 2],
            )));
        }
        let Some(elements) = token
            .strip_prefix("Tuple<")
            .and_then(|ty| ty.strip_suffix('>'))
        else {
            // Standard collector records constructed from Reml use the same slots as the runtime.
            if let Some(ty) = self.collector_type(token, level)? {
                return Ok(ty);
            }
            if let Some(ty) = self.named_records.get(token) {
                return Ok(*ty);
            }
            if let Some(fields) = self.named_fields.get(token).cloned() {
                let ty = self.record(fields, level)?;
                self.named_records.insert(token.to_string(), ty);
                return Ok(ty);
            }
            return ScalarType::parse(token);
        };
        let fields = split_fields(elements)?
            .into_iter()
            .map(|element| self.parse(element, level + 1))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ScalarType::Tuple(intern_layout(&mut self.tuples, fields)))
    }

    fn c_function_pointer(&mut self, signature: &CFunctionPointer) -> Result<ScalarType, String> {
        self.scalar_signature(signature)
            .map(ScalarType::CFunctionPointer)
    }

    fn scalar_signature(&mut self, signature: &CFunctionPointer) -> Result<usize, String> {
        let signature = signature.scalar_signature().ok_or_else(|| {
            "C ポインタを受け渡す FnPtr には LLVM AOT を指定してください".to_owned()
        })?;
        Ok(intern_layout(&mut self.c_function_pointers, signature))
    }

    fn callback_handle(&mut self, signature: &CFunctionPointer) -> Result<ScalarType, String> {
        self.scalar_signature(signature)
            .map(ScalarType::CallbackHandle)
    }

    fn record(
        &mut self,
        fields: Vec<(String, String)>,
        level: usize,
    ) -> Result<ScalarType, String> {
        let mut layout = BTreeMap::new();
        for (name, ty) in fields {
            let ty = self.parse(&ty, level + 1)?;
            if name.is_empty() || layout.insert(name, ty).is_some() {
                return Err("レコードのフィールド名が不正です".into());
            }
        }
        let layout: Vec<_> = layout.into_iter().collect();
        Ok(ScalarType::Record(intern_layout(&mut self.records, layout)))
    }
}

fn intern_layout<T: Eq>(layouts: &mut Vec<T>, layout: T) -> usize {
    if let Some(index) = layouts.iter().position(|existing| *existing == layout) {
        return index;
    }
    let index = layouts.len();
    layouts.push(layout);
    index
}

#[derive(Clone, Copy)]
enum Comparison {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy)]
enum ScalarRuntime {
    SliceSubtract,
    Arithmetic,
    CastInteger,
    CastFloat,
    CastChar,
    Math(math::Runtime),
}

impl ScalarRuntime {
    fn symbol(self) -> &'static str {
        match self {
            Self::SliceSubtract => "reml_int_sub_checked",
            Self::Arithmetic => "reml_fixed_int_propagating",
            Self::CastInteger => "reml_cast_int_propagating",
            Self::CastFloat => "reml_cast_float_to_int_propagating",
            Self::CastChar => "reml_cast_int_to_char_propagating",
            Self::Math(runtime) => runtime.symbol(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum StringRuntime {
    Concat,
    Compare,
    RawEqual,
    Retain,
    Release,
    JsonStringify,
    FormatFloat,
    ParseFloat,
    ParseFiniteFloat,
}

impl StringRuntime {
    fn float_conversion(api: StdApiId) -> Option<Self> {
        const FORMAT: StdApiId = StdApiId::from_canonical_path("std.text.convert.format_float");
        const PARSE: StdApiId = StdApiId::from_canonical_path("std.text.convert.parse_float");
        const PARSE_FINITE: StdApiId =
            StdApiId::from_canonical_path("std.text.convert.parse_finite_float");
        match api {
            FORMAT => Some(Self::FormatFloat),
            PARSE => Some(Self::ParseFloat),
            PARSE_FINITE => Some(Self::ParseFiniteFloat),
            _ => None,
        }
    }

    fn parses_float(self) -> bool {
        matches!(self, Self::ParseFloat | Self::ParseFiniteFloat)
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Concat => "reml_str_concat",
            Self::Compare => "string_compare",
            Self::RawEqual => "string_eq",
            Self::Retain => "reml_string_retain",
            Self::Release => "reml_string_release",
            Self::JsonStringify => "reml_std_encode_json_stringify_v1",
            Self::FormatFloat => "reml_std_text_convert_format_float_v1",
            Self::ParseFloat => "reml_std_text_convert_parse_float_v1",
            Self::ParseFiniteFloat => "reml_std_text_convert_parse_finite_float_v1",
        }
    }
}

#[derive(Clone, Copy)]
enum FloatArithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy)]
enum FloatCast {
    FromInt,
    Resize,
    ToBool,
}

#[derive(Clone, Copy)]
enum ArrayAccess {
    Index,
    Pattern,
    ListIndex,
    ListPattern,
}

impl ArrayAccess {
    fn symbol(self) -> &'static str {
        match self {
            Self::Index => "reml_array_get_propagating",
            Self::Pattern => "reml_array_get",
            Self::ListIndex => "reml_list_index_propagating_v1",
            Self::ListPattern => "reml_list_index_v1",
        }
    }
}

struct ForeignTransfer {
    external: usize,
    parameter: usize,
    domain: usize,
}

impl ForeignTransfer {
    fn contract<'a>(&self, externs: &'a [NativeAotExtern]) -> &'a COwnedPointer {
        let CParameterType::Transferred(contract) = &externs[self.external].params[self.parameter]
        else {
            unreachable!("移譲引数の契約");
        };
        contract
    }
}

enum Operation {
    CheckLaunchCapability {
        allowed: Value,
        launch: Value,
        id: usize,
        stage: usize,
    },
    PanicGeneration(Value),
    PanicRaise(Value),
    CleanupMarker(bool),
    KeepReturnedError(Value, Value),
    Constant(Value, i64),
    FloatConstant(Value, f64),
    FloatArithmetic(Value, FloatArithmetic, Value, Value),
    FloatCast(Value, FloatCast, Value),
    Load(Value, Slot),
    Store(Slot, Value),
    SlotAddress(Value, Slot),
    LoadArrayPlace(Value, Value),
    GlobalLoad(Value, Slot),
    GlobalStore(Slot, Value),
    Compare(Value, Comparison, Value, Value),
    Call(Value, usize, Vec<Value>),
    ExternAddress(Value, usize),
    ExternIndirectCall(Value, Value, usize, Vec<Value>),
    CheckExternFunctionPointer(Value),
    ExternCall(Value, usize, Vec<Value>, Option<Value>),
    AdoptForeignPointer(Value, Value, usize, usize),
    ForeignCallNew(Value),
    ForeignCallAdd(Value, Value, u64, Option<ForeignTransfer>),
    ForeignCallAddCallback(Value, Value, callback::Descriptor),
    CallbackRuntime(Value, callback::RuntimeCall, Vec<Value>),
    ForeignCallPrepare(Value, Value),
    ForeignCallAddress(Value, Value, usize),
    ForeignCallbackFinish(Value, Value, Option<(Value, usize)>),
    RawAddress(Value, Slot, u64, Slot),
    BorrowAddress(Value, Value, u64),
    ReleaseRawBorrows(Slot),
    ClosureNew(Value, Value, usize),
    ClosureCall(Value, Value, Vec<Value>),
    ClosureArgument(Value, Value, usize),
    ScalarRuntimeCall(Value, ScalarRuntime, Vec<Value>, Vec<i32>),
    IoCall(Value, io::IoRuntime, Vec<Value>),
    SequenceCall(Value, sequence::SequenceRuntime, Vec<Value>, Option<usize>),
    StringConstant(Value, usize),
    StringCall(Option<Value>, StringRuntime, Vec<Value>),
    RegexMatch(Value, Value, usize),
    Refcount(Value, bool),
    Box(Value, Value),
    Unbox(Value, Value),
    Aggregate(Value, AggregateKind, Vec<Value>),
    AggregateGet(Value, AggregateKind, Value, usize),
    SequenceLength(Value, Value, SequenceKind),
    ArrayGet(Value, Value, Value, ArrayAccess),
    FixedArrayWrite(Value, Value, Value),
    SequenceSlice(Value, Value, usize, usize, SequenceKind),
    RegisterSourceMetadata(Value, SourceMetadataKind, usize),
    AdtNew(Value, i32, Value),
    AdtTest(Value, Value, i32),
    AdtPayload(Value, Value),
    OptionCall(Value, OptionRuntime, Value),
}

fn cleanup_marker_symbol(enter: bool) -> &'static str {
    if enter {
        "reml_panic_cleanup_enter"
    } else {
        "reml_panic_cleanup_leave"
    }
}

#[derive(Clone, Copy)]
enum OptionRuntime {
    Some,
    Payload,
}

impl OptionRuntime {
    fn symbol(self) -> &'static str {
        match self {
            Self::Some => "reml_option_some",
            Self::Payload => "reml_option_payload",
        }
    }
}

#[derive(Clone, Copy)]
enum SourceMetadataKind {
    Record,
    Variant(i64),
}

impl SourceMetadataKind {
    fn symbol(self) -> &'static str {
        match self {
            Self::Record => "reml_source_metadata_register_record",
            Self::Variant(_) => "reml_source_metadata_register_variant",
        }
    }
}

#[derive(Clone, Copy)]
enum AggregateKind {
    Tuple,
    Record,
    Array,
    List,
}

impl AggregateKind {
    fn constructor(self) -> &'static str {
        match self {
            Self::Tuple => "reml_tuple_from",
            Self::Record => "reml_record_from",
            Self::Array => "reml_array_from",
            Self::List => "reml_list_from_values_v1",
        }
    }

    fn getter(self) -> &'static str {
        match self {
            Self::Tuple => "reml_tuple_get",
            Self::Record => "reml_record_get",
            Self::Array => "reml_array_get",
            Self::List => "reml_list_index_v1",
        }
    }
}

#[derive(Clone, Copy)]
enum SequenceKind {
    Array,
    List,
}

impl SequenceKind {
    fn length_symbol(self) -> &'static str {
        match self {
            Self::Array => "reml_array_length",
            Self::List => "reml_std_collections_list_len",
        }
    }

    fn slice_symbol(self) -> &'static str {
        match self {
            Self::Array => "reml_array_slice",
            Self::List => "reml_list_slice_v1",
        }
    }
}

impl TypeTable {
    fn sequence_layout(&self, ty: ScalarType) -> Option<(SequenceKind, ScalarType)> {
        match ty {
            ScalarType::Array(layout) => Some((SequenceKind::Array, self.arrays[layout])),
            ScalarType::List(layout) => Some((SequenceKind::List, self.sequence_elements[layout])),
            _ => None,
        }
    }
}

const FIXED_ARRAY_WRITE: &str = "reml_fixed_array_write_checked_v1";

enum Terminator {
    Jump(BlockId),
    Branch(Value, BlockId, BlockId),
    Return(Value),
    PanicReturn,
    InitializationCycle(usize),
    Trap,
}

#[derive(Default)]
struct Block {
    operations: Vec<Operation>,
    terminator: Option<Terminator>,
}

struct Function {
    io_effect: bool,
    mut_effect: bool,
    unsafe_effect: bool,
    params: Vec<ScalarType>,
    result: ScalarType,
    slots: Vec<ScalarType>,
    values: Vec<ScalarType>,
    blocks: Vec<Block>,
}

impl Function {
    fn new(params: Vec<ScalarType>, result: ScalarType) -> Self {
        Self {
            io_effect: false,
            mut_effect: false,
            unsafe_effect: false,
            values: params.clone(),
            params,
            result,
            slots: Vec::new(),
            blocks: vec![Block::default()],
        }
    }

    fn value(&mut self, ty: ScalarType) -> Value {
        let id = self.values.len();
        self.values.push(ty);
        id
    }

    fn new_block(&mut self) -> BlockId {
        let id = self.blocks.len();
        self.blocks.push(Block::default());
        id
    }

    fn panic_generation(&mut self, block: BlockId) -> Value {
        let generation = self.value(ScalarType::Int(INT64));
        self.blocks[block]
            .operations
            .push(Operation::PanicGeneration(generation));
        generation
    }

    fn branch_after_call(&mut self, block: BlockId, before: Value) -> (BlockId, BlockId) {
        let after = self.panic_generation(block);
        let changed = self.value(ScalarType::Bool);
        let continued = self.new_block();
        let failed = self.new_block();
        self.blocks[block].operations.push(Operation::Compare(
            changed,
            Comparison::Ne,
            after,
            before,
        ));
        self.blocks[block].terminator = Some(Terminator::Branch(changed, failed, continued));
        (continued, failed)
    }
}

struct Program {
    functions: Vec<Function>,
    externs: Vec<NativeAotExtern>,
    c_function_pointers: Vec<CScalarSignature>,
    main: usize,
    strings: Vec<String>,
    globals: Vec<ScalarType>,
    launch_capabilities_slot: Option<Slot>,
    has_panic: bool,
}

impl Program {
    fn needs_c_borrow_grant(&self) -> bool {
        self.functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.operations)
            .any(|operation| match operation {
                Operation::ExternCall(_, index, ..) => self.externs[*index]
                    .params
                    .iter()
                    .any(CParameterType::is_borrowed),
                _ => false,
            })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct CallableType {
    params: Vec<ScalarType>,
    result: ScalarType,
}

#[derive(Clone)]
struct Signature {
    index: usize,
    params: Vec<ScalarType>,
    result: ScalarType,
}

#[derive(Clone, Copy)]
struct Binding {
    slot: Slot,
    ty: ScalarType,
    mutable: bool,
}

type Scope = BTreeMap<String, Binding>;

enum BranchValue {
    Expression(usize),
    Bool(bool),
}

pub(super) fn emit(
    backend: NativeBackend,
    target: super::NativeAotTarget,
    mir: &Path,
    output: &Path,
    optimization: &str,
) -> Result<(), CodegenError> {
    let module = reml_llvm_backend::integration::load_native_aot_module(mir, target.llvm_triple())?;
    let program = lower(&module)?;
    let bytes = match backend {
        NativeBackend::Qbe => qbe::emit(&program).into_bytes(),
        NativeBackend::Cranelift => {
            cranelift::emit(&program, target, optimization).map_err(CodegenError::Failed)?
        }
        NativeBackend::Llvm => {
            return Err(CodegenError::Failed(
                "内部コード生成には qbe または cranelift を指定してください".into(),
            ))
        }
    };
    fs::write(output, bytes)
        .map_err(|error| CodegenError::Failed(format!("{}: {error}", output.display())))
}

#[cfg(feature = "cranelift-jit")]
pub(super) fn run_jit(
    target: super::NativeAotTarget,
    mir: &Path,
    optimization: &str,
) -> Result<i32, CodegenError> {
    let module = reml_llvm_backend::integration::load_native_aot_module(mir, target.llvm_triple())?;
    let program = lower(&module)?;
    cranelift::run_jit(&program, target, optimization).map_err(CodegenError::Failed)
}

struct ModuleLowering {
    signatures: BTreeMap<String, Signature>,
    extern_indices: BTreeMap<String, usize>,
    externs: Vec<NativeAotExtern>,
    native_io_methods: BTreeMap<String, BTreeMap<usize, NativeIoMethod>>,
    active_kinds: BTreeMap<String, MirActivePatternKind>,
    strings: Vec<String>,
    types: TypeTable,
    generated: GeneratedFunctions,
    specializations: specialize::Specializations,
    globals: Vec<ScalarType>,
    launch_capabilities_slot: Option<Slot>,
    bindings: BTreeMap<String, Signature>,
    has_panic: bool,
}

#[derive(Default)]
struct GeneratedFunctions {
    first: usize,
    functions: Vec<Option<Function>>,
    named_wrappers: BTreeMap<usize, usize>,
}

impl GeneratedFunctions {
    fn reserve(&mut self) -> usize {
        let index = self.first + self.functions.len();
        self.functions.push(None);
        index
    }

    fn define(&mut self, index: usize, function: Function) {
        self.functions[index - self.first] = Some(function);
    }
}

fn validate_effect_boundary(function: &WireFunction) -> Result<(), String> {
    // Detect unsupported operations even in unused templates and branches that never execute.
    for expr in &function.exprs {
        let operation = match &expr.kind {
            MirWireExprKind::Async { .. } | MirWireExprKind::Await { .. } => "async/await",
            MirWireExprKind::Asm { .. } => "インラインアセンブリ",
            MirWireExprKind::LlvmIr { .. } => "LLVM IR の埋め込み",
            _ if expr.runtime_call_id.is_some() => "内部ランタイム呼び出し",
            _ => {
                if let Some(api) = expr.std_api_id.filter(|api| {
                    !matches!(*api, JSON_STRINGIFY_API | RAW_ADDR_OF_API)
                        && io::IoRuntime::from_api(*api).is_none()
                        && math::Runtime::from_api(*api).is_none()
                        && StringRuntime::float_conversion(*api).is_none()
                        && sequence::SequenceRuntime::from_api(*api).is_none()
                        && callback::Api::from_id(*api).is_none()
                }) {
                    let callee = match expr.kind {
                        MirWireExprKind::Call { callee, .. } => function
                            .exprs
                            .iter()
                            .find(|candidate| candidate.id == callee),
                        _ => Some(expr),
                    };
                    if let Some(MirWireExprKind::Identifier { ident }) = callee.map(|it| &it.kind) {
                        if let Some(name) = identifier(ident) {
                            return Err(format!("標準 API {name} は未対応です"));
                        }
                    }
                    return Err(format!("標準 API ID {} は未対応です", api.0));
                }
                continue;
            }
        };
        return Err(format!("{operation}は未対応です (MIR ノード {})", expr.id));
    }
    Ok(())
}

fn lower(module: &NativeAotModule) -> Result<Program, String> {
    let launch_capabilities_slot = module
        .functions
        .iter()
        .any(|function| !function.capability_requirements.is_empty())
        .then_some(0);
    let mut state = ModuleLowering {
        signatures: BTreeMap::new(),
        extern_indices: module
            .externs
            .keys()
            .enumerate()
            .map(|(index, name)| (name.clone(), index))
            .collect(),
        externs: module.externs.values().cloned().collect(),
        native_io_methods: module.native_io_methods.clone(),
        active_kinds: module.active_kinds.clone(),
        strings: Vec::new(),
        types: TypeTable::from_module(module)?,
        generated: GeneratedFunctions::default(),
        specializations: specialize::Specializations::new(module.static_collector_calls.clone()),
        globals: launch_capabilities_slot
            .map(|_| ScalarType::Int(INT64))
            .into_iter()
            .collect(),
        launch_capabilities_slot,
        bindings: BTreeMap::new(),
        has_panic: launch_capabilities_slot.is_some()
            || module.externs.values().any(|external| {
                external.params.iter().any(|param| {
                    !matches!(
                        param,
                        CParameterType::Scalar(_) | CParameterType::FunctionPointer(_)
                    )
                }) || matches!(
                    external.result,
                    CReturnType::OwnedForeign(_) | CReturnType::FunctionPointer(_)
                )
            })
            || module
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| match &expr.kind {
                    MirWireExprKind::Panic { .. }
                    | MirWireExprKind::Index { .. }
                    | MirWireExprKind::IterOpen { .. }
                    | MirWireExprKind::IterNext { .. } => true,
                    MirWireExprKind::Call { .. } => {
                        matches!(
                            expr.std_api_id,
                            Some(
                                sequence::FOLD_API
                                    | sequence::TRY_FOLD_API
                                    | sequence::TRY_COLLECT_API
                                    | io::WITH_READER_API
                                    | io::WITH_WRITER_API
                                    | math::CLAMP_API
                                    | RAW_ADDR_OF_API
                            )
                        )
                    }
                    MirWireExprKind::Binary { operator, .. } => {
                        matches!(operator.as_str(), "+" | "-" | "*" | "/" | "%")
                            && FixedIntegerType::from_type_token(&expr.ty).is_some()
                    }
                    MirWireExprKind::AsCast { target, .. } => matches!(
                        target,
                        MirCastTarget::SignedInt { .. }
                            | MirCastTarget::UnsignedInt { .. }
                            | MirCastTarget::Char
                    ),
                    _ => false,
                }),
    };
    let mut ordinary = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for (index, function) in module.functions.iter().enumerate() {
        let error = |message| format!("関数 {}: {message}", function.name);
        if !names.insert(&function.name) {
            return Err(error("関数名が重複しています"));
        }
        // Build the entry point from the bindings, without running the frontend's LLVM initializer.
        if !module.module_bindings.is_empty()
            && function.name == "__reml_module_init"
            && function.definition.is_none()
        {
            continue;
        }
        validate_effect_boundary(function)
            .map_err(|message| format!("関数 {}: {message}", function.name))?;
        let generic = specialize::has_type_parameters(function);
        // `pub` controls source visibility. Only main is exported as an executable entry point.
        if function.is_async
            || function.varargs
            || function.attributes.iter().any(|attribute| {
                !function
                    .capability_requirements
                    .iter()
                    .any(|requirement| requirement.matches_attribute(attribute))
            })
            || function.generic_layout_params.iter().any(|param| {
                !generic || param.copy_witness_param.is_some() || param.copy_witness_trait.is_some()
            })
            || !function.dict_ref_ids.is_empty()
            || function
                .callable_effects()
                .iter()
                .chain(&function.declared_effects)
                .any(|effect| {
                    !matches!(
                        effect.as_str(),
                        "io" | "io.blocking" | "write" | "unsafe" | "ffi" | "panic"
                    ) && !(effect == "mem"
                        && module.static_collector_methods.contains(&function.name))
                })
        {
            return Err(error("関数の属性・効果または呼出し規約が未対応です"));
        }
        if generic {
            if module.active_kinds.contains_key(&function.name) {
                return Err(error("アクティブパターンの入出力型が確定していません"));
            }
            state.specializations.register(function, index);
            continue;
        }
        let params = function
            .params
            .iter()
            .map(|param| state.types.parse(&param.ty, 0))
            .collect::<Result<_, _>>()
            .map_err(|message| format!("関数 {}: {message}", function.name))?;
        let result = state
            .types
            .parse(&function.return_type, 0)
            .map_err(|message| format!("関数 {}: {message}", function.name))?;
        if module.active_kinds.get(&function.name) == Some(&MirActivePatternKind::Partial)
            && !matches!(result, ScalarType::Option(_))
        {
            return Err(error("部分アクティブパターンには Option<T> が必要です"));
        }
        state.signatures.insert(
            function.name.clone(),
            Signature {
                index: ordinary.len(),
                params,
                result,
            },
        );
        ordinary.push(function);
    }

    let main = state.signatures.get("main").ok_or("main が必要です")?;
    if !main.params.is_empty() || main.result != ScalarType::Int(INT64) {
        return Err("main のシグネチャは fn main() -> Int64 に限ります".into());
    }
    let main = main.index;
    state.generated.first = ordinary.len();
    let main = state.lower_module_bindings(&module.module_bindings, main)?;
    let mut lowered = Vec::with_capacity(ordinary.len());
    let empty = specialize::TypeArguments::new();
    for function in ordinary {
        let signature = state.signatures[&function.name].clone();
        lowered.push(Lowerer::lower(
            function,
            &signature,
            &empty,
            &[],
            None,
            &mut state,
        )?);
    }
    while let Some(instance) = state.specializations.pending.pop_front() {
        let wire = instance.wire(&module.functions[instance.template]);
        let lowered = Lowerer::lower(
            &wire,
            &instance.signature,
            &instance.arguments,
            &instance.ancestry,
            instance.collector_tag,
            &mut state,
        )?;
        state.generated.define(instance.signature.index, lowered);
    }
    for function in std::mem::take(&mut state.generated.functions) {
        lowered.push(function.ok_or("生成した関数の本体がありません")?);
    }
    if !state.active_kinds.is_empty() {
        validate_active_pattern_effects(&lowered, &state.active_kinds, &state.signatures)?;
    }
    Ok(Program {
        functions: lowered,
        externs: state.externs,
        c_function_pointers: state.types.c_function_pointers,
        main,
        strings: state.strings,
        globals: state.globals,
        launch_capabilities_slot,
        has_panic: state.has_panic,
    })
}

fn validate_active_pattern_effects(
    lowered_functions: &[Function],
    active_kinds: &BTreeMap<String, MirActivePatternKind>,
    signatures: &BTreeMap<String, Signature>,
) -> Result<(), String> {
    // Alternative backends accept only active patterns with pure bodies.
    // Use the call graph to detect effects reached through ordinary calls.
    let mut callers = vec![Vec::new(); lowered_functions.len()];
    let mut unsupported_effect = vec![None; lowered_functions.len()];
    let mut pending = Vec::new();
    for (index, function) in lowered_functions.iter().enumerate() {
        let mut effect = None;
        for operation in function.blocks.iter().flat_map(|block| &block.operations) {
            match operation {
                Operation::Call(_, callee, _) => callers[*callee].push(index),
                Operation::ExternCall(..) => effect = Some("unsafe 効果"),
                Operation::IoCall(_, runtime, _) if runtime.is_stdio() => effect = Some("io 効果"),
                Operation::ClosureCall(..)
                | Operation::SequenceCall(
                    _,
                    sequence::SequenceRuntime::TryCollect
                    | sequence::SequenceRuntime::TryCollectAudited,
                    ..,
                ) => {
                    effect = Some("間接呼び出しの効果");
                }
                Operation::PanicRaise(..) => effect = Some("panic 効果"),
                _ => {}
            }
        }
        if function.io_effect {
            effect = Some("io 効果");
        }
        if function.mut_effect {
            effect = Some("write 効果");
        }
        if function.unsafe_effect {
            effect = Some("unsafe 効果");
        }
        if effect.is_some() {
            unsupported_effect[index] = effect;
            pending.push(index);
        }
    }
    while let Some(callee) = pending.pop() {
        for &caller in &callers[callee] {
            if unsupported_effect[caller].is_none() {
                unsupported_effect[caller] = unsupported_effect[callee];
                pending.push(caller);
            }
        }
    }
    for name in active_kinds.keys() {
        if let Some(effect) = unsupported_effect[signatures[name.as_str()].index] {
            return Err(format!("アクティブパターン {name} の{effect}は未対応です"));
        }
    }
    Ok(())
}

enum LowerError {
    Unsupported(String),
    Returned,
}

impl From<String> for LowerError {
    fn from(message: String) -> Self {
        Self::Unsupported(message)
    }
}

#[derive(Clone, Copy)]
enum Owner {
    Local(Slot),
    Temporary(Value),
}

#[derive(Clone)]
struct DeferredCleanup {
    expression: usize,
    scope: Scope,
    depth: usize,
}

#[derive(Clone)]
struct CleanupScope {
    first_owner: usize,
    defers: Vec<DeferredCleanup>,
    raw_borrows: Option<Slot>,
}

#[derive(Clone, Copy)]
struct DeferExit {
    scope_depth: usize,
    owner_depth: usize,
    exit_depth: usize,
    continuation: BlockId,
}

#[derive(Clone, Copy)]
struct LoopTargets {
    scope_depth: usize,
    owner_depth: usize,
    head: BlockId,
    exit: BlockId,
    result: Option<(Slot, ScalarType)>,
}

struct Lowerer<'a> {
    wire: &'a WireFunction,
    module: &'a mut ModuleLowering,
    type_arguments: &'a specialize::TypeArguments,
    ancestry: &'a [usize],
    collector_tag: Option<i128>,
    exprs: BTreeMap<usize, &'a MirWireExpr>,
    function: Function,
    block: BlockId,
    return_type: ScalarType,
    owners: Vec<Owner>,
    borrowed_array_temporaries: BTreeMap<Value, Value>,
    cleanup_scopes: Vec<CleanupScope>,
    loop_targets: Vec<LoopTargets>,
    has_raw_addresses: bool,
    exit_values: Vec<Value>,
    return_positions: BTreeSet<usize>,
    lowering_defer: bool,
    defer_exit: Option<DeferExit>,
}

impl<'a> Lowerer<'a> {
    fn value_positions(
        wire: &WireFunction,
        exprs: &BTreeMap<usize, &MirWireExpr>,
    ) -> BTreeSet<usize> {
        let mut pending = vec![wire.body];
        pending.extend(wire.exprs.iter().filter_map(|expr| match expr.kind {
            MirWireExprKind::Return { value } => value,
            MirWireExprKind::Lambda { body, .. } => Some(body),
            _ => None,
        }));
        let mut positions = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !positions.insert(id) {
                continue;
            }
            match exprs.get(&id).map(|expr| &expr.kind) {
                Some(MirWireExprKind::Block {
                    tail: Some(tail), ..
                }) => pending.push(*tail),
                Some(MirWireExprKind::IfElse {
                    then_branch,
                    else_branch,
                    ..
                }) => {
                    pending.extend([*then_branch, *else_branch]);
                }
                Some(MirWireExprKind::Match { arms, .. }) => {
                    pending.extend(arms.iter().map(|arm| arm.body));
                }
                Some(MirWireExprKind::EffectBlock { body } | MirWireExprKind::Unsafe { body }) => {
                    pending.push(*body);
                }
                _ => {}
            }
        }
        positions
    }

    fn lower(
        wire: &'a WireFunction,
        signature: &Signature,
        type_arguments: &'a specialize::TypeArguments,
        ancestry: &'a [usize],
        collector_tag: Option<i128>,
        module: &'a mut ModuleLowering,
    ) -> Result<Function, String> {
        let exprs: BTreeMap<_, _> = wire.exprs.iter().map(|expr| (expr.id, expr)).collect();
        if exprs.len() != wire.exprs.len() {
            return Err(format!(
                "関数 {}: MIR ノード ID が重複しています",
                wire.name
            ));
        }
        let mut function = Function::new(signature.params.clone(), signature.result);
        function.io_effect = wire
            .callable_effects()
            .iter()
            .chain(&wire.declared_effects)
            .any(|effect| effect == "io");
        function.mut_effect = wire
            .callable_effects()
            .iter()
            .chain(&wire.declared_effects)
            .any(|effect| effect == "write");
        function.unsafe_effect = wire.is_unsafe
            || wire
                .callable_effects()
                .iter()
                .chain(&wire.declared_effects)
                .any(|effect| effect == "unsafe")
            || wire
                .exprs
                .iter()
                .any(|expr| matches!(expr.kind, MirWireExprKind::Unsafe { .. }));
        let mut lowerer = Self {
            wire,
            module,
            type_arguments,
            ancestry,
            collector_tag,
            return_positions: Self::value_positions(wire, &exprs),
            exprs,
            block: 0,
            function,
            return_type: signature.result,
            owners: Vec::new(),
            borrowed_array_temporaries: BTreeMap::new(),
            cleanup_scopes: Vec::new(),
            loop_targets: Vec::new(),
            has_raw_addresses: wire
                .exprs
                .iter()
                .any(|expr| expr.std_api_id == Some(RAW_ADDR_OF_API)),
            exit_values: Vec::new(),
            lowering_defer: false,
            defer_exit: None,
        };
        lowerer.check_launch_capabilities();
        let mut scope = Scope::new();
        for (index, (param, ty)) in wire.params.iter().zip(&signature.params).enumerate() {
            let slot = lowerer.slot(*ty);
            if scope
                .insert(
                    param.name.clone(),
                    Binding {
                        slot,
                        ty: *ty,
                        mutable: false,
                    },
                )
                .is_some()
            {
                return Err(format!(
                    "関数 {}: 引数名 {} が重複しています",
                    wire.name, param.name
                ));
            }
            lowerer.push(Operation::Store(slot, index));
        }
        let result = lowerer.expression(wire.body, &scope, 0);
        match lowerer.finish_body(wire.body, result) {
            Ok(()) | Err(LowerError::Returned) => {}
            Err(LowerError::Unsupported(message)) => return Err(message),
        }
        Ok(lowerer.function)
    }

    fn check_launch_capabilities(&mut self) {
        if self.wire.capability_requirements.is_empty() {
            return;
        }
        let slot = self
            .module
            .launch_capabilities_slot
            .expect("起動時の権限を保持する領域");
        let launch = self.function.value(ScalarType::Int(INT64));
        self.push(Operation::GlobalLoad(launch, slot));
        let denied = self.new_block();
        self.function.blocks[denied].terminator = Some(Terminator::PanicReturn);
        for requirement in &self.wire.capability_requirements {
            let id = self.module.strings.len();
            self.module
                .strings
                .push(requirement.id.clone().expect("検証済みの権限ID"));
            let stage = self.module.strings.len();
            self.module.strings.push(
                CapabilityStage::parse(&requirement.stage)
                    .expect("検証済みの要求Stage")
                    .as_str()
                    .into(),
            );
            let allowed = self.function.value(ScalarType::Bool);
            self.push(Operation::CheckLaunchCapability {
                allowed,
                launch,
                id,
                stage,
            });
            let continued = self.new_block();
            self.terminate(Terminator::Branch(allowed, continued, denied));
            self.block = continued;
        }
    }

    fn finish_body(
        &mut self,
        id: usize,
        result: Result<(Value, ScalarType), LowerError>,
    ) -> Result<(), LowerError> {
        match result {
            Ok((value, ty)) => self.return_value(id, value, ty),
            Err(LowerError::Returned) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn return_value(&mut self, id: usize, value: Value, ty: ScalarType) -> Result<(), LowerError> {
        self.check_type(id, ty, self.return_type)?;
        let before = (self.module.has_panic
            && self
                .cleanup_scopes
                .iter()
                .any(|scope| !scope.defers.is_empty()))
        .then(|| self.function.panic_generation(self.block));
        let returning_result = matches!(ty, ScalarType::Result(_));
        self.exit_values.push(value);
        let cleaned = self.finish_scopes();
        self.exit_values.pop();
        cleaned?;
        if let Some(before) = before {
            let (continued, failed) = self.function.branch_after_call(self.block, before);
            self.block = failed;
            if returning_result {
                self.push(Operation::KeepReturnedError(value, before));
            }
            self.release(value);
            self.terminate(Terminator::PanicReturn);
            self.block = continued;
        }
        let value = if self.function.result == ScalarType::Boxed {
            self.box_field(value, ty)
        } else {
            value
        };
        self.terminate(Terminator::Return(value));
        Ok(())
    }

    fn finish_scopes(&mut self) -> Result<(), LowerError> {
        let scope_depth = self.defer_exit.map_or(0, |boundary| boundary.scope_depth);
        let owner_depth = self.defer_exit.map_or(0, |boundary| boundary.owner_depth);
        let scopes = self.cleanup_scopes.clone();
        let owners = self.owners.clone();
        let result = (|| {
            while self.cleanup_scopes.len() > scope_depth {
                let first_owner = self
                    .cleanup_scopes
                    .last()
                    .expect("有効なブロック")
                    .first_owner;
                self.finish_scope(first_owner)?;
            }
            self.release_owners(owner_depth..self.owners.len());
            Ok(())
        })();
        self.cleanup_scopes = scopes;
        self.owners = owners;
        result
    }

    fn finish_scope(&mut self, first_owner: usize) -> Result<(), LowerError> {
        // If cleanup fails, do not run the scope's scheduled cleanup again.
        let scope = self.cleanup_scopes.last_mut().expect("有効なブロック");
        let defers = std::mem::take(&mut scope.defers);
        let raw_borrows = scope.raw_borrows;
        self.emit_defers(defers)?;
        if let Some(slot) = raw_borrows {
            self.push(Operation::ReleaseRawBorrows(slot));
        }
        self.release_owners(first_owner..self.owners.len());
        self.owners.truncate(first_owner);
        self.cleanup_scopes.pop();
        Ok(())
    }

    fn jump_loop(
        &mut self,
        id: usize,
        action: reml_mir::MirLoopAction,
        value: Option<(Value, ScalarType)>,
    ) -> Result<(), LowerError> {
        use reml_mir::MirLoopAction;
        let target = self
            .loop_targets
            .last()
            .copied()
            .filter(|target| {
                self.defer_exit
                    .is_none_or(|defer| target.scope_depth >= defer.scope_depth)
            })
            .ok_or_else(|| self.error(id, "ループ制御には同じ実行境界のループが必要です"))?;
        let result = match (action, target.result, value) {
            (MirLoopAction::Break, Some((slot, expected)), value) => {
                let (value, ty) =
                    value.unwrap_or_else(|| (self.constant(0, ScalarType::Unit), ScalarType::Unit));
                self.check_type(id, ty, expected)?;
                Some((slot, value))
            }
            (_, _, None) => None,
            _ => return Err(self.error(id, "値付き break の脱出先には結果を持つループが必要です")),
        };
        let scopes = self.cleanup_scopes.clone();
        let owners = self.owners.clone();
        if let Some((_, value)) = result {
            self.exit_values.push(value);
        }
        let jumped = (|| {
            while self.cleanup_scopes.len() > target.scope_depth {
                let scope = self.cleanup_scopes.last().expect("有効なブロック");
                let before = (self.module.has_panic && !scope.defers.is_empty())
                    .then(|| self.function.panic_generation(self.block));
                self.finish_scope(scope.first_owner)?;
                if let Some(before) = before {
                    let (continued, failed) = self.function.branch_after_call(self.block, before);
                    self.block = failed;
                    self.panic_return()?;
                    self.block = continued;
                }
            }
            self.release_owners(target.owner_depth..self.owners.len());
            if let Some((slot, value)) = result {
                self.push(Operation::Store(slot, value));
            }
            self.terminate(Terminator::Jump(match action {
                MirLoopAction::Break => target.exit,
                MirLoopAction::Continue => target.head,
            }));
            Ok(())
        })();
        self.cleanup_scopes = scopes;
        self.owners = owners;
        if result.is_some() {
            self.exit_values.pop();
        }
        jumped
    }

    fn panic_return(&mut self) -> Result<(), LowerError> {
        let exit_depth = self.defer_exit.map_or(0, |boundary| boundary.exit_depth);
        let values = self.exit_values.split_off(exit_depth);
        for &value in values.iter().rev() {
            self.release(value);
        }
        let cleaned = self.finish_scopes();
        self.exit_values.extend(values);
        match cleaned {
            Ok(()) => {
                let terminator = self.defer_exit.map_or(Terminator::PanicReturn, |boundary| {
                    Terminator::Jump(boundary.continuation)
                });
                self.terminate(terminator);
            }
            Err(LowerError::Returned) => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn call_operation(&mut self, call: Operation) -> Result<(), LowerError> {
        self.call_with_failure_cleanup(call, self.owners.len())
    }

    fn call_with_failure_cleanup(
        &mut self,
        call: Operation,
        first_temporary: usize,
    ) -> Result<(), LowerError> {
        let before = self
            .module
            .has_panic
            .then(|| self.function.panic_generation(self.block));
        self.push(call);
        if let Some(before) = before {
            let (continued, failed) = self.function.branch_after_call(self.block, before);
            self.block = failed;
            // Release C call argument temporaries before cleaning up the enclosing Reml scope.
            self.release_owners(first_temporary..self.owners.len());
            let temporaries = self.owners.split_off(first_temporary);
            let result = self.panic_return();
            self.owners.extend(temporaries);
            result?;
            self.block = continued;
        }
        Ok(())
    }

    fn release_owners(&mut self, range: std::ops::Range<usize>) {
        for index in range.rev() {
            let owned = match self.owners[index] {
                Owner::Local(slot) => self.load(slot),
                Owner::Temporary(value) => value,
            };
            self.release(owned);
        }
    }

    fn emit_defers(&mut self, defers: Vec<DeferredCleanup>) -> Result<(), LowerError> {
        let previous = std::mem::replace(&mut self.lowering_defer, true);
        for defer in defers.into_iter().rev() {
            let continuation = self.new_block();
            let previous_exit = self.defer_exit.replace(DeferExit {
                scope_depth: self.cleanup_scopes.len(),
                owner_depth: self.owners.len(),
                exit_depth: self.exit_values.len(),
                continuation,
            });
            if self.module.has_panic {
                self.push(Operation::CleanupMarker(true));
            }
            let result = self.expression(defer.expression, &defer.scope, defer.depth);
            self.defer_exit = previous_exit;
            match result {
                Ok((value, _)) => {
                    self.release(value);
                    self.terminate(Terminator::Jump(continuation));
                }
                Err(LowerError::Returned) => {}
                Err(error) => {
                    self.lowering_defer = previous;
                    return Err(error);
                }
            }
            self.block = continuation;
            if self.module.has_panic {
                self.push(Operation::CleanupMarker(false));
            }
        }
        self.lowering_defer = previous;
        Ok(())
    }

    fn track_temporary(&mut self, value: Value) -> Value {
        let owner = self
            .borrowed_array_temporaries
            .get(&value)
            .copied()
            .unwrap_or(value);
        if self.function.values[owner].is_owned() {
            self.owners.push(Owner::Temporary(owner));
        }
        value
    }

    fn error(&self, id: usize, message: impl std::fmt::Display) -> LowerError {
        let span = self
            .exprs
            .get(&id)
            .and_then(|expr| expr.span.as_ref())
            .map(|span| format!(" ({}..{})", span.start, span.end))
            .unwrap_or_default();
        format!(
            "関数 {} の MIR ノード {id}{span}: {message}",
            self.wire.name
        )
        .into()
    }

    fn expr(&self, id: usize) -> Result<&'a MirWireExpr, LowerError> {
        let expr = self
            .exprs
            .get(&id)
            .copied()
            .ok_or_else(|| self.error(id, "参照先がありません"))?;
        if !expr.dict_ref_ids.is_empty() || expr.runtime_call_id.is_some() {
            return Err(self.error(id, "辞書または内部ランタイム呼び出しが未対応です"));
        }
        Ok(expr)
    }

    fn check_type(
        &self,
        id: usize,
        actual: ScalarType,
        expected: ScalarType,
    ) -> Result<(), LowerError> {
        if actual == expected {
            Ok(())
        } else {
            Err(self.error(id, "MIR の型が一致しません"))
        }
    }

    fn expression(
        &mut self,
        id: usize,
        scope: &Scope,
        depth: usize,
    ) -> Result<(Value, ScalarType), LowerError> {
        let mark = self.owners.len();
        let scopes = self.cleanup_scopes.len();
        let result = self.lower_expression(id, scope, depth);
        self.owners.truncate(mark);
        self.cleanup_scopes.truncate(scopes);
        result
    }

    fn lower_expression(
        &mut self,
        id: usize,
        scope: &Scope,
        depth: usize,
    ) -> Result<(Value, ScalarType), LowerError> {
        if depth > 256 {
            return Err(self.error(id, "MIR の参照階層が初期対応範囲を超えています"));
        }
        let expr = self.expr(id)?;
        if let MirWireExprKind::LoopControl { action } = expr.kind {
            self.jump_loop(id, action, None)?;
            return Err(LowerError::Returned);
        }
        if let MirWireExprKind::BreakValue { value } = expr.kind {
            let value = self.expression(value, scope, depth + 1)?;
            self.jump_loop(id, reml_mir::MirLoopAction::Break, Some(value))?;
            return Err(LowerError::Returned);
        }
        if let MirWireExprKind::Return { value } = expr.kind {
            if self.lowering_defer {
                return Err(self.error(id, "defer の実行中に return する式は未対応です"));
            }
            let (value, ty) = if let Some(value) = value {
                self.expression(value, scope, depth + 1)?
            } else {
                (self.constant(0, ScalarType::Unit), ScalarType::Unit)
            };
            self.return_value(id, value, ty)?;
            return Err(LowerError::Returned);
        }
        if let MirWireExprKind::Panic { argument } = expr.kind {
            let message = if let Some(argument) = argument {
                let (message, ty) = self.expression(argument, scope, depth + 1)?;
                self.check_type(id, ty, ScalarType::Str)?;
                message
            } else {
                let index = self.module.strings.len();
                self.module.strings.push("panic".into());
                let message = self.value(ScalarType::Str);
                self.push(Operation::StringConstant(message, index));
                message
            };
            self.push(Operation::PanicRaise(message));
            self.release(message);
            self.panic_return()?;
            return Err(LowerError::Returned);
        }
        if expr.std_api_id.is_some() && !matches!(expr.kind, MirWireExprKind::Call { .. }) {
            if let Some(api) = expr.std_api_id.and_then(callback::Api::descriptor_constant) {
                let ty = self.parse_type(id, &expr.ty)?;
                let value = self.lower_callback_api(id, api, &[], ty, scope, depth)?;
                return Ok((value, ty));
            }
            return Err(self.error(id, "標準 API を値として使う式が未対応です"));
        }
        let depth = depth + 1;
        match &expr.kind {
            MirWireExprKind::Block { .. } => return self.lower_block(expr, scope, depth),
            MirWireExprKind::EffectBlock { body } | MirWireExprKind::Unsafe { body } => {
                // 本体の全経路が終了する場合、外側の式には値の配置が要らない。
                let (value, actual) = self.expression(*body, scope, depth)?;
                let ty = self.parse_type(id, &expr.ty)?;
                self.check_type(id, actual, ty)?;
                return Ok((value, ty));
            }
            _ => {}
        }
        let ty = match (&expr.kind, expr.ty.as_str()) {
            // すべての分岐が途中で退出する場合に合流値はない。
            (
                MirWireExprKind::IfElse { .. }
                | MirWireExprKind::Match { .. }
                | MirWireExprKind::Loop { .. },
                "Never",
            ) => ScalarType::Unit,
            _ => self.parse_type(id, &expr.ty)?,
        };
        let value = match &expr.kind {
            MirWireExprKind::Literal { value } => {
                let literal = serde_json::from_value::<MirScalarLiteral>(value.clone())
                    .map_err(|_| self.error(id, "未対応のリテラル形式です"))?;
                self.literal(id, ty, &literal)?
            }
            MirWireExprKind::Identifier { ident } => {
                if let Some(name) = identifier(ident).filter(|name| !scope.contains_key(*name)) {
                    if let Some(binding) = self.module.bindings.get(name) {
                        self.check_type(id, binding.result, ty)?;
                        let getter = binding.index;
                        let value = self.value(ty);
                        self.call_operation(Operation::Call(value, getter, Vec::new()))?;
                        self.retain(value);
                        return Ok((value, ty));
                    }
                    if self.is_constructor(ty, name) {
                        return Ok((self.construct_variant(id, ty, name, &[], scope, depth)?, ty));
                    }
                    if let Some(signature) = self.function_signature(id, name, &expr.ty)? {
                        return Ok((self.named_closure(id, ty, &signature)?, ty));
                    }
                }
                let binding = self.binding(id, ident, scope)?;
                if let ScalarType::ArrayBorrow(layout, writable) = ty {
                    match binding.ty {
                        ScalarType::Array(bound)
                            if bound == layout && (!writable || binding.mutable) =>
                        {
                            let address = self.value(ty);
                            self.push(Operation::SlotAddress(address, binding.slot));
                            return Ok((address, ty));
                        }
                        ScalarType::ArrayBorrow(bound, _)
                            if bound == layout && (!writable || binding.ty == ty) =>
                        {
                            return Ok((self.load(binding.slot), ty));
                        }
                        _ => {}
                    }
                }
                self.check_type(id, binding.ty, ty)?;
                let value = self.load(binding.slot);
                // Reading local bindings and borrowed arguments gives the expression result its own owner.
                self.retain(value);
                value
            }
            MirWireExprKind::FunctionAddress { .. } => {
                return Err(self.error(
                    id,
                    "Reml の関数を C の関数ポインタにするには LLVM AOT を指定してください",
                ));
            }
            MirWireExprKind::ExternAddress { binding } => {
                let index = *self.module.extern_indices.get(binding).ok_or_else(|| {
                    self.error(id, "extern の関数ポインタの取得元を解決できません")
                })?;
                let result = self.value(ty);
                self.push(Operation::ExternAddress(result, index));
                result
            }
            MirWireExprKind::Tuple { elements } => self.tuple(id, ty, elements, scope, depth)?,
            MirWireExprKind::Array { elements } => {
                let value_ty = match ty {
                    ScalarType::ArrayBorrow(layout, false) => ScalarType::Array(layout),
                    _ => ty,
                };
                let Some((layout, expected)) = self.module.types.sequence_layout(value_ty) else {
                    return Err(self.error(id, "列の構築にはリスト型か配列型が必要です"));
                };
                let mut items = Vec::with_capacity(elements.len());
                for element in elements {
                    let (value, actual) = self.expression(*element, scope, depth)?;
                    self.check_type(*element, actual, expected)?;
                    let boxed = self.box_field(value, actual);
                    items.push(self.track_temporary(boxed));
                }
                let aggregate = match layout {
                    SequenceKind::Array => AggregateKind::Array,
                    SequenceKind::List => AggregateKind::List,
                };
                let value = self.aggregate(value_ty, aggregate, items);
                if ty == value_ty {
                    value
                } else {
                    let slot = self.slot(value_ty);
                    self.push(Operation::Store(slot, value));
                    let address = self.value(ty);
                    self.push(Operation::SlotAddress(address, slot));
                    self.borrowed_array_temporaries.insert(address, value);
                    address
                }
            }
            MirWireExprKind::ArrayLength { target } => {
                let (array, array_ty) = self.expression(*target, scope, depth)?;
                let (array, array_ty) = self.load_array_value(array, array_ty);
                let Some((layout, _)) = self.module.types.sequence_layout(array_ty) else {
                    return Err(self.error(id, "長さの取得にはリストか配列が必要です"));
                };
                self.check_type(id, ty, ScalarType::Int(INT64))?;
                let length = self.value(ty);
                self.push(Operation::SequenceLength(length, array, layout));
                self.release(array);
                length
            }
            MirWireExprKind::Index { target, index } => {
                let (target, target_ty) = self.expression(*target, scope, depth)?;
                let (target, target_ty) = self.load_array_value(target, target_ty);
                let Some((layout, element)) = self.module.types.sequence_layout(target_ty) else {
                    return Err(self.error(id, "添字アクセスの対象はリストか配列が必要です"));
                };
                self.check_type(id, element, ty)?;
                self.track_temporary(target);
                let (index, index_ty) = self.expression(*index, scope, depth)?;
                self.check_type(id, index_ty, ScalarType::Int(INT64))?;
                let boxed = self.value(Self::field_storage_type(ty));
                self.call_operation(Operation::ArrayGet(
                    boxed,
                    target,
                    index,
                    match layout {
                        SequenceKind::Array => ArrayAccess::Index,
                        SequenceKind::List => ArrayAccess::ListIndex,
                    },
                ))?;
                self.take_aggregate_field(target, boxed, ty)
            }
            MirWireExprKind::Record { fields, .. } => self.record(id, ty, fields, scope, depth)?,
            MirWireExprKind::FieldAccess { target, field } if expr.std_api_id.is_none() => {
                let (target_value, target_ty) = self.expression(*target, scope, depth)?;
                let (slot, field_ty) = match target_ty {
                    ScalarType::Diagnostic => self
                        .module
                        .types
                        .diagnostic_field(field)
                        .map_err(|message| self.error(id, message))?,
                    ScalarType::FfiError => {
                        let (slot, token) = match field.as_str() {
                            "kind" => (0, "FfiErrorKind"),
                            "library_path" => (1, "Option<Path>"),
                            "message" => (2, "Str"),
                            "symbol_name" => (3, "Option<Str>"),
                            _ => {
                                return Err(
                                    self.error(id, "FfiError に対応するフィールドがありません")
                                )
                            }
                        };
                        let ty = self
                            .module
                            .types
                            .parse(token, 0)
                            .map_err(|message| self.error(id, message))?;
                        (slot, ty)
                    }
                    ScalarType::Record(layout) => self.module.types.records[layout]
                        .iter()
                        .enumerate()
                        .find(|(_, (name, _))| name == field)
                        .map(|(slot, (_, ty))| (slot, *ty))
                        .ok_or_else(|| {
                            self.error(id, "レコードに対応するフィールドがありません")
                        })?,
                    _ => return Err(self.error(id, "射影の対象がレコード型ではありません")),
                };
                self.check_type(id, field_ty, ty)?;
                self.aggregate_field(AggregateKind::Record, target_value, slot, ty)
            }
            MirWireExprKind::TupleAccess { target, index } => {
                let (target_value, target_ty) = self.expression(*target, scope, depth)?;
                let ScalarType::Tuple(layout) = target_ty else {
                    return Err(self.error(id, "射影の対象がタプル型ではありません"));
                };
                let field_ty = self.module.types.tuples[layout]
                    .get(*index)
                    .copied()
                    .ok_or_else(|| self.error(id, "タプルの射影インデックスが範囲外です"))?;
                self.check_type(id, field_ty, ty)?;
                self.aggregate_field(AggregateKind::Tuple, target_value, *index, ty)
            }
            MirWireExprKind::Binary {
                operator,
                left,
                right,
            } => match operator.as_str() {
                ".." => self.tuple(id, ty, &[*left, *right], scope, depth)?,
                "&&" | "and" => self.branch(
                    *left,
                    [BranchValue::Expression(*right), BranchValue::Bool(false)],
                    ty,
                    scope,
                    depth,
                )?,
                "||" | "or" => self.branch(
                    *left,
                    [BranchValue::Bool(true), BranchValue::Expression(*right)],
                    ty,
                    scope,
                    depth,
                )?,
                _ => self.binary(id, operator, [*left, *right], ty, scope, depth)?,
            },
            MirWireExprKind::AsCast { expr, target } => {
                let (operand, source) = self.expression(*expr, scope, depth)?;
                self.cast(id, operand, source, ty, target)?
            }
            MirWireExprKind::Call {
                callee,
                args,
                extern_binding: None,
            } => self.call(expr, *callee, args, ty, scope, depth)?,
            MirWireExprKind::Call {
                args,
                extern_binding: Some(binding),
                ..
            } => self.extern_call(id, binding, args, ty, scope, depth)?,
            MirWireExprKind::Lambda { .. } => self.lambda(expr, ty, scope, depth)?,
            MirWireExprKind::Match { target, arms, .. } => {
                self.match_expression(id, *target, arms, ty, scope, depth)?
            }
            MirWireExprKind::Propagate { expr } => self.propagate(id, *expr, ty, scope, depth)?,
            MirWireExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => self.branch(
                *condition,
                [
                    BranchValue::Expression(*then_branch),
                    BranchValue::Expression(*else_branch),
                ],
                ty,
                scope,
                depth,
            )?,
            MirWireExprKind::While { body, .. }
            | MirWireExprKind::WhileMatch { matched: body }
            | MirWireExprKind::Loop { body } => {
                let diverges = expr.ty == "Never";
                let result = match expr.kind {
                    MirWireExprKind::While { .. } | MirWireExprKind::WhileMatch { .. } => {
                        self.check_type(id, ty, ScalarType::Unit)?;
                        None
                    }
                    _ if diverges => None,
                    _ => Some((self.slot(ty), ty)),
                };
                let head = self.new_block();
                self.terminate(Terminator::Jump(head));
                self.block = head;
                let done = self.new_block();
                if let MirWireExprKind::While { condition, .. } = expr.kind {
                    let (test, test_type) = self.expression(condition, scope, depth)?;
                    self.check_type(condition, test_type, ScalarType::Bool)?;
                    let loop_body = self.new_block();
                    self.terminate(Terminator::Branch(test, loop_body, done));
                    self.block = loop_body;
                }
                let owner_depth = self.owners.len();
                let pattern = if matches!(expr.kind, MirWireExprKind::WhileMatch { .. }) {
                    let MirWireExprKind::Match { target, arms, .. } = &self.expr(*body)?.kind
                    else {
                        return Err(self.error(id, "while let の本体にはパターン照合が必要です"));
                    };
                    Some((self.expression(*target, scope, depth)?, arms))
                } else {
                    None
                };
                self.loop_targets.push(LoopTargets {
                    scope_depth: self.cleanup_scopes.len(),
                    owner_depth,
                    head,
                    exit: done,
                    result,
                });
                let body_result = if let Some((target, arms)) = pattern {
                    self.match_evaluated(*body, target, arms, ScalarType::Unit, scope, depth)
                        .map(|value| (value, ScalarType::Unit))
                } else {
                    self.expression(*body, scope, depth)
                };
                self.loop_targets.pop();
                match body_result {
                    Ok((value, _)) => {
                        self.release(value);
                        self.terminate(Terminator::Jump(head));
                    }
                    Err(LowerError::Returned) => {}
                    Err(error) => return Err(error),
                }
                self.block = done;
                if diverges {
                    self.terminate(Terminator::Trap);
                    return Err(LowerError::Returned);
                }
                match result {
                    Some((slot, _)) => self.load(slot),
                    None => self.constant(0, ScalarType::Unit),
                }
            }
            MirWireExprKind::For {
                lowered: Some(lowered),
                ..
            } => {
                return self.expression(*lowered, scope, depth);
            }
            MirWireExprKind::IterOpen { source } | MirWireExprKind::IterNext { cursor: source } => {
                let (input, input_ty) = self.expression(*source, scope, depth)?;
                let runtime = match (input_ty, ty, &expr.kind) {
                    (ScalarType::Iter(_), _, MirWireExprKind::IterOpen { .. })
                        if input_ty == ty =>
                    {
                        sequence::SequenceRuntime::IterForOpen
                    }
                    (
                        ScalarType::Iter(element),
                        ScalarType::Option(option),
                        MirWireExprKind::IterNext { .. },
                    ) if self.module.types.options[option]
                        == self.module.types.sequence_elements[element] =>
                    {
                        sequence::SequenceRuntime::IterForNext
                    }
                    _ => return Err(self.error(id, "遅延列の走査型が一致しません")),
                };
                let mark = self.owners.len();
                self.track_temporary(input);
                let output = self.value(ty);
                self.call_with_failure_cleanup(
                    Operation::SequenceCall(output, runtime, vec![input], None),
                    mark,
                )?;
                self.release(input);
                output
            }
            _ => return Err(self.error(id, "この MIR 式は代替バックエンドの初期対応範囲外です")),
        };
        Ok((value, ty))
    }

    fn lower_block(
        &mut self,
        expr: &MirWireExpr,
        scope: &Scope,
        depth: usize,
    ) -> Result<(Value, ScalarType), LowerError> {
        let MirWireExprKind::Block {
            statements,
            tail,
            defers,
            defer_lifo,
        } = &expr.kind
        else {
            unreachable!("ブロックの lowering は Block ノードを受け取る");
        };
        let mut scope = scope.clone();
        let first_owner = self.owners.len();
        let actions = if statements
            .iter()
            .any(|stmt| matches!(stmt.kind, MirWireStmtKind::Defer { .. }))
        {
            Vec::new()
        } else {
            let registration_order = if defer_lifo.is_empty() {
                defers.clone()
            } else {
                defer_lifo.iter().rev().copied().collect()
            };
            registration_order
                .into_iter()
                .map(|expression| DeferredCleanup {
                    expression,
                    scope: scope.clone(),
                    depth,
                })
                .collect()
        };
        let raw_borrows = self.has_raw_addresses.then(|| {
            let slot = self.slot(ScalarType::Boxed);
            let empty = self.constant(0, ScalarType::Boxed);
            self.push(Operation::Store(slot, empty));
            slot
        });
        self.cleanup_scopes.push(CleanupScope {
            first_owner,
            defers: actions,
            raw_borrows,
        });
        for statement in statements {
            self.statement(expr.id, &statement.kind, &mut scope, depth)?;
        }
        let (value, actual) = if let Some(tail) = tail {
            self.expression(*tail, &scope, depth)?
        } else {
            (self.constant(0, ScalarType::Unit), ScalarType::Unit)
        };
        let ty = self.parse_type(expr.id, &expr.ty)?;
        self.check_type(expr.id, actual, ty)?;
        let before = (self.module.has_panic
            && self
                .cleanup_scopes
                .last()
                .is_some_and(|scope| !scope.defers.is_empty()))
        .then(|| self.function.panic_generation(self.block));
        let returning_result =
            matches!(ty, ScalarType::Result(_)) && self.return_positions.contains(&expr.id);
        self.exit_values.push(value);
        let cleaned = self.finish_scope(first_owner);
        if cleaned.is_ok() {
            if let Some(before) = before {
                let (continued, failed) = self.function.branch_after_call(self.block, before);
                self.block = failed;
                if returning_result {
                    self.push(Operation::KeepReturnedError(value, before));
                }
                self.panic_return()?;
                self.block = continued;
            }
        }
        self.exit_values.pop();
        cleaned?;
        Ok((value, ty))
    }

    fn branch(
        &mut self,
        condition: usize,
        branches: [BranchValue; 2],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let (test, test_type) = self.expression(condition, scope, depth)?;
        self.check_type(condition, test_type, ScalarType::Bool)?;
        let then_block = self.new_block();
        let else_block = self.new_block();
        let merge = self.new_block();
        let result = self.slot(ty);
        self.terminate(Terminator::Branch(test, then_block, else_block));
        let mut has_incoming = false;
        for (block, branch) in [then_block, else_block].into_iter().zip(branches) {
            self.block = block;
            let value = match branch {
                BranchValue::Expression(id) => {
                    let (value, actual) = match self.expression(id, scope, depth) {
                        Ok(value) => value,
                        Err(LowerError::Returned) => continue,
                        Err(error) => return Err(error),
                    };
                    self.check_type(id, actual, ty)?;
                    value
                }
                BranchValue::Bool(value) => {
                    self.check_type(condition, ScalarType::Bool, ty)?;
                    self.constant(i64::from(value), ty)
                }
            };
            self.push(Operation::Store(result, value));
            self.terminate(Terminator::Jump(merge));
            has_incoming = true;
        }
        self.block = merge;
        if !has_incoming {
            self.terminate(Terminator::Trap);
            return Err(LowerError::Returned);
        }
        Ok(self.load(result))
    }

    fn tuple(
        &mut self,
        id: usize,
        ty: ScalarType,
        elements: &[usize],
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let ScalarType::Tuple(layout) = ty else {
            return Err(self.error(id, "タプル構築の結果にタプル型が必要です"));
        };
        let fields = self.module.types.tuples[layout].clone();
        if fields.len() != elements.len() {
            return Err(self.error(id, "タプルの要素数が型と一致しません"));
        }
        let mut items = Vec::with_capacity(elements.len());
        for (element, expected) in elements.iter().zip(fields) {
            let (value, ty) = self.expression(*element, scope, depth)?;
            self.check_type(*element, ty, expected)?;
            let boxed = self.box_field(value, ty);
            items.push(self.track_temporary(boxed));
        }
        Ok(self.aggregate(ty, AggregateKind::Tuple, items))
    }

    fn record(
        &mut self,
        id: usize,
        ty: ScalarType,
        fields: &[MirRecordField],
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let ScalarType::Record(layout) = ty else {
            return Err(self.error(id, "レコード構築の結果にレコード型が必要です"));
        };
        let layout = self.module.types.records[layout].clone();
        if fields.len() != layout.len() {
            return Err(self.error(id, "レコードのフィールド数が型と一致しません"));
        }
        let mut items = vec![None; layout.len()];
        for field in fields {
            let slot = layout
                .iter()
                .position(|(name, _)| name == &field.name)
                .ok_or_else(|| self.error(id, "レコードのフィールド名が型と一致しません"))?;
            let (value, ty) = self.expression(field.value, scope, depth)?;
            self.check_type(field.value, ty, layout[slot].1)?;
            let boxed = self.box_field(value, ty);
            items[slot] = Some(self.track_temporary(boxed));
        }
        let items = items
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| self.error(id, "レコードのレイアウトに空きがあります"))?;
        let record = self.aggregate(ty, AggregateKind::Record, items);
        let schema = layout
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        let index = self.module.strings.len();
        self.module.strings.push(schema);
        self.push(Operation::RegisterSourceMetadata(
            record,
            SourceMetadataKind::Record,
            index,
        ));
        Ok(record)
    }

    fn box_field(&mut self, value: Value, ty: ScalarType) -> Value {
        if ty.is_aggregate() {
            return value;
        }
        if ty == ScalarType::Unit {
            return self.constant(0, ScalarType::Boxed);
        }
        // Transfer the raw string owner into the box.
        let boxed = self.value(ScalarType::Boxed);
        self.push(Operation::Box(boxed, value));
        boxed
    }

    fn aggregate(&mut self, ty: ScalarType, kind: AggregateKind, items: Vec<Value>) -> Value {
        let result = self.value(ty);
        self.push(Operation::Aggregate(result, kind, items.clone()));
        // The runtime retains fields it stores.
        for item in items.into_iter().rev() {
            self.release(item);
        }
        result
    }

    fn aggregate_field(
        &mut self,
        kind: AggregateKind,
        target: Value,
        index: usize,
        ty: ScalarType,
    ) -> Value {
        let value = self.borrow_aggregate_field(kind, target, index, ty);
        self.retain(value);
        self.release(target);
        value
    }

    fn borrow_aggregate_field(
        &mut self,
        kind: AggregateKind,
        target: Value,
        index: usize,
        ty: ScalarType,
    ) -> Value {
        let boxed = self.value(Self::field_storage_type(ty));
        if ty != ScalarType::Unit {
            self.push(Operation::AggregateGet(boxed, kind, target, index));
        }
        self.unbox_borrowed(boxed, ty)
    }

    fn field_storage_type(ty: ScalarType) -> ScalarType {
        if ty.is_aggregate() {
            ty
        } else {
            ScalarType::Boxed
        }
    }

    fn take_aggregate_field(&mut self, target: Value, boxed: Value, ty: ScalarType) -> Value {
        let value = self.unbox_borrowed(boxed, ty);
        self.retain(value);
        self.release(target);
        value
    }

    fn literal(
        &mut self,
        id: usize,
        ty: ScalarType,
        literal: &MirScalarLiteral,
    ) -> Result<Value, LowerError> {
        let number = match (literal, ty) {
            (MirScalarLiteral::Int { value, .. }, ScalarType::Int(integer)) => {
                let (min, max) = integer.bounds().expect("固定幅は型解析時に検査済み");
                if !(min..=max).contains(value) {
                    return Err(self.error(id, "整数リテラルが型の値域を超えています"));
                }
                *value as i64
            }
            (MirScalarLiteral::Bool { value }, ScalarType::Bool) => i64::from(*value),
            (MirScalarLiteral::Char { value }, ScalarType::Char) => {
                let mut chars = value.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => i64::from(u32::from(ch)),
                    _ => {
                        return Err(self
                            .error(id, "文字リテラルは Unicode スカラー1個である必要があります"))
                    }
                }
            }
            (MirScalarLiteral::Unit, ScalarType::Unit) => 0,
            (MirScalarLiteral::String { value: text, .. }, ScalarType::Str) => {
                let index = self.module.strings.len();
                self.module.strings.push(text.clone());
                let value = self.value(ty);
                self.push(Operation::StringConstant(value, index));
                return Ok(value);
            }
            (MirScalarLiteral::Float { raw }, ty) if ty.is_float() => {
                let raw = raw.replace('_', "");
                let number = if ty == ScalarType::Float32 {
                    raw.parse::<f32>().map(f64::from)
                } else {
                    raw.parse::<f64>()
                }
                .map_err(|_| self.error(id, "浮動小数点リテラルが不正です"))?;
                let value = self.value(ty);
                self.push(Operation::FloatConstant(value, number));
                return Ok(value);
            }
            _ => return Err(self.error(id, "この型のリテラルは未対応です")),
        };
        Ok(self.constant(number, ty))
    }

    fn binary(
        &mut self,
        id: usize,
        operator: &str,
        arguments: [usize; 2],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let (left, left_type) = self.expression(arguments[0], scope, depth)?;
        self.track_temporary(left);
        let (right, right_type) = self.expression(arguments[1], scope, depth)?;
        self.check_type(id, left_type, right_type)?;
        if left_type == ScalarType::Str {
            return self.string_binary(id, operator, ty, left, right);
        }
        let result = self.value(ty);
        let operation = match operator {
            "+" | "-" | "*" | "/" if left_type.is_float() => {
                self.check_type(id, ty, left_type)?;
                let arithmetic = match operator {
                    "+" => FloatArithmetic::Add,
                    "-" => FloatArithmetic::Subtract,
                    "*" => FloatArithmetic::Multiply,
                    _ => FloatArithmetic::Divide,
                };
                Operation::FloatArithmetic(result, arithmetic, left, right)
            }
            "+" | "-" | "*" | "/" | "%" => {
                let ScalarType::Int(integer) = left_type else {
                    return Err(self.error(id, "この型の整数演算は未対応です"));
                };
                self.check_type(id, ty, left_type)?;
                let op = match operator {
                    "+" => FixedIntegerOperator::Add,
                    "-" => FixedIntegerOperator::Subtract,
                    "*" => FixedIntegerOperator::Multiply,
                    "/" => FixedIntegerOperator::Divide,
                    _ => FixedIntegerOperator::Remainder,
                };
                return self
                    .call_operation(Operation::ScalarRuntimeCall(
                        result,
                        ScalarRuntime::Arithmetic,
                        vec![left, right],
                        vec![
                            op.runtime_code(),
                            i32::from(!integer.signed),
                            i32::from(integer.bits),
                        ],
                    ))
                    .map(|()| result);
            }
            "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                self.check_type(id, ty, ScalarType::Bool)?;
                if !(left_type.is_float()
                    || matches!(left_type, ScalarType::Int(_))
                    || left_type == ScalarType::Char
                    || (left_type == ScalarType::Bool && matches!(operator, "==" | "!=")))
                {
                    return Err(self.error(id, "この型の比較は未対応です"));
                }
                let comparison = match operator {
                    "==" => Comparison::Eq,
                    "!=" => Comparison::Ne,
                    "<" => Comparison::Lt,
                    "<=" => Comparison::Le,
                    ">" => Comparison::Gt,
                    _ => Comparison::Ge,
                };
                Operation::Compare(result, comparison, left, right)
            }
            _ => return Err(self.error(id, format!("未対応の演算子 {operator}"))),
        };
        self.push(operation);
        Ok(result)
    }

    fn string_binary(
        &mut self,
        id: usize,
        operator: &str,
        ty: ScalarType,
        left: Value,
        right: Value,
    ) -> Result<Value, LowerError> {
        if operator == "+" {
            self.check_type(id, ty, ScalarType::Str)?;
            let result = self.value(ty);
            self.push(Operation::StringCall(
                Some(result),
                StringRuntime::Concat,
                vec![left, right],
            ));
            self.release(right);
            self.release(left);
            return Ok(result);
        }
        let comparison = match operator {
            "==" => Comparison::Eq,
            "!=" => Comparison::Ne,
            "<" => Comparison::Lt,
            "<=" => Comparison::Le,
            ">" => Comparison::Gt,
            ">=" => Comparison::Ge,
            _ => return Err(self.error(id, "この文字列演算は未対応です")),
        };
        self.check_type(id, ty, ScalarType::Bool)?;
        let order_type = ScalarType::Int(INT64);
        let order = self.value(order_type);
        self.push(Operation::StringCall(
            Some(order),
            StringRuntime::Compare,
            vec![left, right],
        ));
        self.release(right);
        self.release(left);
        let result = self.value(ty);
        let zero = self.constant(0, order_type);
        self.push(Operation::Compare(result, comparison, order, zero));
        Ok(result)
    }

    fn cast(
        &mut self,
        id: usize,
        operand: Value,
        source: ScalarType,
        result: ScalarType,
        target: &MirCastTarget,
    ) -> Result<Value, LowerError> {
        use ScalarType::{Bool, Char, Float32, Float64, Int};
        let value = self.value(result);
        let operation = match (source, result, target) {
            (source, Float32, MirCastTarget::Float { bits: 32 })
            | (source, Float64, MirCastTarget::Float { bits: 64 }) => match source {
                Int(_) | Bool => Operation::FloatCast(value, FloatCast::FromInt, operand),
                _ if source == result => return Ok(operand),
                Float32 | Float64 => Operation::FloatCast(value, FloatCast::Resize, operand),
                _ => return Err(self.error(id, "この組み合わせの型変換は未対応です")),
            },
            (
                source,
                Int(ty),
                MirCastTarget::SignedInt { bits } | MirCastTarget::UnsignedInt { bits },
            ) if *bits == ty.bits
                && ty.signed == matches!(target, MirCastTarget::SignedInt { .. }) =>
            {
                let mut flags = vec![i32::from(!ty.signed), i32::from(ty.bits)];
                let (runtime, operand) = match source {
                    Float64 => (ScalarRuntime::CastFloat, operand),
                    Float32 => {
                        let widened = self.value(Float64);
                        self.push(Operation::FloatCast(widened, FloatCast::Resize, operand));
                        (ScalarRuntime::CastFloat, widened)
                    }
                    Int(_) | Bool => {
                        let source_kind = if source == Bool {
                            2
                        } else {
                            i32::from(source.is_unsigned())
                        };
                        flags.insert(0, source_kind);
                        (ScalarRuntime::CastInteger, operand)
                    }
                    _ => return Err(self.error(id, "この組み合わせの型変換は未対応です")),
                };
                return self
                    .call_operation(Operation::ScalarRuntimeCall(
                        value,
                        runtime,
                        vec![operand],
                        flags,
                    ))
                    .map(|()| value);
            }
            (Int(_), Char, MirCastTarget::Char) => {
                return self
                    .call_operation(Operation::ScalarRuntimeCall(
                        value,
                        ScalarRuntime::CastChar,
                        vec![operand],
                        vec![],
                    ))
                    .map(|()| value);
            }
            (Char, Char, MirCastTarget::Char) => return Ok(operand),
            (Float32 | Float64, Bool, MirCastTarget::Bool) => {
                Operation::FloatCast(value, FloatCast::ToBool, operand)
            }
            (Int(_), Bool, MirCastTarget::Bool) => {
                let zero = self.constant(0, source);
                Operation::Compare(value, Comparison::Ne, operand, zero)
            }
            (Bool, Bool, MirCastTarget::Bool) => return Ok(operand),
            _ => return Err(self.error(id, "この組み合わせの型変換は未対応です")),
        };
        self.push(operation);
        Ok(value)
    }

    fn extern_call(
        &mut self,
        id: usize,
        binding: &str,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let index = *self
            .module
            .extern_indices
            .get(binding)
            .ok_or_else(|| self.error(id, "extern 宣言を解決できません"))?;
        let signature = &self.module.externs[index];
        let result_abi = signature.result.clone();
        let params = signature.params.clone();
        if params.contains(&CParameterType::RetainedCallback) {
            return Err(self.error(
                id,
                "保持型 C コールバックは macOS arm64 の LLVM AOT を指定してください",
            ));
        }
        let result_type = match &result_abi {
            CReturnType::Void => ScalarType::Unit,
            CReturnType::Address(_) => {
                return Err(
                    self.error(id, "C オブジェクトポインタには LLVM AOT を指定してください")
                );
            }
            CReturnType::NullableFunctionPointer(_) => {
                return Err(
                    self.error(id, "`Option<FnPtr>` には LLVM AOT を指定してください")
                );
            }
            CReturnType::Scalar(ty) => ScalarType::c_scalar(*ty),
            CReturnType::FunctionPointer(signature) => {
                self.module.types.c_function_pointer(signature)?
            }
            CReturnType::OwnedForeign(owner) => {
                ScalarType::ForeignPointer(owner.pointee.scalar().ok_or_else(|| {
                    self.error(
                        id,
                        "不透明な C ハンドルの所有戻り値は LLVM AOT を指定してください",
                    )
                })?)
            }
        };
        let callback_call = params
            .iter()
            .any(|param| matches!(param, CParameterType::BorrowedCallback(_)));
        if callback_call {
            if !matches!(ty, ScalarType::Result(layout)
                if self.module.types.results[layout] == [result_type, ScalarType::FfiError])
            {
                return Err(self.error(
                    id,
                    "同期C呼び出しには Result<戻り値型, FfiError> が必要です",
                ));
            }
        } else {
            self.check_type(id, result_type, ty)?;
        }
        if params.len() != args.len() {
            return Err(self.error(id, "extern の引数の個数が一致しません"));
        }
        let owners_start = self.owners.len();
        let mut arguments = Vec::with_capacity(args.len());
        for (&expr, param) in args.iter().zip(&params) {
            let (value, actual) = self.expression(expr, scope, depth)?;
            let expected = match param {
                CParameterType::Scalar(ty) => ScalarType::c_scalar(*ty),
                CParameterType::Address(_) => {
                    return Err(
                        self.error(id, "C オブジェクトポインタには LLVM AOT を指定してください")
                    );
                }
                CParameterType::NullableFunctionPointer(_) => {
                    return Err(
                        self.error(id, "`Option<FnPtr>` には LLVM AOT を指定してください")
                    );
                }
                CParameterType::FunctionPointer(signature) => {
                    self.module.types.c_function_pointer(signature)?
                }
                CParameterType::BorrowedCallback(signature) => {
                    self.module.types.callback_handle(signature)?
                }
                CParameterType::RetainedCallback => unreachable!("事前に診断した C コールバック"),
                CParameterType::Borrowed(pointee) => ScalarType::RawPointer(*pointee),
                CParameterType::BorrowedRegion { .. } | CParameterType::BorrowedString => {
                    return Err("長さ付きの C 領域の借用は LLVM AOT を指定してください"
                        .to_owned()
                        .into());
                }
                CParameterType::BorrowedStruct(_) | CParameterType::BorrowedStructValue(_) => {
                    return Err("C 構造体の借用は LLVM AOT を指定してください"
                        .to_owned()
                        .into());
                }
                CParameterType::BorrowedForeign(pointee) => ScalarType::ForeignPointer(*pointee),
                CParameterType::BorrowedOpaque { .. } => {
                    return Err(self.error(
                        id,
                        "不透明な C ハンドルの借用は LLVM AOT を指定してください",
                    ));
                }
                CParameterType::Transferred(owner) => {
                    ScalarType::ForeignPointer(owner.pointee.scalar().ok_or_else(|| {
                        self.error(
                            id,
                            "不透明な C ハンドルの移譲は LLVM AOT を指定してください",
                        )
                    })?)
                }
            };
            self.check_type(expr, expected, actual)?;
            self.track_temporary(value);
            arguments.push(value);
        }
        // Check borrows once all arguments have been evaluated, and skip the foreign call if a check fails.
        for (argument, param) in arguments.iter_mut().zip(&params) {
            if let CParameterType::Borrowed(pointee) = param {
                let address = self.value(ScalarType::RawPointer(*pointee));
                self.call_with_failure_cleanup(
                    Operation::BorrowAddress(address, *argument, pointee.byte_size()),
                    owners_start,
                )?;
                *argument = address;
            }
        }
        let call_scope =
            self.prepare_foreign_arguments(index, &params, &mut arguments, owners_start)?;
        let address_type = match &result_abi {
            CReturnType::OwnedForeign(owner) => {
                ScalarType::RawPointer(owner.pointee.scalar().expect("スカラー経路の所有戻り値"))
            }
            _ => result_type,
        };
        let raw = self.value(address_type);
        let callback_merge = if callback_call {
            self.push(Operation::ExternCall(raw, index, arguments, None));
            let failure = self.value(ty);
            let owns_address = matches!(result_abi, CReturnType::OwnedForeign(_));
            self.push(Operation::ForeignCallbackFinish(
                failure,
                call_scope.expect("コールバックを借用済み"),
                owns_address.then_some((raw, index)),
            ));
            let null = self.constant(0, ty);
            let succeeded = self.value(ScalarType::Bool);
            self.push(Operation::Compare(succeeded, Comparison::Eq, failure, null));
            let success = self.new_block();
            let failed = self.new_block();
            let merge = self.new_block();
            let slot = self.slot(ty);
            self.terminate(Terminator::Branch(succeeded, success, failed));
            self.block = failed;
            self.push(Operation::Store(slot, failure));
            self.terminate(Terminator::Jump(merge));
            self.block = success;
            Some((merge, slot))
        } else {
            self.call_with_failure_cleanup(
                Operation::ExternCall(raw, index, arguments, call_scope),
                owners_start,
            )?;
            None
        };
        let success = if let CReturnType::OwnedForeign(owner) = result_abi {
            let result = self.value(result_type);
            let domain = self.module.strings.len();
            self.module.strings.push(owner.allocator_domain);
            self.call_with_failure_cleanup(
                Operation::AdoptForeignPointer(result, raw, index, domain),
                owners_start,
            )?;
            result
        } else {
            if matches!(result_abi, CReturnType::FunctionPointer(_)) {
                self.call_with_failure_cleanup(
                    Operation::CheckExternFunctionPointer(raw),
                    owners_start,
                )?;
            }
            raw
        };
        let result = if let Some((merge, slot)) = callback_merge {
            let payload = self.box_field(success, result_type);
            let ok = self.value(ty);
            self.push(Operation::AdtNew(ok, 0, payload));
            self.release(payload);
            self.push(Operation::Store(slot, ok));
            self.terminate(Terminator::Jump(merge));
            self.block = merge;
            self.load(slot)
        } else {
            success
        };
        self.release_owners(owners_start..self.owners.len());
        self.owners.truncate(owners_start);
        Ok(result)
    }

    fn prepare_foreign_arguments(
        &mut self,
        external: usize,
        params: &[CParameterType],
        arguments: &mut [Value],
        owners_start: usize,
    ) -> Result<Option<Value>, LowerError> {
        let mut scope = None;
        let mut managed = Vec::new();
        for (index, param) in params.iter().enumerate() {
            let (pointee, transfer, callback) = match param {
                CParameterType::BorrowedForeign(pointee) => (Some(*pointee), None, None),
                CParameterType::Transferred(owner) => {
                    let domain = self.module.strings.len();
                    self.module.strings.push(owner.allocator_domain.clone());
                    (
                        owner.pointee.scalar(),
                        Some(ForeignTransfer {
                            external,
                            parameter: index,
                            domain,
                        }),
                        None,
                    )
                }
                CParameterType::BorrowedCallback(signature) => (None, None, Some(signature)),
                _ => continue,
            };
            let scope = *scope.get_or_insert_with(|| {
                let scope = self.value(ScalarType::Boxed);
                self.push(Operation::ForeignCallNew(scope));
                scope
            });
            let address_type = if let Some(signature) = callback {
                let descriptor = callback::Descriptor::new(&mut self.module.strings, signature)
                    .ok_or_else(|| self.error(0, "C コールバックの ABI 記述子が無効です"))?;
                self.push(Operation::ForeignCallAddCallback(
                    scope,
                    arguments[index],
                    descriptor,
                ));
                self.module.types.c_function_pointer(signature)?
            } else {
                let pointee = pointee.expect("管理対象のデータポインタ型");
                self.push(Operation::ForeignCallAdd(
                    scope,
                    arguments[index],
                    pointee.byte_size(),
                    transfer,
                ));
                ScalarType::RawPointer(pointee)
            };
            managed.push((index, address_type));
        }
        let Some(scope) = scope else { return Ok(None) };
        let prepared = self.value(ScalarType::Boxed);
        self.call_with_failure_cleanup(
            Operation::ForeignCallPrepare(prepared, scope),
            owners_start,
        )?;
        for (position, (index, address_type)) in managed.into_iter().enumerate() {
            let address = self.value(address_type);
            self.push(Operation::ForeignCallAddress(address, prepared, position));
            arguments[index] = address;
        }
        Ok(Some(prepared))
    }

    fn raw_address(
        &mut self,
        id: usize,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let ([arg], ScalarType::RawPointer(pointee)) = (args, ty) else {
            return Err(self.error(id, "addr_of は固定幅のスカラーを指す必要があります"));
        };
        let borrow_scope = self
            .cleanup_scopes
            .last()
            .and_then(|scope| scope.raw_borrows)
            .ok_or_else(|| self.error(id, "addr_of には借用を保持するブロックが必要です"))?;
        let expected = ScalarType::c_scalar(pointee);
        let expression = self.expr(*arg)?;
        let binding = match &expression.kind {
            MirWireExprKind::Identifier { ident } => {
                identifier(ident).and_then(|name| scope.get(name))
            }
            _ => None,
        };
        let slot = if let Some(binding) = binding {
            self.check_type(*arg, expected, binding.ty)?;
            binding.slot
        } else {
            let (value, actual) = self.expression(*arg, scope, depth)?;
            self.check_type(*arg, expected, actual)?;
            let slot = self.function.slots.len();
            self.function.slots.push(expected);
            self.push(Operation::Store(slot, value));
            slot
        };
        let handle = self.value(ty);
        self.call_operation(Operation::RawAddress(
            handle,
            slot,
            pointee.byte_size(),
            borrow_scope,
        ))?;
        Ok(handle)
    }

    fn call_float_text(
        &mut self,
        id: usize,
        runtime: StringRuntime,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let [argument] = args else {
            return Err(self.error(id, "Floatの文字列変換には引数が1つ必要です"));
        };
        let (value, input) = self.expression(*argument, scope, depth)?;
        if runtime.parses_float() {
            self.check_type(id, input, ScalarType::Str)?;
            let ScalarType::Result(index) = ty else {
                return Err(self.error(id, "Floatの解析はResultを返す必要があります"));
            };
            let [ok, error] = self.module.types.results[index];
            self.check_type(id, ok, ScalarType::Float64)?;
            self.check_type(id, error, ScalarType::ParseError)?;
        } else {
            self.check_type(id, input, ScalarType::Float64)?;
            self.check_type(id, ty, ScalarType::Str)?;
        }
        let result = self.value(ty);
        self.push(Operation::StringCall(Some(result), runtime, vec![value]));
        self.release(value);
        Ok(result)
    }

    fn call(
        &mut self,
        call: &MirWireExpr,
        callee: usize,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        if let Some(&method) = self
            .module
            .native_io_methods
            .get(&self.wire.name)
            .and_then(|methods| methods.get(&call.id))
        {
            return self.io_call(
                call.id,
                io::IoRuntime::Direct(method),
                args,
                ty,
                scope,
                depth,
            );
        }
        let callee = self.expr(callee)?;
        if CFunctionPointer::from_type_token(&callee.ty).is_some() {
            let (target, callee_ty) = self.expression(callee.id, scope, depth)?;
            let ScalarType::CFunctionPointer(index) = callee_ty else {
                return Err(self.error(call.id, "C 関数ポインタが必要です"));
            };
            let signature = self.module.types.c_function_pointers[index].clone();
            let result_ty = signature
                .result
                .map_or(ScalarType::Unit, ScalarType::c_scalar);
            self.check_type(call.id, ty, result_ty)?;
            if signature.params.len() != args.len() {
                return Err(self.error(call.id, "C 関数ポインタの引数の個数が一致しません"));
            }
            let mut arguments = Vec::with_capacity(args.len());
            for (&arg, expected) in args.iter().zip(signature.params) {
                let (value, actual) = self.expression(arg, scope, depth)?;
                self.check_type(arg, actual, ScalarType::c_scalar(expected))?;
                arguments.push(value);
            }
            let result = self.value(ty);
            self.call_operation(Operation::ExternIndirectCall(
                result, target, index, arguments,
            ))?;
            return Ok(result);
        }
        let name = match &callee.kind {
            MirWireExprKind::Identifier { ident } => identifier(ident),
            _ => None,
        };
        if call.std_api_id.is_some() || callee.std_api_id.is_some() {
            if let Some(api) = call
                .std_api_id
                .filter(|_| call.std_api_id == callee.std_api_id)
                .and_then(callback::Api::from_id)
            {
                return self.lower_callback_api(call.id, api, args, ty, scope, depth);
            }
            if call.std_api_id == Some(RAW_ADDR_OF_API) && callee.std_api_id == call.std_api_id {
                return self.raw_address(call.id, args, ty, scope, depth);
            }
            if let Some(runtime) = call
                .std_api_id
                .filter(|_| call.std_api_id == callee.std_api_id)
                .and_then(math::Runtime::from_api)
            {
                return self.math_call(call.id, runtime, args, ty, scope, depth);
            }
            if let Some(runtime) = call
                .std_api_id
                .filter(|_| call.std_api_id == callee.std_api_id)
                .and_then(io::IoRuntime::from_api)
            {
                return self.io_call(call.id, runtime, args, ty, scope, depth);
            }
            if let Some(runtime) = call
                .std_api_id
                .filter(|_| call.std_api_id == callee.std_api_id)
                .and_then(sequence::SequenceRuntime::from_api)
            {
                return self.sequence_call(call.id, runtime, args, ty, scope, depth);
            }
            if let Some(runtime) = call
                .std_api_id
                .filter(|_| call.std_api_id == callee.std_api_id)
                .and_then(StringRuntime::float_conversion)
            {
                return self.call_float_text(call.id, runtime, args, ty, scope, depth);
            }
            if call.std_api_id == Some(JSON_STRINGIFY_API)
                && callee.std_api_id == Some(JSON_STRINGIFY_API)
            {
                self.check_type(call.id, ty, ScalarType::Str)?;
                let [arg] = args else {
                    return Err(self.error(call.id, "Json.stringify の引数の個数が不正です"));
                };
                let (input, input_type) = self.expression(*arg, scope, depth)?;
                if !matches!(input_type, ScalarType::Option(index)
                    if self.module.types.options[index] == ScalarType::AuditJson)
                {
                    return Err(self.error(call.id, "Json.stringify には Option<Json> が必要です"));
                }
                let result = self.value(ScalarType::Str);
                self.push(Operation::StringCall(
                    Some(result),
                    StringRuntime::JsonStringify,
                    vec![input],
                ));
                self.release(input);
                return Ok(result);
            }
            return Err(self.error(call.id, "この標準 API は未対応です"));
        }
        let direct_name = name.filter(|name| !scope.contains_key(*name));
        let signature = match direct_name {
            Some(name) => self.direct_function_signature(call.id, name, &callee.ty)?,
            None => None,
        };
        let Some(signature) = signature else {
            if direct_name == Some("Generator.from_fn") {
                return self.sequence_call(
                    call.id,
                    sequence::SequenceRuntime::FromFn,
                    args,
                    ty,
                    scope,
                    depth,
                );
            }
            if let Some(name) = direct_name.filter(|name| self.is_constructor(ty, name)) {
                return self.construct_variant(call.id, ty, name, args, scope, depth);
            }
            return self.call_closure(call.id, callee.id, args, ty, scope, depth);
        };
        self.check_type(call.id, signature.result, ty)?;
        if signature.params.len() != args.len() {
            return Err(self.error(call.id, "引数の個数が一致しません"));
        }
        let mut values = Vec::new();
        for (argument, param_type) in args.iter().zip(&signature.params) {
            let (value, arg_type) = self.expression(*argument, scope, depth)?;
            self.check_type(*argument, arg_type, *param_type)?;
            values.push(self.track_temporary(value));
        }
        let value = self.value(ty);
        self.call_operation(Operation::Call(value, signature.index, values.clone()))?;
        for argument in values.into_iter().rev() {
            self.release(argument);
        }
        Ok(value)
    }

    fn statement(
        &mut self,
        id: usize,
        statement: &MirWireStmtKind,
        scope: &mut Scope,
        depth: usize,
    ) -> Result<(), LowerError> {
        match statement {
            MirWireStmtKind::Let {
                pattern,
                value,
                mutable,
            } => {
                let (value, ty) = self.expression(*value, scope, depth)?;
                self.bind_local_pattern(id, pattern, value, ty, *mutable, scope)?;
            }
            MirWireStmtKind::Expr { expr } => {
                let (value, _) = self.expression(*expr, scope, depth)?;
                self.release(value);
            }
            MirWireStmtKind::Assign { target, value } => {
                let target = self.expr(*target)?;
                if let MirWireExprKind::Index {
                    target: array,
                    index,
                } = target.kind
                {
                    return self.write_array_element(array, index, *value, scope, depth);
                }
                let MirWireExprKind::Identifier { ident } = &target.kind else {
                    return Err(self.error(target.id, "この代入先は未対応です"));
                };
                let binding = self.binding(target.id, ident, scope)?;
                if !binding.mutable {
                    return Err(self.error(target.id, "可変束縛への代入だけに対応しています"));
                }
                let (value, ty) = self.expression(*value, scope, depth)?;
                self.check_type(target.id, binding.ty, ty)?;
                if ty.is_owned() {
                    // Acquire the right-hand owner before dropping the old one. Self-assignment uses the same path.
                    let previous = self.load(binding.slot);
                    self.release(previous);
                }
                self.push(Operation::Store(binding.slot, value));
            }
            MirWireStmtKind::Defer { expr } => {
                self.cleanup_scopes
                    .last_mut()
                    .expect("有効なブロック")
                    .defers
                    .push(DeferredCleanup {
                        expression: *expr,
                        scope: scope.clone(),
                        depth,
                    });
            }
            _ => return Err(self.error(id, "この MIR 文は代替バックエンドの初期対応範囲外です")),
        }
        Ok(())
    }

    fn load_array_value(&mut self, value: Value, ty: ScalarType) -> (Value, ScalarType) {
        let ScalarType::ArrayBorrow(layout, _) = ty else {
            return (value, ty);
        };
        let ty = ScalarType::Array(layout);
        let array = self.value(ty);
        self.push(Operation::LoadArrayPlace(array, value));
        self.retain(array);
        (array, ty)
    }

    fn write_array_element(
        &mut self,
        array: usize,
        index: usize,
        rhs: usize,
        scope: &Scope,
        depth: usize,
    ) -> Result<(), LowerError> {
        let expr = self.expr(array)?;
        let MirWireExprKind::Identifier { ident } = &expr.kind else {
            return Err(self.error(array, "固定長配列の局所束縛か書き込み借用が必要です"));
        };
        let binding = self.binding(array, ident, scope)?;
        let (place, layout) = match binding.ty {
            ScalarType::Array(layout) if binding.mutable => {
                let place = self.value(ScalarType::ArrayBorrow(layout, true));
                self.push(Operation::SlotAddress(place, binding.slot));
                (place, layout)
            }
            ScalarType::ArrayBorrow(layout, true) => (self.load(binding.slot), layout),
            _ => return Err(self.error(array, "固定長配列の書き込み権限がありません")),
        };
        let (index_value, index_ty) = self.expression(index, scope, depth)?;
        self.check_type(index, index_ty, ScalarType::Int(INT64))?;
        let (value, ty) = self.expression(rhs, scope, depth)?;
        self.check_type(rhs, ty, self.module.types.arrays[layout])?;
        let boxed = self.box_field(value, ty);
        let mark = self.owners.len();
        self.track_temporary(boxed);
        self.call_with_failure_cleanup(
            Operation::FixedArrayWrite(place, index_value, boxed),
            mark,
        )?;
        self.owners.truncate(mark);
        self.release(boxed);
        Ok(())
    }

    fn bind_local_pattern(
        &mut self,
        id: usize,
        pattern: &MirPattern,
        value: Value,
        ty: ScalarType,
        mutable: bool,
        scope: &mut Scope,
    ) -> Result<(), LowerError> {
        match (&pattern.kind, ty) {
            (MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard), _) => self.release(value),
            (MirPatternKind::Tagged(MirTaggedPatternKind::Var { name }), _) => {
                let slot = self.slot(ty);
                self.push(Operation::Store(slot, value));
                if ty.is_owned() {
                    self.owners.push(Owner::Local(slot));
                }
                scope.insert(name.clone(), Binding { slot, ty, mutable });
            }
            (
                MirPatternKind::Tagged(MirTaggedPatternKind::Tuple { elements }),
                ScalarType::Tuple(layout),
            ) => {
                let fields = self.module.types.tuples[layout].clone();
                if fields.len() != elements.len() {
                    return Err(self.error(id, "タプル束縛の要素数が型と一致しません"));
                }
                for (index, (element, field_ty)) in elements.iter().zip(fields).enumerate() {
                    if matches!(
                        element.kind,
                        MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
                    ) {
                        continue;
                    }
                    let field =
                        self.borrow_aggregate_field(AggregateKind::Tuple, value, index, field_ty);
                    self.retain(field);
                    self.bind_local_pattern(id, element, field, field_ty, mutable, scope)?;
                }
                self.release(value);
            }
            _ => return Err(self.error(id, "束縛パターンが未対応です")),
        }
        Ok(())
    }

    fn binding(&self, id: usize, ident: &JsonValue, scope: &Scope) -> Result<Binding, LowerError> {
        let name = identifier(ident).ok_or_else(|| self.error(id, "識別子の名前がありません"))?;
        scope
            .get(name)
            .copied()
            .ok_or_else(|| self.error(id, format!("局所束縛 {name} がありません")))
    }

    fn value(&mut self, ty: ScalarType) -> Value {
        self.function.value(ty)
    }

    fn slot(&mut self, ty: ScalarType) -> Slot {
        let id = self.function.slots.len();
        self.function.slots.push(ty);
        id
    }

    fn new_block(&mut self) -> BlockId {
        self.function.new_block()
    }

    fn push(&mut self, operation: Operation) {
        self.function.blocks[self.block].operations.push(operation);
    }

    fn terminate(&mut self, terminator: Terminator) {
        self.function.blocks[self.block].terminator = Some(terminator);
    }

    fn constant(&mut self, number: i64, ty: ScalarType) -> Value {
        let value = self.value(ty);
        self.push(Operation::Constant(value, number));
        value
    }

    fn load(&mut self, slot: Slot) -> Value {
        let value = self.value(self.function.slots[slot]);
        self.push(Operation::Load(value, slot));
        value
    }

    fn retain(&mut self, value: Value) {
        self.adjust_owner(value, true);
    }

    fn release(&mut self, value: Value) {
        let owner = self
            .borrowed_array_temporaries
            .get(&value)
            .copied()
            .unwrap_or(value);
        self.adjust_owner(owner, false);
    }

    fn adjust_owner(&mut self, value: Value, retain: bool) {
        if let Some(operation) =
            bindings::owner_operation(self.function.values[value], value, retain)
        {
            self.push(operation);
        }
    }
}

fn identifier(value: &JsonValue) -> Option<&str> {
    value.get("name").and_then(JsonValue::as_str)
}
