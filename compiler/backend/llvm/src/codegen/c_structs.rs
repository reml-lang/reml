//! ボックス化した構造体の値を、対象 C ABI の借用領域へ書き出す。

use reml_mir::c_scalar::{
    c_address_nullability, CFunctionPointer, CIntegerType, CObjectPointer, CScalarType,
};
use reml_contracts::target_layout::c_struct::{CStructFieldType, CValueLayout};

use super::*;

mod atomic;
mod held;
pub(super) use atomic::is_memory_order;
pub(crate) use atomic::AtomicOperation;

use crate::type_mapping::{c_address_llvm_type, NULLABLE_C_ADDRESS_LLVM_TYPE};

pub(super) struct CBorrow {
    pub(super) name: String,
    pub(super) owner: String,
    pub(super) cleanup: Vec<LlvmInstr>,
}

pub(super) fn prepare_address(
    arg: MirExprId,
    name: &str,
    layout: CValueLayout,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> RawAddress {
    let value = emit_value_expr(arg, expr_map, ssa);
    prepare_value_address(arg, value, name, layout, expr_map, ssa)
}

pub(super) fn prepare_value_address(
    arg: MirExprId,
    value: EmittedValue,
    name: &str,
    layout: CValueLayout,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> RawAddress {
    // 値で扱う構造体は、C へ貸す間だけ箱に入れる。呼び出し元が先に箱へ入れた場合も、箱はここで解放する。
    let inline = ssa.is_small_struct(name);
    let value = if inline {
        ensure_call_arg_pointer(value, ssa)
    } else {
        value
    };
    let mut instrs = value.instrs;
    let address = storage(&value.operand, &mut instrs, ssa);
    let cleanup = if inline {
        vec![release_inline_arc(value.operand.clone(), ssa)]
    } else {
        release_borrowed_call_temporary(arg, &value.operand, expr_map, ssa)
    };
    RawAddress {
        address,
        instrs,
        size: layout.size.to_string(),
        c_struct: Some(CBorrow {
            name: name.into(),
            owner: value.operand,
            cleanup,
        }),
    }
}

pub(super) fn storage(value: &str, instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) -> String {
    let callee = "@reml_c_struct_storage_v1";
    ssa.register_decl(format!("declare ptr {callee}(ptr)"));
    let address = ssa.new_tmp("c_struct_storage");
    instrs.push(LlvmInstr::Call {
        result: Some(address.clone()),
        ret_ty: "ptr".into(),
        callee: callee.into(),
        args: vec![("ptr".into(), value.into())],
    });
    address
}

pub(super) fn init_fields(
    name: &str,
    value: &str,
    sorted: &[RecordFieldValue],
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let mapping = ssa.type_mapping.clone();
    let (layout, fields) = mapping.c_struct(name).expect("検証済みの構造体");
    let destination = storage(value, instrs, ssa);
    for (field, offset) in fields.iter().zip(&layout.field_offsets) {
        let Some(source) = sorted.iter().find(|source| source.key == field.name) else {
            // MIR の契約を破った成果物は実行ファイルを発行しない。
            ssa.record_recovery_error(
                "backend.mir.c_struct.field_missing",
                &field.name,
                name,
                "C 構造体の初期化フィールドが成果物にありません",
            );
            continue;
        };
        let field_address = ssa.new_tmp("c_struct_field");
        instrs.push(LlvmInstr::Raw(format!(
            "{field_address} = getelementptr inbounds i8, ptr {destination}, i64 {offset}"
        )));
        write_value(&field.ty, &source.operand, &field_address, instrs, ssa);
    }
}

pub(super) fn read_field(
    name: &str,
    field: &str,
    value: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Option<(String, String)> {
    let (layout, fields) = ssa.type_mapping.c_struct(name)?;
    let index = fields
        .iter()
        .position(|candidate| candidate.name == field)?;
    let ty = fields[index].ty.clone();
    if ty.address_nullability().is_some() {
        // フィールドアクセスでは、スナップショットに含まれるアドレスの値を共有する。
        return None;
    }
    let alignment = ssa.type_mapping.c_struct_field_layout(&ty)?.alignment;
    let offset = layout.field_offsets[index];
    let address = storage(value, instrs, ssa);
    let slot = ssa.new_tmp("c_struct_field");
    instrs.push(LlvmInstr::Raw(format!(
        "{slot} = getelementptr inbounds i8, ptr {address}, i64 {offset}"
    )));
    let Some(scalar) = ssa.type_mapping.c_struct_field_scalar(&ty) else {
        let value = read_owned_value(&ty, &slot, std::mem::take(instrs), ssa);
        *instrs = value.instrs;
        return Some((value.operand, value.ty));
    };
    let (result, llvm_type) = load_scalar(scalar, &slot, alignment, instrs, ssa);
    Some((result, llvm_type))
}

pub(super) fn load_scalar(
    scalar: CScalarType,
    address: &str,
    alignment: u64,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> (String, String) {
    let llvm_type = scalar_llvm_type(scalar);
    let result = ssa.new_tmp("c_struct_scalar");
    if scalar == CScalarType::Bool {
        let symbol = "@reml_c_struct_load_bool_v1";
        let pointer = ssa.pointer_type();
        ssa.register_decl(format!("declare zeroext i1 {symbol}({pointer})"));
        instrs.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: "zeroext i1".into(),
            callee: symbol.into(),
            args: vec![(pointer, address.into())],
        });
    } else {
        instrs.push(LlvmInstr::Raw(format!(
            "{result} = load {llvm_type}, ptr {address}, align {alignment}"
        )));
    }
    (result, llvm_type)
}

pub(super) fn scalar_llvm_type(scalar: CScalarType) -> String {
    match scalar {
        CScalarType::Integer(integer) => format!("i{}", integer.bits),
        CScalarType::Float32 => "float".into(),
        CScalarType::Float64 => "double".into(),
        CScalarType::Bool => "i1".into(),
    }
}

fn write_value(
    ty: &CStructFieldType,
    boxed: &str,
    destination: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    match ty {
        CStructFieldType::Pointer { nullable, .. }
        | CStructFieldType::FunctionPointer { nullable, .. } => {
            let alignment = ssa.type_mapping.c_struct_field_layout(ty).unwrap().alignment;
            let value = unbox_pointer(EmittedValue {
                ty: "ptr".into(), operand: boxed.into(), instrs: Vec::new(),
            }, *nullable, ssa);
            instrs.extend(value.instrs);
            instrs.push(LlvmInstr::StoreAligned {
                ty: "ptr".into(), ptr: destination.into(), value: value.operand, align: alignment,
            });
        }
        CStructFieldType::Struct { name } => {
            let layout = ssa
                .type_mapping
                .c_struct(name)
                .expect("検証済みの構造体")
                .0
                .value;
            let source = storage(boxed, instrs, ssa);
            copy_bytes(destination, &source, layout, instrs, ssa);
        }
        CStructFieldType::Array { element, length } => {
            write_array(element, *length, boxed, destination, instrs, ssa);
        }
        CStructFieldType::Scalar { .. } | CStructFieldType::CInteger { .. } => {
            let scalar = ssa.type_mapping.c_struct_field_scalar(ty).expect("検証済みのスカラー型");
            let is_bool = scalar == CScalarType::Bool;
            let llvm_type = if is_bool { "i8".into() } else { scalar_llvm_type(scalar) };
            let layout = ssa
                .type_mapping
                .c_struct_field_layout(ty)
                .expect("検証済みの配置");
            let value = EmittedValue { ty: "ptr".into(), operand: boxed.into(), instrs: Vec::new() };
            let value = if is_bool { ensure_bool_value(value, ssa, "C 構造体の真偽値") } else { value };
            let value = coerce_numeric_scalar(value, &llvm_type, is_bool, ssa, "C 構造体の格納");
            instrs.extend(value.instrs);
            instrs.push(LlvmInstr::StoreAligned {
                ty: llvm_type,
                ptr: destination.into(),
                value: value.operand,
                align: layout.alignment,
            });
        }
    }
}

pub(super) fn copy_bytes(
    destination: &str,
    source: &str,
    layout: CValueLayout,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let CValueLayout { size, alignment } = layout;
    ssa.register_decl("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)".into());
    instrs.push(LlvmInstr::Raw(format!(
        "call void @llvm.memcpy.p0.p0.i64(ptr align {alignment} {destination}, ptr align {alignment} {source}, i64 {size}, i1 false)"
    )));
}

pub(super) fn write_array(
    element: &CStructFieldType,
    length: u64,
    boxed: &str,
    destination: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let id = ssa.module_decls.borrow_mut().next_boundary_id();
    let name = format!("@__reml_c_struct_write_array_{id}");
    let stride = ssa
        .type_mapping
        .c_struct_field_layout(element)
        .expect("検証済みの要素配置")
        .size;
    ssa.register_decl(format!("declare ptr {INTRINSIC_ARRAY_GET}(ptr, i64)"));
    let mut loop_body = vec![
        LlvmInstr::Raw("%index = phi i64 [ 0, %entry ], [ %next, %element ]".into()),
        LlvmInstr::Raw(format!(
            "%item = call ptr {INTRINSIC_ARRAY_GET}(ptr %array, i64 %index)"
        )),
        LlvmInstr::Raw(format!("%offset = mul i64 %index, {stride}")),
        LlvmInstr::Raw("%slot = getelementptr inbounds i8, ptr %destination, i64 %offset".into()),
    ];
    write_value(element, "%item", "%slot", &mut loop_body, ssa);
    loop_body.extend([
        LlvmInstr::Raw("%next = add i64 %index, 1".into()),
        LlvmInstr::Raw(format!("%finished = icmp eq i64 %next, {length}")),
    ]);
    ssa.push_inline_lambda_function(LlvmFunction {
        name: name.clone(),
        params: vec!["ptr %array".into(), "ptr %destination".into()],
        ret: "void".into(),
        attributes: Vec::new(),
        blocks: vec![
            LlvmBlock {
                label: "entry".into(),
                instrs: Vec::new(),
                terminator: LlvmTerminator::Br {
                    target: "element".into(),
                },
            },
            LlvmBlock {
                label: "element".into(),
                instrs: loop_body,
                terminator: LlvmTerminator::BrCond {
                    cond: "%finished".into(),
                    then_bb: "done".into(),
                    else_bb: "element".into(),
                },
            },
            LlvmBlock {
                label: "done".into(),
                instrs: Vec::new(),
                terminator: LlvmTerminator::ExplicitReturn(None),
            },
        ],
    });
    instrs.push(LlvmInstr::Raw(format!(
        "call void {name}(ptr {boxed}, ptr {destination})"
    )));
}

pub(super) fn from_c_bytes(
    name: &str,
    source: &str,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mapping = ssa.type_mapping.clone();
    let (layout, fields) = mapping.c_struct(name).expect("検証済みの構造体");
    let mut values = Vec::with_capacity(fields.len());
    let mut owners = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let address = ssa.new_tmp("c_struct_return_field");
        let offset = layout.field_offsets[index];
        instrs.push(LlvmInstr::Raw(format!(
            "{address} = getelementptr inbounds i8, ptr {source}, i64 {offset}"
        )));
        let operand = read_value(&field.ty, &address, &mut instrs, ssa);
        owners.push(operand.clone());
        values.push(RecordFieldValue {
            key: field.name.clone(),
            operand,
            source_index: index,
        });
    }
    finish_record(values, Some(name), false, instrs, owners, Some(source), ssa)
}

/// 配置からフィールドの値を読む。小さい構造体は箱に入れない。
fn read_owned_value(
    ty: &CStructFieldType,
    source: &str,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if let CStructFieldType::Struct { name } = ty {
        return struct_from_bytes(name, source, instrs, ssa);
    }
    if let Some(nullable) = ty.address_nullability() {
        let alignment = ssa.type_mapping.c_struct_field_layout(ty).unwrap().alignment;
        let value = load_native_address(source, alignment, nullable, ssa);
        instrs.extend(value.instrs);
        return EmittedValue { instrs, ..value };
    }
    EmittedValue {
        ty: "ptr".into(),
        operand: read_value(ty, source, &mut instrs, ssa),
        instrs,
    }
}

fn struct_from_bytes(
    name: &str,
    source: &str,
    instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if ssa.is_small_struct(name) {
        inline_aggregate::load(name, source, instrs, ssa)
    } else {
        from_c_bytes(name, source, instrs, ssa)
    }
}

pub(super) fn read_value(
    ty: &CStructFieldType,
    source: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    match ty {
        CStructFieldType::Pointer { nullable, .. }
        | CStructFieldType::FunctionPointer { nullable, .. } => {
            let alignment = ssa.type_mapping.c_struct_field_layout(ty).unwrap().alignment;
            let value = load_native_address(source, alignment, *nullable, ssa);
            let value = box_pointer(value, *nullable, ssa);
            instrs.extend(value.instrs);
            value.operand
        }
        CStructFieldType::Struct { name } => {
            let result = from_c_bytes(name, source, Vec::new(), ssa);
            instrs.extend(result.instrs);
            result.operand
        }
        CStructFieldType::Array { element, length } => {
            read_array(element, *length, source, instrs, ssa)
        }
        CStructFieldType::Scalar { .. } | CStructFieldType::CInteger { .. } => {
            let scalar = ssa.type_mapping.c_struct_field_scalar(ty).expect("検証済みのスカラー型");
            let layout = ssa
                .type_mapping
                .c_struct_field_layout(ty)
                .expect("検証済みのフィールド");
            let (result, llvm_type) = load_scalar(scalar, source, layout.alignment, instrs, ssa);
            let mut value = EmittedValue {
                ty: llvm_type,
                operand: result,
                instrs: Vec::new(),
            };
            if let CScalarType::Integer(integer) = scalar {
                value =
                    coerce_numeric_scalar(value, "i64", !integer.signed, ssa, "C 構造体の戻り値");
                if !integer.signed {
                    let tag = format!("u{}", integer.bits);
                    value = box_typed_scalar(value, Some(&tag), ssa);
                }
            }
            let value = ensure_record_field_pointer(value, ssa);
            instrs.extend(value.instrs);
            value.operand
        }
    }
}

fn load_native_address(
    source: &str,
    alignment: u64,
    nullable: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = c_address_llvm_type(nullable);
    let operand = ssa.new_tmp("c_address");
    EmittedValue {
        ty: ty.into(),
        instrs: vec![LlvmInstr::Raw(format!(
            "{operand} = load {ty}, ptr {source}, align {alignment}"
        ))],
        operand,
    }
}

/// ランタイムが箱の中の番地どうしを比べるための型タグ。`reml_runtime.h` と揃える。
const REML_TAG_C_ADDRESS: u32 = 28;

// An erased Reml value owns only this cell. The C address is never passed to ARC.
fn box_address(mut value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let layout = ssa.type_mapping.layout_of(&RemlType::Pointer);
    let operand = ssa.new_tmp("c_address_box");
    let size_ty = ssa.type_mapping.target_sized_integer_type();
    ssa.register_decl(format!("declare ptr @mem_alloc({size_ty})"));
    ssa.register_decl("declare void @reml_set_type_tag(ptr, i32)".into());
    value.instrs.extend([
        LlvmInstr::Call {
            result: Some(operand.clone()),
            ret_ty: "ptr".into(),
            callee: "@mem_alloc".into(),
            args: vec![(size_ty, layout.size.to_string())],
        },
        LlvmInstr::StoreAligned {
            ty: "ptr".into(),
            ptr: operand.clone(),
            value: value.operand,
            align: layout.align,
        },
        LlvmInstr::Raw(format!(
            "call void @reml_set_type_tag(ptr {operand}, i32 {REML_TAG_C_ADDRESS})"
        )),
    ]);
    value.ty = "ptr".into();
    value.operand = operand;
    value
}

fn unbox_address(value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let alignment = ssa.type_mapping.layout_of(&RemlType::Pointer).align;
    let loaded = load_native_address(&value.operand, alignment, false, ssa);
    let mut instrs = value.instrs;
    instrs.extend(loaded.instrs);
    EmittedValue { instrs, ..loaded }
}

/// C から受け取った番地を Reml の値にする。番地はそのまま使う。
pub(super) fn from_native(mut value: EmittedValue, nullable: bool) -> EmittedValue {
    value.ty = c_address_llvm_type(nullable).into();
    value
}

/// Reml の値から C へ渡す番地を得る。箱に入っていれば取り出す。
pub(super) fn to_native(value: EmittedValue, nullable: bool, ssa: &mut LlvmBuilder) -> EmittedValue {
    if value.ty == "ptr" {
        unbox_pointer(value, nullable, ssa)
    } else {
        value
    }
}

/// 番地のまま持つ `Option` か。
pub(super) fn is_nullable_address(llvm_ty: &str) -> bool {
    llvm_ty == NULLABLE_C_ADDRESS_LLVM_TYPE
}

/// `Option` の値を、中身のポインタが番地なら番地にそろえる。箱に入れたままの値と `None` を直す。
pub(super) fn normalize_option(
    ty: &str,
    value: EmittedValue,
    owned: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if value.ty != "ptr" || crate::type_mapping::c_address_nullability(ty) != Some(true) {
        return value;
    }
    if value.operand == "null" {
        return from_native(value, true);
    }
    let owner = value.operand.clone();
    let mut value = unbox_pointer(value, true, ssa);
    if owned {
        value.instrs.push(release_inline_arc(owner, ssa));
    }
    value
}

/// 通常の Option と同じ None / Some 表現を使い、C のアドレスは ARC の外に置く。
pub(super) fn box_pointer(value: EmittedValue, nullable: bool, ssa: &mut LlvmBuilder) -> EmittedValue {
    if !nullable {
        return box_address(value, ssa);
    }
    let layout = ssa.type_mapping.layout_of(&RemlType::Pointer);
    let size_ty = ssa.type_mapping.target_sized_integer_type();
    let symbol = "@__reml_box_nullable_c_address";
    ssa.register_decl(format!("declare ptr @mem_alloc({size_ty})"));
    ssa.register_decl("declare void @reml_set_type_tag(ptr, i32)".into());
    ssa.register_decl(format!(
        "define internal ptr {symbol}(ptr %address) alwaysinline {{\n\
         entry:\n  %empty = icmp eq ptr %address, null\n  br i1 %empty, label %none, label %some\n\
         none:\n  ret ptr null\n\
         some:\n  %box = call ptr @mem_alloc({size_ty} {})\n  store ptr %address, ptr %box, align {}\n  call void @reml_set_type_tag(ptr %box, i32 {REML_TAG_C_ADDRESS})\n  ret ptr %box\n}}",
        layout.size, layout.align
    ));
    call_nullable_conversion(value, symbol, "ptr", ssa)
}

pub(super) fn unbox_pointer(value: EmittedValue, nullable: bool, ssa: &mut LlvmBuilder) -> EmittedValue {
    if !nullable {
        return unbox_address(value, ssa);
    }
    let alignment = ssa.type_mapping.layout_of(&RemlType::Pointer).align;
    let symbol = "@__reml_unbox_nullable_c_address";
    ssa.register_decl(format!(
        "define internal ptr {symbol}(ptr %box) alwaysinline {{\n\
         entry:\n  %empty = icmp eq ptr %box, null\n  br i1 %empty, label %none, label %some\n\
         none:\n  ret ptr null\n\
         some:\n  %address = load ptr, ptr %box, align {alignment}\n  ret ptr %address\n}}"
    ));
    call_nullable_conversion(value, symbol, NULLABLE_C_ADDRESS_LLVM_TYPE, ssa)
}

fn call_nullable_conversion(
    mut value: EmittedValue,
    symbol: &str,
    result_ty: &str,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let result = ssa.new_tmp("nullable_c_address");
    value.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: result_ty.into(),
        callee: symbol.into(),
        args: vec![(value.ty, value.operand)],
    });
    value.ty = result_ty.into();
    value.operand = result;
    value
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PointerOperation {
    Null,
    AsConst,
    Cast,
    Offset,
    IsNull,
    Load,
    Store,
    LoadField,
    StoreField,
    Atomic(AtomicOperation),
    NewAtomic,
    Hold,
    ReadHeld,
    TakeHeld,
}

