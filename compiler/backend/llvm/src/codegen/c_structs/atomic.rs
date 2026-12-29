//! C ポインタの先と `Atomic<T>` を、LLVM のアトミック命令で読み書きする。

use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AtomicOperation {
    Load,
    Store,
    /// `atomicrmw` の操作名。
    Update(&'static str),
    CompareExchange,
}

pub(super) const OPERATIONS: [StdApiId; 9] = [
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_load"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_store"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_exchange"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_compare_exchange"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_add"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_sub"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_and"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_or"),
    StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_xor"),
];

const NEW_SHARED: StdApiId = StdApiId::from_canonical_path("std.concurrency.atomic.new");
const SHARED_OPERATIONS: [StdApiId; 6] = [
    StdApiId::from_canonical_path("std.concurrency.atomic.load"),
    StdApiId::from_canonical_path("std.concurrency.atomic.store"),
    StdApiId::from_canonical_path("std.concurrency.atomic.exchange"),
    StdApiId::from_canonical_path("std.concurrency.atomic.compare_exchange"),
    StdApiId::from_canonical_path("std.concurrency.atomic.fetch_add"),
    StdApiId::from_canonical_path("std.concurrency.atomic.fetch_sub"),
];

/// `Atomic<T>` は、値を1つ入れた8バイトの箱で表す。箱の番地をそのまま命令に渡す。
const REML_TAG_ATOMIC: u32 = 29;
const SHARED_SIZE: u32 = 8;

/// `Atomic<T>` の `T`。
fn shared_target(token: &str) -> Option<&str> {
    let (name, target) = token.trim().strip_suffix('>')?.split_once('<')?;
    (name.rsplit(['.', ':']).next() == Some("Atomic")).then(|| target.trim())
}

/// `Atomic<T>` を型引数のまま扱う操作か。値の幅を決めるために、関数を型ごとに複製する。
pub(super) fn is_generic_shared_operation(callee: &MirExpr) -> bool {
    let Some(id) = callee.std_api_id else {
        return false;
    };
    let is_new = id == NEW_SHARED;
    (is_new || SHARED_OPERATIONS.contains(&id))
        && instantiated_function_type(&callee.ty).is_some_and(|(params, result)| {
            let shared = if is_new {
                Some(result)
            } else {
                params.first().map(String::as_str)
            };
            shared
                .and_then(shared_target)
                .is_some_and(|target| target.starts_with('\''))
        })
}