/// C ポインタの先を型引数の型のまま読み書きするか、その幅で移動する操作か。
pub(super) fn accesses_type_parameter(callee: &MirExpr) -> bool {
    const ACCESSES: [StdApiId; 4] = [
        StdApiId::from_canonical_path("std.interop.c.pointer.load_unchecked"),
        StdApiId::from_canonical_path("std.interop.c.pointer.store_unchecked"),
        StdApiId::from_canonical_path("std.interop.c.pointer.offset"),
        StdApiId::from_canonical_path("std.interop.c.pointer.offset_mut"),
    ];
    callee
        .std_api_id
        .is_some_and(|id| ACCESSES.contains(&id) || atomic::OPERATIONS.contains(&id))
        && instantiated_function_type(&callee.ty)
            .and_then(|(params, _)| CObjectPointer::from_type_token(params.first()?))
            .is_some_and(|pointer| pointer.target.starts_with('\''))
        || atomic::is_generic_shared_operation(callee)
}

/// C ポインタの式から番地を得る。式が箱を作った場合はここで解放する。
fn emit_pointer(
    id: MirExprId,
    nullable: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let value = emit_value_expr(id, expr_map, ssa);
    let cleanup = release_borrowed_call_temporary(id, &value.operand, expr_map, ssa);
    let mut address = to_native(value, nullable, ssa);
    address.instrs.extend(cleanup);
    address
}

/// C ポインタどうしの `==` と `!=` を、箱ではなく番地で比べる。`None` は null として扱う。
pub(super) fn emit_address_equality(
    (left, right): (MirExprId, MirExprId),
    unequal: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<(String, Vec<LlvmInstr>)> {
    let nullable = |id| c_address_nullability(&expr_map.get(&id)?.ty);
    let nullable = nullable(left).filter(|value| nullable(right) == Some(*value))?;
    let left = emit_pointer(left, nullable, expr_map, ssa);
    let right = emit_pointer(right, nullable, expr_map, ssa);
    let result = ssa.new_tmp("c_address_equal");
    let mut instrs = left.instrs;
    instrs.extend(right.instrs);
    instrs.push(LlvmInstr::Icmp {
        result: result.clone(),
        pred: if unequal { "ne" } else { "eq" }.into(),
        ty: "ptr".into(),
        lhs: left.operand,
        rhs: right.operand,
    });
    Some((result, instrs))
}

fn emit_offset(
    address_id: MirExprId,
    count_id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let pointer = CObjectPointer::from_type_token(&expr_map.get(&address_id)?.ty)?;
    if pointer.nullable {
        return None;
    }
    let mut address = emit_pointer(address_id, false, expr_map, ssa);
    let layout = pointer_pointee(&pointer.target, ssa)
        .and_then(|ty| ssa.type_mapping.c_struct_field_layout(&ty));
    let Some(layout) = layout else {
        if pointer.target.starts_with('\'') {
            emit_uninstantiated_trap(&mut address.instrs, ssa);
        } else {
            ssa.record_recovery_error(
                "backend.c_pointer.pointee_unsupported",
                "配置の確定した C データ型",
                &pointer.target,
                "C ポインタを参照先の幅で移動できません",
            );
        }
        return Some(address);
    };
    let count = emit_value_expr(count_id, expr_map, ssa);
    let count = coerce_numeric_scalar(count, "i64", false, ssa, "C ポインタの移動量");
    address.instrs.extend(count.instrs);
    let moved = ssa.new_tmp("c_pointer_offset");
    address.instrs.push(LlvmInstr::Raw(format!(
        "{moved} = getelementptr inbounds [{} x i8], ptr {}, i64 {}",
        layout.size, address.operand, count.operand
    )));
    address.operand = moved;
    Some(address)
}

/// 型ごとに複製した関数だけを呼ぶ。複製できない呼び出しは、呼び出し側でビルドを止める。
fn emit_uninstantiated_trap(instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) {
    ssa.register_decl("declare void @llvm.trap()".into());
    instrs.push(LlvmInstr::Raw("call void @llvm.trap()".into()));
}

pub(super) fn emit_pointer_operation(
    operation: PointerOperation,
    args: &[MirExprId],
    result_type_hint: Option<&str>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if ssa.is_wasm_target() {
        ssa.record_recovery_error(
            "backend.c_pointer.target_unsupported",
            "ネイティブ C ABI",
            "WebAssembly",
            "C ポインタとアトミックの操作はネイティブの LLVM AOT を使用します",
        );
        return None;
    }
    if operation == PointerOperation::Null && args.is_empty() {
        return Some(from_native(unit(), true));
    }
    if operation == PointerOperation::Offset {
        let [address, count] = args else { return None };
        return emit_offset(*address, *count, expr_map, ssa);
    }

    if let PointerOperation::Atomic(operation) = operation {
        return atomic::emit(operation, args, expr_map, ssa);
    }

    if operation == PointerOperation::NewAtomic {
        return atomic::new(args, result_type_hint, expr_map, ssa);
    }

    if operation == PointerOperation::Hold {
        return held::hold(args, expr_map, ssa);
    }
    if matches!(
        operation,
        PointerOperation::ReadHeld | PointerOperation::TakeHeld
    ) {
        return held::release(operation == PointerOperation::TakeHeld, args, expr_map, ssa);
    }

    let (id, selector, stored) = match (operation, args) {
        (PointerOperation::StoreField, [id, field, stored]) => (*id, Some(*field), Some(*stored)),
        (PointerOperation::LoadField, [id, field]) => (*id, Some(*field), None),
        (PointerOperation::Store, [id, stored]) => (*id, None, Some(*stored)),
        (
            PointerOperation::AsConst
            | PointerOperation::Cast
            | PointerOperation::IsNull
            | PointerOperation::Load,
            [id],
        ) => (*id, None, None),
        _ => return None,
    };
    let pointer = CObjectPointer::from_type_token(&expr_map.get(&id)?.ty)?;
    if matches!(operation, PointerOperation::AsConst | PointerOperation::Cast) {
        return (!pointer.nullable).then(|| emit_pointer(id, false, expr_map, ssa));
    }
    if operation == PointerOperation::IsNull {
        let value = emit_pointer(id, pointer.nullable, expr_map, ssa);
        let mut instrs = value.instrs;
        let operand = ssa.new_tmp("c_address_is_null");
        instrs.push(LlvmInstr::Icmp {
            result: operand.clone(),
            pred: "eq".into(),
            ty: "ptr".into(),
            lhs: value.operand,
            rhs: "null".into(),
        });
        return Some(EmittedValue {
            ty: "i1".into(),
            operand,
            instrs,
        });
    }
    if pointer.nullable {
        return None;
    }
    let EmittedValue {
        operand: mut address,
        mut instrs,
        ..
    } = emit_pointer(id, false, expr_map, ssa);

    let target = &pointer.target;
    let ty = if let Some(selector) = selector {
        let selected = pointer_field(target, expr_map.get(&selector)?, ssa);
        let Some((ty, offset)) = selected else {
            ssa.record_recovery_error(
                "backend.c_pointer.field_invalid",
                "C 互換構造体のフィールド名リテラル",
                target,
                "C ポインタの読み書きに使うフィールドが MIR にありません",
            );
            return Some(EmittedValue { instrs, ..unit() });
        };
        if stored.is_none()
            && !result_type_hint.is_some_and(|ty_hint| ty.matches_source_token(ty_hint))
        {
            ssa.record_recovery_error(
                "backend.c_pointer.field_type_mismatch",
                "フィールドの宣言と一致する戻り値型",
                result_type_hint.unwrap_or("unknown"),
                "C ポインタから読み出すフィールドと MIR の型が一致しません",
            );
            return Some(EmittedValue { instrs, ..unit() });
        }
        let address_of_field = ssa.new_tmp("c_pointer_field");
        instrs.push(LlvmInstr::Raw(format!(
            "{address_of_field} = getelementptr inbounds i8, ptr {address}, i64 {offset}"
        )));
        address = address_of_field;
        Some(ty)
    } else {
        pointer_pointee(target, ssa)
    };
    if ty.is_none() && target.starts_with('\'') {
        emit_uninstantiated_trap(&mut instrs, ssa);
        return Some(EmittedValue { instrs, ..unit() });
    }
    let Some((ty, layout)) = ty.and_then(|ty| {
        let layout = ssa.type_mapping.c_struct_field_layout(&ty)?;
        Some((ty, layout))
    }) else {
        ssa.record_recovery_error(
            "backend.c_pointer.pointee_unsupported",
            "配置の確定した C データ型",
            target,
            "C ポインタの参照先を読み書きできません",
        );
        return Some(EmittedValue { instrs, ..unit() });
    };
    if let Some(stored) = stored {
        if !pointer.mutable || !ty.matches_source_token(&expr_map.get(&stored)?.ty) {
            ssa.record_recovery_error(
                "backend.c_pointer.store_type_mismatch",
                "書き込み可能な C ポインタと同じ型の値",
                target,
                "C ポインタの格納命令と MIR の型が一致しません",
            );
            return Some(EmittedValue { instrs, ..unit() });
        }
        let value = emit_value_expr(stored, expr_map, ssa);
        let cleanup = release_borrowed_call_temporary(stored, &value.operand, expr_map, ssa);
        if let Some(scalar) = ssa.type_mapping.c_struct_field_scalar(&ty) {
            let llvm_ty = if scalar == CScalarType::Bool {
                "i8".into()
            } else {
                scalar_llvm_type(scalar)
            };
            let value = coerce_numeric_scalar(
                value,
                &llvm_ty,
                scalar == CScalarType::Bool,
                ssa,
                "C ポインタの格納",
            );
            instrs.extend(value.instrs);
            instrs.push(LlvmInstr::StoreAligned {
                ty: llvm_ty,
                ptr: address,
                value: value.operand,
                align: layout.alignment,
            });
        } else if value.ty != ssa.pointer_type() {
            instrs.extend(value.instrs);
            instrs.push(LlvmInstr::StoreAligned {
                ty: value.ty,
                ptr: address,
                value: value.operand,
                align: layout.alignment,
            });
        } else {
            instrs.extend(value.instrs);
            write_value(&ty, &value.operand, &address, &mut instrs, ssa);
        }
        instrs.extend(cleanup);
        return Some(EmittedValue { instrs, ..unit() });
    }
    if let Some(scalar) = ssa.type_mapping.c_struct_field_scalar(&ty) {
        let (operand, ty) = load_scalar(scalar, &address, layout.alignment, &mut instrs, ssa);
        return Some(EmittedValue {
            ty,
            operand,
            instrs,
        });
    }
    Some(read_owned_value(&ty, &address, instrs, ssa))
}

fn pointer_field(
    structure: &str,
    selector: &MirExpr,
    ssa: &LlvmBuilder,
) -> Option<(CStructFieldType, u64)> {
    let MirExprKind::Literal { summary } = &selector.kind else {
        return None;
    };
    let LiteralSummary::String(name) = parse_literal_summary(summary) else {
        return None;
    };
    let (layout, fields) = ssa.type_mapping.c_struct(structure)?;
    let (field, offset) = fields
        .iter()
        .zip(&layout.field_offsets)
        .find(|(field, _)| field.name == name)?;
    (!matches!(field.ty, CStructFieldType::Array { .. })).then(|| (field.ty.clone(), *offset))
}

fn pointer_pointee(target: &str, ssa: &LlvmBuilder) -> Option<CStructFieldType> {
    if let Some(scalar) = CScalarType::from_type_token(target) {
        return Some(CStructFieldType::Scalar { scalar });
    }
    if let Some(integer) = CIntegerType::from_mir_token(target) {
        return Some(CStructFieldType::CInteger { integer });
    }
    if let Some(pointer) = CObjectPointer::from_type_token(target) {
        return Some(CStructFieldType::Pointer {
            target: pointer.target,
            mutable: pointer.mutable,
            nullable: pointer.nullable,
        });
    }
    if let Some((_, nullable)) = CFunctionPointer::from_address_type_token(target) {
        let signature = target
            .strip_prefix("Option<")
            .and_then(|inner| inner.strip_suffix('>'))
            .unwrap_or(target);
        return Some(CStructFieldType::FunctionPointer {
            signature: signature.into(),
            nullable,
        });
    }
    ssa.type_mapping
        .c_struct(target)
        .map(|_| CStructFieldType::Struct {
            name: target.into(),
        })
}

fn unit() -> EmittedValue {
    EmittedValue {
        ty: "ptr".into(),
        operand: "null".into(),
        instrs: Vec::new(),
    }
}

fn read_array(
    element: &CStructFieldType,
    length: u64,
    source: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let id = ssa.module_decls.borrow_mut().next_boundary_id();
    let name = format!("@__reml_c_struct_read_array_{id}");
    let stride = ssa
        .type_mapping
        .c_struct_field_layout(element)
        .expect("検証済みの要素配置")
        .size;
    let mut loop_body = vec![
        LlvmInstr::Raw("%index = phi i64 [ 0, %entry ], [ %next, %element ]".into()),
        LlvmInstr::Raw(format!("%offset = mul i64 %index, {stride}")),
        LlvmInstr::Raw("%slot = getelementptr inbounds i8, ptr %source, i64 %offset".into()),
    ];
    let item = read_value(element, "%slot", &mut loop_body, ssa);
    loop_body.extend([
        LlvmInstr::Raw("%destination = getelementptr inbounds ptr, ptr %items, i64 %index".into()),
        LlvmInstr::Raw(format!("store ptr {item}, ptr %destination")),
        LlvmInstr::Raw("%next = add i64 %index, 1".into()),
        LlvmInstr::Raw(format!("%finished = icmp eq i64 %next, {length}")),
    ]);
    let allocate = "@reml_c_struct_array_new_v1";
    ssa.register_decl(format!("declare ptr {allocate}(i64)"));
    ssa.push_inline_lambda_function(LlvmFunction {
        name: name.clone(),
        params: vec!["ptr %source".into()],
        ret: "ptr".into(),
        attributes: Vec::new(),
        blocks: vec![
            LlvmBlock {
                label: "entry".into(),
                instrs: vec![
                    LlvmInstr::Raw(format!("%array = call ptr {allocate}(i64 {length})")),
                    LlvmInstr::Raw("%items_address = getelementptr inbounds { i64, ptr }, ptr %array, i32 0, i32 1".into()),
                    LlvmInstr::Raw("%items = load ptr, ptr %items_address".into()),
                ],
                terminator: LlvmTerminator::Br { target: "element".into() },
            },
            LlvmBlock {
                label: "element".into(),
                instrs: loop_body,
                terminator: LlvmTerminator::BrCond { cond: "%finished".into(), then_bb: "done".into(), else_bb: "element".into() },
            },
            LlvmBlock {
                label: "done".into(),
                instrs: Vec::new(),
                terminator: LlvmTerminator::Ret(Some("ptr %array".into())),
            },
        ],
    });
    let result = ssa.new_tmp("c_struct_array");
    instrs.push(LlvmInstr::Raw(format!(
        "{result} = call ptr {name}(ptr {source})"
    )));
    result
}

pub(super) fn call_by_value(
    call: &crate::integration::aggregate_ffi::AggregateCall,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    use crate::integration::aggregate_ffi::AggregateValue;

    let invalid_struct = call.params.iter().chain(&call.result).any(|value| {
        matches!(value, AggregateValue::Struct(name) if ssa.type_mapping.c_struct(name).is_none())
    });
    if invalid_struct || call.params.len() != args.len() {
        ssa.record_recovery_error(
            "backend.mir.extern.struct_by_value_invalid",
            "C ABI の構造体と引数の一致",
            &call.symbol,
            "構造体の値渡し・値返しの契約と MIR が一致しません",
        );
        return EmittedValue {
            ty: "ptr".into(),
            operand: "null".into(),
            instrs: Vec::new(),
        };
    }
    let mut instrs = Vec::new();
    let mut arguments = Vec::new();
    let mut cleanup = Vec::new();
    let result = call.result.as_ref().map(|value| {
        let definition = match value {
            AggregateValue::Scalar(scalar) => scalar_llvm_type(*scalar),
            AggregateValue::Address(_) | AggregateValue::FunctionPointer { .. } => "ptr".into(),
            AggregateValue::Struct(name) => {
                let layout = ssa
                    .type_mapping
                    .c_struct(name)
                    .expect("検証済みの戻り値")
                    .0
                    .value;
                format!("[{} x i8], align {}", layout.size, layout.alignment)
            }
        };
        let address = ssa.new_tmp("c_value_return");
        instrs.push(LlvmInstr::Raw(format!("{address} = alloca {definition}")));
        arguments.push(("ptr".into(), address.clone()));
        address
    });

    for (id, contract) in args.iter().zip(&call.params) {
        let value = emit_value_expr(*id, expr_map, ssa);
        cleanup.extend(release_borrowed_call_temporary(
            *id,
            &value.operand,
            expr_map,
            ssa,
        ));
        let pointer = match contract {
            AggregateValue::Scalar(scalar) => {
                let ty = scalar_llvm_type(*scalar);
                let value =
                    coerce_emitted_value_to_llvm_type(value, &ty, None, ssa, "C 境界のスカラー引数");
                let pointer = ssa.new_tmp("c_value_argument");
                instrs.extend(value.instrs);
                instrs.extend([
                    LlvmInstr::Alloca {
                        result: pointer.clone(),
                        ty: ty.clone(),
                    },
                    LlvmInstr::Store {
                        ty,
                        ptr: pointer.clone(),
                        value: value.operand,
                    },
                ]);
                pointer
            }
            AggregateValue::Address(CObjectPointer { nullable, .. })
            | AggregateValue::FunctionPointer { nullable } => {
                let value = to_native(value, *nullable, ssa);
                let pointer = ssa.new_tmp("c_value_address_argument");
                instrs.extend(value.instrs);
                instrs.extend([
                    LlvmInstr::Alloca { result: pointer.clone(), ty: "ptr".into() },
                    LlvmInstr::Store { ty: "ptr".into(), ptr: pointer.clone(), value: value.operand },
                ]);
                pointer
            }
            AggregateValue::Struct(name) => {
                if value.ty != ssa.pointer_type() {
                    let bytes = inline_aggregate::store(name, value, ssa);
                    instrs.extend(bytes.instrs);
                    bytes.operand
                } else {
                    instrs.extend(value.instrs);
                    storage(&value.operand, &mut instrs, ssa)
                }
            }
        };
        arguments.push(("ptr".into(), pointer));
    }

    super::extern_declarations::reference(ssa, &call.symbol);
    let shim = call.bridge_symbol();
    register_direct_call_decl(ssa, &shim, "void", &arguments);
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: format!("@{shim}"),
        args: arguments,
    });
    instrs.extend(cleanup);

    match call.result.as_ref().zip(result.as_deref()) {
        Some((AggregateValue::Struct(name), address)) => {
            struct_from_bytes(name, address, instrs, ssa)
        }
        Some((AggregateValue::Address(pointer), address)) => {
            let alignment = ssa.type_mapping.layout_of(&RemlType::Pointer).align;
            let value = load_native_address(address, alignment, pointer.nullable, ssa);
            instrs.extend(value.instrs);
            EmittedValue { instrs, ..value }
        }
        Some((AggregateValue::FunctionPointer { nullable }, address)) => {
            let alignment = ssa.type_mapping.layout_of(&RemlType::Pointer).align;
            let value = load_native_address(address, alignment, *nullable, ssa);
            instrs.extend(value.instrs);
            if !nullable {
                let symbol = "@reml_extern_function_pointer_check_v1";
                ssa.register_decl(format!("declare void {symbol}(ptr)"));
                instrs.push(LlvmInstr::Call {
                    result: None,
                    ret_ty: "void".into(),
                    callee: symbol.into(),
                    args: vec![("ptr".into(), value.operand.clone())],
                });
                if ssa.record_panic_checkpoint {
                    ssa.panic_checkpoint = Some(instrs.len());
                }
            }
            EmittedValue { instrs, ..value }
        }
        Some((AggregateValue::Scalar(scalar), address)) => {
            let ty = scalar_llvm_type(*scalar);
            let operand = ssa.new_tmp("c_value_result");
            instrs.push(LlvmInstr::Load {
                result: operand.clone(),
                ty: ty.clone(),
                ptr: address.into(),
            });
            EmittedValue {
                ty,
                operand,
                instrs,
            }
        }
        None => EmittedValue {
            ty: "ptr".into(),
            operand: "null".into(),
            instrs,
        },
    }
}