/// アトミック操作の順序を表す引数か。命令の一部になるので、値としては評価しない。
pub(in crate::codegen) fn is_memory_order(
    callee: MirExprId,
    arg: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> bool {
    expr_map
        .get(&callee)
        .and_then(|callee| callee.std_api_id)
        .is_some_and(|id| OPERATIONS.contains(&id) || SHARED_OPERATIONS.contains(&id))
        && ordering(arg, expr_map).is_some()
}

/// 命令が扱う値の形。
enum Shape {
    Integer(String),
    Bool,
    Address { nullable: bool },
}

impl Shape {
    fn of(ty: &CStructFieldType, ssa: &LlvmBuilder) -> Option<Self> {
        if let Some(nullable) = ty.address_nullability() {
            return Some(Self::Address { nullable });
        }
        match ssa.type_mapping.c_struct_field_scalar(ty)? {
            CScalarType::Bool => Some(Self::Bool),
            scalar @ CScalarType::Integer(_) => Some(Self::Integer(scalar_llvm_type(scalar))),
            _ => None,
        }
    }

    fn llvm_type(&self) -> &str {
        match self {
            Self::Integer(ty) => ty,
            Self::Bool => "i8",
            Self::Address { .. } => "ptr",
        }
    }

    /// 引数を評価し、命令に渡す形にする。
    fn operand(
        &self,
        id: MirExprId,
        instrs: &mut Vec<LlvmInstr>,
        expr_map: &HashMap<MirExprId, &MirExpr>,
        ssa: &mut LlvmBuilder,
    ) -> String {
        let value = match self {
            Self::Address { nullable } => emit_pointer(id, *nullable, expr_map, ssa),
            Self::Integer(_) | Self::Bool => {
                let value = emit_value_expr(id, expr_map, ssa);
                let cleanup = release_borrowed_call_temporary(id, &value.operand, expr_map, ssa);
                let unsigned = matches!(self, Self::Bool);
                let mut value = coerce_numeric_scalar(
                    value,
                    self.llvm_type(),
                    unsigned,
                    ssa,
                    "アトミック操作の値",
                );
                value.instrs.extend(cleanup);
                value
            }
        };
        instrs.extend(value.instrs);
        value.operand
    }

    /// 命令の結果を Reml の値にする。
    fn result(
        &self,
        operand: String,
        mut instrs: Vec<LlvmInstr>,
        ssa: &mut LlvmBuilder,
    ) -> EmittedValue {
        match self {
            Self::Integer(ty) => EmittedValue {
                ty: ty.clone(),
                operand,
                instrs,
            },
            Self::Bool => {
                let result = ssa.new_tmp("atomic_bool");
                instrs.push(LlvmInstr::Icmp {
                    result: result.clone(),
                    pred: "ne".into(),
                    ty: "i8".into(),
                    lhs: operand,
                    rhs: "0".into(),
                });
                EmittedValue {
                    ty: "i1".into(),
                    operand: result,
                    instrs,
                }
            }
            Self::Address { nullable } => from_native(
                EmittedValue {
                    ty: "ptr".into(),
                    operand,
                    instrs,
                },
                *nullable,
            ),
        }
    }
}

/// 順序の名前を LLVM の順序にする。型検査が名前だけを受け付けている。
fn ordering(id: MirExprId, expr_map: &HashMap<MirExprId, &MirExpr>) -> Option<&'static str> {
    let MirExprKind::Identifier { summary } = &expr_map.get(&id)?.kind else {
        return None;
    };
    match extract_local_name_from_summary(summary)?.strip_prefix("MemoryOrder::")? {
        "Relaxed" => Some("monotonic"),
        "Acquire" => Some("acquire"),
        "Release" => Some("release"),
        "AcqRel" => Some("acq_rel"),
        "SeqCst" => Some("seq_cst"),
        _ => None,
    }
}

/// 値の形と、命令に付ける整列。値の大きさに揃った番地だけを受け付ける。
/// 32ビットの対象でも、8バイトの値は8バイトに揃える。
fn value_shape(
    pointee: Option<CStructFieldType>,
    target: &str,
    ssa: &mut LlvmBuilder,
) -> Option<(Shape, u64)> {
    let shape = pointee.and_then(|ty| {
        let layout = ssa.type_mapping.c_struct_field_layout(&ty)?;
        Some((Shape::of(&ty, ssa)?, layout.size))
    });
    if shape.is_none() {
        ssa.record_recovery_error(
            "backend.c_pointer.atomic_unsupported",
            "整数、`bool`、C ポインタ、関数ポインタ",
            target,
            "この型の値をアトミックに読み書きできません",
        );
    }
    shape
}

/// 値を入れた箱を作る。まだ誰とも共有していないので、最初の書き込みは普通の命令でよい。
pub(super) fn new(
    args: &[MirExprId],
    result_type: Option<&str>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let [value] = args else { return None };
    let target = match result_type.and_then(shared_target) {
        Some(target) => target.to_owned(),
        None => expr_map.get(value)?.ty.clone(),
    };
    let pointee = pointer_pointee(&target, ssa);
    let mut instrs = Vec::new();
    if pointee.is_none() && target.starts_with('\'') {
        emit_uninstantiated_trap(&mut instrs, ssa);
        return Some(EmittedValue {
            ty: "ptr".into(),
            operand: "null".into(),
            instrs,
        });
    }
    let (shape, align) = value_shape(pointee, &target, ssa)?;
    let value = shape.operand(*value, &mut instrs, expr_map, ssa);
    let size_ty = ssa.type_mapping.target_sized_integer_type();
    ssa.register_decl(format!("declare ptr @mem_alloc({size_ty})"));
    ssa.register_decl("declare void @reml_set_type_tag(ptr, i32)".into());
    let shared = ssa.new_tmp("shared_atomic");
    instrs.push(LlvmInstr::Call {
        result: Some(shared.clone()),
        ret_ty: "ptr".into(),
        callee: "@mem_alloc".into(),
        args: vec![(size_ty, SHARED_SIZE.to_string())],
    });
    instrs.extend([
        LlvmInstr::Raw(format!(
            "store {} {value}, ptr {shared}, align {align}",
            shape.llvm_type()
        )),
        LlvmInstr::Raw(format!(
            "call void @reml_set_type_tag(ptr {shared}, i32 {REML_TAG_ATOMIC})"
        )),
    ]);
    Some(EmittedValue {
        ty: "ptr".into(),
        operand: shared,
        instrs,
    })
}