pub(super) fn description(name: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    let layout = ssa.type_mapping.c_struct_description(name)?;
    let mut owners = Vec::with_capacity(layout.fields.len());
    let mut fields = Vec::with_capacity(layout.fields.len());
    for field in layout.fields {
        let name = emit_string_literal_value(&field.name, ssa);
        let ty = emit_string_literal_value(&field.ty, ssa);
        let value = layout_record(
            [
                ("name", name),
                ("offset", layout_number(field.offset)),
                ("ty", ty),
            ],
            ssa,
        );
        owners.push(value.operand.clone());
        fields.push((value, None));
    }
    let mut fields = emit_boxed_sequence_from_args(fields, INTRINSIC_LIST_FROM_VALUES, ssa);
    for owner in owners {
        fields.instrs.push(release_inline_arc(owner, ssa));
    }
    let name = emit_string_literal_value(&layout.name, ssa);
    Some(layout_record(
        [
            ("align", layout_number(layout.alignment)),
            ("fields", fields),
            ("name", name),
            ("size", layout_number(layout.size)),
        ],
        ssa,
    ))
}

fn layout_number(value: u64) -> EmittedValue {
    EmittedValue {
        ty: "i64".into(),
        operand: value.to_string(),
        instrs: Vec::new(),
    }
}

fn layout_record<const N: usize>(
    fields: [(&str, EmittedValue); N],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut evaluated = Vec::with_capacity(N);
    let mut temporary = Vec::with_capacity(N);
    let mut instrs = Vec::new();
    for (index, (key, value)) in fields.into_iter().enumerate() {
        let value = ensure_record_field_pointer(value, ssa);
        instrs.extend(value.instrs);
        temporary.push(value.operand.clone());
        evaluated.push(RecordFieldValue {
            key: key.into(),
            operand: value.operand,
            source_index: index,
        });
    }
    finish_record(evaluated, None, false, instrs, temporary, None, ssa)
}

pub(super) fn validate_description(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let [layout_id, observed_id] = args else {
        return None;
    };
    let layout = emit_value_expr(*layout_id, expr_map, ssa);
    let observed = emit_value_expr(*observed_id, expr_map, ssa);
    let mut instrs = layout.instrs;
    instrs.extend(observed.instrs);
    let callee = "reml_c_struct_validate_layout_v1";
    let args = vec![
        ("ptr".into(), layout.operand.clone()),
        ("ptr".into(), observed.operand.clone()),
    ];
    register_direct_call_decl(ssa, callee, "ptr", &args);
    let result = ssa.new_tmp("c_struct_layout_result");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "ptr".into(),
        callee: format!("@{callee}"),
        args,
    });
    instrs.extend(release_borrowed_call_temporary(
        *layout_id,
        &layout.operand,
        expr_map,
        ssa,
    ));
    instrs.extend(release_borrowed_call_temporary(
        *observed_id,
        &observed.operand,
        expr_map,
        ssa,
    ));
    Some(EmittedValue {
        ty: "ptr".into(),
        operand: result,
        instrs,
    })
}