pub(super) fn emit(
    operation: AtomicOperation,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (address, values, orders) = match (operation, args) {
        (AtomicOperation::Load, [address, order]) => {
            (*address, &[][..], std::slice::from_ref(order))
        }
        (AtomicOperation::Store | AtomicOperation::Update(_), [address, _, order]) => {
            (*address, &args[1..2], std::slice::from_ref(order))
        }
        (AtomicOperation::CompareExchange, [address, _, _, _, _]) => {
            (*address, &args[1..3], &args[3..5])
        }
        _ => return None,
    };
    let token = &expr_map.get(&address)?.ty;
    let shared = shared_target(token);
    let target = match shared {
        Some(target) => target.to_owned(),
        None => {
            let pointer = CObjectPointer::from_type_token(token)?;
            if pointer.nullable || operation != AtomicOperation::Load && !pointer.mutable {
                return None;
            }
            pointer.target
        }
    };
    let Some(orders) = orders
        .iter()
        .map(|id| ordering(*id, expr_map))
        .collect::<Option<Vec<_>>>()
    else {
        ssa.record_recovery_error(
            "backend.c_pointer.memory_order_unresolved",
            "`MemoryOrder` の名前",
            &target,
            "アトミック操作の順序がコンパイル時に決まっていません",
        );
        return Some(unit());
    };
    // 式の途中で作った `Atomic<T>` は、命令が終わるまで残す。
    let (mut value, cleanup) = if shared.is_some() {
        let value = emit_value_expr(address, expr_map, ssa);
        let cleanup = release_borrowed_call_temporary(address, &value.operand, expr_map, ssa);
        (value, cleanup)
    } else {
        (emit_pointer(address, false, expr_map, ssa), Vec::new())
    };
    let pointee = pointer_pointee(&target, ssa);
    if pointee.is_none() && target.starts_with('\'') {
        emit_uninstantiated_trap(&mut value.instrs, ssa);
        return Some(EmittedValue {
            instrs: value.instrs,
            ..unit()
        });
    }
    let Some((shape, align)) = value_shape(pointee, &target, ssa) else {
        return Some(EmittedValue {
            instrs: value.instrs,
            ..unit()
        });
    };
    let EmittedValue {
        operand: address,
        mut instrs,
        ..
    } = value;
    let values = values
        .iter()
        .map(|id| shape.operand(*id, &mut instrs, expr_map, ssa))
        .collect::<Vec<_>>();
    let ty = shape.llvm_type();
    let result = ssa.new_tmp("atomic");
    match operation {
        AtomicOperation::Load => instrs.push(LlvmInstr::Raw(format!(
            "{result} = load atomic {ty}, ptr {address} {}, align {align}",
            orders[0]
        ))),
        AtomicOperation::Store => {
            instrs.push(LlvmInstr::Raw(format!(
                "store atomic {ty} {}, ptr {address} {}, align {align}",
                values[0], orders[0]
            )));
            instrs.extend(cleanup);
            return Some(EmittedValue { instrs, ..unit() });
        }
        AtomicOperation::Update(update) => instrs.push(LlvmInstr::Raw(format!(
            "{result} = atomicrmw {update} ptr {address}, {ty} {} {}, align {align}",
            values[0], orders[0]
        ))),
        AtomicOperation::CompareExchange => {
            let pair = ssa.new_tmp("atomic_pair");
            instrs.extend([
                LlvmInstr::Raw(format!(
                    "{pair} = cmpxchg ptr {address}, {ty} {}, {ty} {} {} {}, align {align}",
                    values[0], values[1], orders[0], orders[1]
                )),
                LlvmInstr::Raw(format!("{result} = extractvalue {{ {ty}, i1 }} {pair}, 0")),
            ]);
        }
    }
    instrs.extend(cleanup);
    Some(shape.result(result, instrs, ssa))
}
