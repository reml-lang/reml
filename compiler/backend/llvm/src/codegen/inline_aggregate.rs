//! 箱に入れずに LLVM の値として扱う集約値。数値の固定長配列と、小さい `struct`。
//! `struct` のフィールドには、数値の配列（配列の配列を含む）も置ける。
//!
//! 型変数、クロージャ、コレクション、C の境界では箱に入れる。値の表現は `EmittedValue::ty` で決まり、
//! 変換はこのモジュールに集める。

use super::*;
use crate::type_mapping::{
    c_address_llvm_type, c_address_nullability, struct_llvm_type as struct_type,
};
use reml_analysis_model::fixed_integer_semantics::FixedScalarArrayType;
use reml_contracts::target_layout::c_struct::CStructFieldType;
use reml_mir::c_scalar::CScalarType;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum InlineAggregate {
    Array(FixedScalarArrayType),
    Struct(String),
    /// `CPtr` か `CMutPtr` の番地。`Option` に包んだ型では null を許す。
    Address {
        nullable: bool,
    },
}

/// 値か共有参照の型名から、箱に入れない `struct` の名前を得る。
pub(super) fn struct_name<'a>(ty: &'a str, mapping: &TypeMappingContext) -> Option<&'a str> {
    mapping.small_struct(ty)
}

pub(super) fn from_type_token(ty: &str, mapping: &TypeMappingContext) -> Option<InlineAggregate> {
    fixed_array::owned_shape(ty)
        .map(InlineAggregate::Array)
        .or_else(|| struct_name(ty, mapping).map(|name| InlineAggregate::Struct(name.into())))
        .or_else(|| c_address_nullability(ty).map(|nullable| InlineAggregate::Address { nullable }))
}

pub(super) fn from_llvm_type(ty: &str, mapping: &TypeMappingContext) -> Option<InlineAggregate> {
    if let Some(nullable) = [false, true]
        .into_iter()
        .find(|nullable| ty == c_address_llvm_type(*nullable))
    {
        return Some(InlineAggregate::Address { nullable });
    }
    fixed_array::llvm_shape(ty)
        .map(InlineAggregate::Array)
        .or_else(|| {
            ty.starts_with("%reml.struct.").then_some(())?;
            mapping
                .c_struct_names()
                .find(|name| struct_type(name) == ty && mapping.small_struct(name).is_some())
                .map(|name| InlineAggregate::Struct(name.into()))
        })
}

/// 値に合う集約型を選ぶ。LLVM の型は整数の符号を持たないため、分かるときは元の型名を使う。
pub(super) fn of_value(
    value: &EmittedValue,
    source_ty: Option<&str>,
    mapping: &TypeMappingContext,
) -> Option<InlineAggregate> {
    source_ty
        .and_then(|ty| from_type_token(ty, mapping))
        .filter(|aggregate| aggregate.llvm_type() == value.ty)
        .or_else(|| from_llvm_type(&value.ty, mapping))
}

fn field_type(ty: &CStructFieldType, mapping: &TypeMappingContext) -> String {
    match ty {
        CStructFieldType::Struct { name } => struct_type(name),
        CStructFieldType::Array { element, length } => {
            format!("[{length} x {}]", field_type(element, mapping))
        }
        ty => c_structs::scalar_llvm_type(
            mapping
                .c_struct_field_scalar(ty)
                .expect("検証済みのスカラー型"),
        ),
    }
}

/// 値のまま扱う `struct` の LLVM の型定義。
pub(super) fn type_definitions(mapping: &TypeMappingContext) -> Vec<String> {
    mapping
        .c_struct_names()
        .filter(|name| mapping.small_struct(name).is_some())
        .map(|name| {
            let (_, fields) = mapping.c_struct(name).expect("確認済みの構造体");
            let fields = fields
                .iter()
                .map(|field| field_type(&field.ty, mapping))
                .collect::<Vec<_>>();
            format!("{} = type {{ {} }}", struct_type(name), fields.join(", "))
        })
        .collect()
}

impl InlineAggregate {
    pub(super) fn llvm_type(&self) -> String {
        match self {
            Self::Array(shape) => fixed_array::llvm_type(*shape),
            Self::Struct(name) => struct_type(name),
            Self::Address { nullable } => c_address_llvm_type(*nullable).into(),
        }
    }

    pub(super) fn box_value(&self, value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
        let name = match self {
            Self::Array(shape) => return fixed_array::box_value(value, *shape, ssa),
            Self::Address { nullable } => return c_structs::box_pointer(value, *nullable, ssa),
            Self::Struct(name) => name,
        };
        let bytes = store(name, value, ssa);
        c_structs::from_c_bytes(name, &bytes.operand, bytes.instrs, ssa)
    }

    /// 箱の中身を値にする。箱の所有権は変えない。
    pub(super) fn unbox_value(&self, value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
        let name = match self {
            Self::Array(shape) => return fixed_array::unbox_value(value, *shape, ssa),
            Self::Address { nullable } => return c_structs::unbox_pointer(value, *nullable, ssa),
            Self::Struct(name) => name,
        };
        let mut instrs = value.instrs;
        let address = c_structs::storage(&value.operand, &mut instrs, ssa);
        load(name, &address, instrs, ssa)
    }
}

/// `struct` の値を、C と同じ配置のスタック領域へ置く。
pub(super) fn store(name: &str, value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let ty = struct_type(name);
    let mut instrs = value.instrs;
    let slot = ssa.new_tmp("struct_bytes");
    instrs.push(ssa.scoped_stack_slot(slot.clone(), ty.clone()));
    instrs.push(LlvmInstr::Store {
        ty,
        ptr: slot.clone(),
        value: value.operand,
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: slot,
        instrs,
    }
}

/// C と同じ配置の領域から `struct` の値を読む。
pub(super) fn load(
    name: &str,
    address: &str,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mapping = ssa.type_mapping.clone();
    let (layout, fields) = mapping.c_struct(name).expect("確認済みの構造体");
    let ty = struct_type(name);
    let mut operand = "undef".to_string();
    for (index, field) in fields.iter().enumerate() {
        let slot = ssa.new_tmp("struct_field_addr");
        instrs.push(LlvmInstr::Raw(format!(
            "{slot} = getelementptr inbounds i8, ptr {address}, i64 {}",
            layout.field_offsets[index]
        )));
        let (value, field_ty) = match &field.ty {
            CStructFieldType::Struct { name } => {
                let nested = load(name, &slot, std::mem::take(&mut instrs), ssa);
                instrs = nested.instrs;
                (nested.operand, nested.ty)
            }
            CStructFieldType::Array { .. } => load_array(&field.ty, &slot, &mut instrs, ssa),
            ty => c_structs::load_scalar(
                mapping
                    .c_struct_field_scalar(ty)
                    .expect("検証済みのスカラー型"),
                &slot,
                mapping
                    .c_struct_field_layout(ty)
                    .expect("検証済みの配置")
                    .alignment,
                &mut instrs,
                ssa,
            ),
        };
        operand = insert(&ty, &operand, &field_ty, &value, index, &mut instrs, ssa);
    }
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

/// 数値の配列は C と LLVM で配置が同じなので、1回で読む。
fn load_array(
    ty: &CStructFieldType,
    address: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> (String, String) {
    let llvm_type = field_type(ty, &ssa.type_mapping);
    let alignment = ssa
        .type_mapping
        .c_struct_field_layout(ty)
        .expect("検証済みの配置")
        .alignment;
    let result = ssa.new_tmp("struct_array");
    instrs.push(LlvmInstr::Raw(format!(
        "{result} = load {llvm_type}, ptr {address}, align {alignment}"
    )));
    (result, llvm_type)
}

fn insert(
    ty: &str,
    aggregate: &str,
    field_ty: &str,
    value: &str,
    index: usize,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let result = ssa.new_tmp("struct_value");
    instrs.push(LlvmInstr::Raw(format!(
        "{result} = insertvalue {ty} {aggregate}, {field_ty} {value}, {index}"
    )));
    result
}

/// `struct` のリテラルを作る。フィールドは書いた順に評価する。
pub(super) fn literal(
    name: &str,
    fields: &[MirRecordField],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mapping = ssa.type_mapping.clone();
    let (_, declared) = mapping.c_struct(name).expect("確認済みの構造体");
    let ty = struct_type(name);
    let mut operand = "undef".to_string();
    let mut instrs = Vec::new();
    let mut found = 0;
    for field in fields {
        let Some(index) = declared.iter().position(|member| member.name == field.name) else {
            instrs.extend(emit_value_expr(field.value, expr_map, ssa).instrs);
            continue;
        };
        found += 1;
        let value = member_value(&declared[index].ty, field.value, expr_map, ssa);
        instrs.extend(value.instrs);
        operand = insert(
            &ty,
            &operand,
            &value.ty,
            &value.operand,
            index,
            &mut instrs,
            ssa,
        );
    }
    if found != declared.len() {
        // MIR の契約を破った成果物は実行ファイルを発行しない。
        ssa.record_recovery_error(
            "backend.mir.c_struct.field_missing",
            &declared.len().to_string(),
            &found.to_string(),
            "構造体の初期化フィールドが成果物にありません",
        );
    }
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

/// 式を、`struct` のフィールドか配列の要素に置く値にする。
fn member_value(
    member: &CStructFieldType,
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mapping = ssa.type_mapping.clone();
    let expected = field_type(member, &mapping);
    if let Some(elements) = array_literal(member, id, expr_map)
        .filter(|_| !ssa.evaluated_operands.contains_key(&id))
    {
        let CStructFieldType::Array { element, .. } = member else {
            unreachable!("配列のフィールド");
        };
        let mut operand = "undef".to_string();
        let mut instrs = Vec::new();
        for (index, id) in elements.iter().enumerate() {
            let value = member_value(element, *id, expr_map, ssa);
            instrs.extend(value.instrs);
            operand = insert(
                &expected,
                &operand,
                &value.ty,
                &value.operand,
                index,
                &mut instrs,
                ssa,
            );
        }
        return EmittedValue {
            ty: expected,
            operand,
            instrs,
        };
    }
    let value = emit_value_expr(id, expr_map, ssa);
    let owner = (value.ty == ssa.pointer_type()).then(|| value.operand.clone());
    let mut value = match member {
        CStructFieldType::Struct { name } => {
            as_value(&InlineAggregate::Struct(name.clone()), value, ssa)
        }
        CStructFieldType::Array { element, length } => {
            if owner.is_some() {
                let mut instrs = value.instrs;
                let slot = ssa.new_tmp("struct_array_bytes");
                instrs.push(ssa.scoped_stack_slot(slot.clone(), expected.clone()));
                c_structs::write_array(element, *length, &value.operand, &slot, &mut instrs, ssa);
                let (operand, ty) = load_array(member, &slot, &mut instrs, ssa);
                EmittedValue {
                    ty,
                    operand,
                    instrs,
                }
            } else {
                value
            }
        }
        ty => match mapping.c_struct_field_scalar(ty) {
            Some(CScalarType::Bool) => ensure_bool_value(value, ssa, "構造体の真偽値"),
            scalar => {
                let unsigned =
                    matches!(scalar, Some(CScalarType::Integer(integer)) if !integer.signed);
                coerce_numeric_scalar(value, &expected, unsigned, ssa, "構造体のフィールド")
            }
        },
    };
    if let Some(owner) = owner {
        value.instrs.extend(release_borrowed_call_temporary(
            id, &owner, expr_map, ssa,
        ));
    }
    value
}

/// 配列のフィールドに直接書ける、要素の数が合うリテラル。
fn array_literal<'a>(
    member: &CStructFieldType,
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &'a MirExpr>,
) -> Option<&'a [MirExprId]> {
    let CStructFieldType::Array { length, .. } = member else {
        return None;
    };
    match &expr_map.get(&id)?.kind {
        MirExprKind::Array { elements } if elements.len() as u64 == *length => Some(elements),
        _ => None,
    }
}

/// `struct` のリテラルで先に評価する式。配列のリテラルは箱を作らずに、要素を1つずつ評価する。
pub(super) fn literal_operands(
    name: &str,
    fields: &[MirRecordField],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Vec<MirExprId> {
    fn push(
        member: Option<&CStructFieldType>,
        id: MirExprId,
        expr_map: &HashMap<MirExprId, &MirExpr>,
        operands: &mut Vec<MirExprId>,
    ) {
        match member.and_then(|member| Some((member, array_literal(member, id, expr_map)?))) {
            Some((CStructFieldType::Array { element, .. }, elements)) => {
                for id in elements {
                    push(Some(element), *id, expr_map, operands);
                }
            }
            _ => operands.push(id),
        }
    }
    let declared = ssa
        .type_mapping
        .small_struct(name)
        .and_then(|name| ssa.type_mapping.c_struct(name));
    let mut operands = Vec::with_capacity(fields.len());
    for field in fields {
        let member = declared.and_then(|(_, members)| {
            members
                .iter()
                .find(|member| member.name == field.name)
                .map(|member| &member.ty)
        });
        push(member, field.value, expr_map, &mut operands);
    }
    operands
}

/// `m.rows[y][x]` のように、`struct` の中の配列を箱に写さずに読む場所。
struct ArrayPlace {
    root: MirExprId,
    /// `struct` の先頭からの位置（バイト）。
    offset: u64,
    /// 添字の式と、その次元の長さと1要素の大きさ。
    indexes: Vec<(MirExprId, u64, u64)>,
    ty: CStructFieldType,
}

fn array_place(
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<ArrayPlace> {
    if ssa.evaluated_operands.contains_key(&id) {
        return None;
    }
    let mapping = &ssa.type_mapping;
    let expr = expr_map.get(&id)?;
    match &expr.kind {
        MirExprKind::FieldAccess { target, field } if expr.std_api_id.is_none() => {
            let owner = expr_map.get(target)?.ty.trim();
            let owner = owner
                .strip_prefix('&')
                .filter(|target| !target.starts_with("write "))
                .map_or(owner, str::trim);
            let (layout, fields) = mapping.c_struct(owner)?;
            let index = fields.iter().position(|member| member.name == *field)?;
            let ty = fields[index].ty.clone();
            mapping.is_numeric_array(&ty).then_some(ArrayPlace {
                root: *target,
                offset: layout.field_offsets[index],
                indexes: Vec::new(),
                ty,
            })
        }
        MirExprKind::Index { target, index } => {
            let mut place = array_place(*target, expr_map, ssa)?;
            let CStructFieldType::Array { element, length } = place.ty else {
                return None;
            };
            let stride = mapping.c_struct_field_layout(&element)?.size;
            place.indexes.push((*index, length, stride));
            place.ty = *element;
            Some(place)
        }
        _ => None,
    }
}

/// 箱を作らずに読めるのは、数値か、数値だけの配列まで。
fn reads_without_box(ty: &CStructFieldType) -> bool {
    match ty {
        CStructFieldType::Array { element, .. } => {
            !matches!(**element, CStructFieldType::Array { .. })
        }
        _ => true,
    }
}

/// 添字で読む式について、先に評価する `struct` と添字を返す。
pub(super) fn element_operands(
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<Vec<MirExprId>> {
    let place = array_place(id, expr_map, ssa).filter(|place| reads_without_box(&place.ty))?;
    Some(
        std::iter::once(place.root)
            .chain(place.indexes.iter().map(|(id, _, _)| *id))
            .collect(),
    )
}

/// `struct` が箱に入っているときも、値のときも、中身の先頭のアドレスを返す。
fn root_address(value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    if value.ty != ssa.pointer_type() {
        return fixed_array::materialize(value, ssa);
    }
    let mut instrs = value.instrs;
    let operand = c_structs::storage(&value.operand, &mut instrs, ssa);
    EmittedValue {
        ty: value.ty,
        operand,
        instrs,
    }
}

fn byte_offset(
    base: &str,
    offset: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let address = ssa.new_tmp("struct_element_addr");
    instrs.push(LlvmInstr::Raw(format!(
        "{address} = getelementptr inbounds i8, ptr {base}, i64 {offset}"
    )));
    address
}

fn load_member(
    ty: &CStructFieldType,
    address: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> (String, String) {
    if matches!(ty, CStructFieldType::Array { .. }) {
        return load_array(ty, address, instrs, ssa);
    }
    let mapping = ssa.type_mapping.clone();
    c_structs::load_scalar(
        mapping
            .c_struct_field_scalar(ty)
            .expect("検証済みのスカラー型"),
        address,
        mapping
            .c_struct_field_layout(ty)
            .expect("検証済みの配置")
            .alignment,
        instrs,
        ssa,
    )
}

/// `struct` の中の配列を添字で読む。対象でなければ `None` を返す。
pub(super) fn read_element(
    target: MirExprId,
    index: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let mut place = array_place(target, expr_map, ssa)?;
    let CStructFieldType::Array { element, length } = place.ty else {
        return None;
    };
    let stride = ssa.type_mapping.c_struct_field_layout(&element)?.size;
    place.indexes.push((index, length, stride));
    place.ty = *element;
    if !reads_without_box(&place.ty) {
        return None;
    }
    let root = emit_value_expr(place.root, expr_map, ssa);
    let owner = root.operand.clone();
    let mut value = root_address(root, ssa);
    let mut indexes = Vec::new();
    for (id, length, stride) in place.indexes {
        let index = emit_value_expr(id, expr_map, ssa);
        let index = coerce_numeric_scalar(index, "i64", false, ssa, "fixed array index");
        value.instrs.extend(index.instrs);
        indexes.push((index.operand, length, stride));
    }
    let bounds = indexes
        .iter()
        .map(|(index, length, _)| (index.clone(), length.to_string()))
        .collect::<Vec<_>>();
    fixed_array::emit_bounds_guard(
        &bounds,
        ssa.record_panic_checkpoint,
        &mut value.instrs,
        ssa,
    );
    let mut instrs = value.instrs;
    let mut address = byte_offset(&value.operand, &place.offset.to_string(), &mut instrs, ssa);
    for (index, _, stride) in indexes {
        let offset = if let Ok(index) = index.parse::<u64>() {
            (index * stride).to_string()
        } else {
            let offset = ssa.new_tmp("struct_element_offset");
            instrs.push(LlvmInstr::Raw(format!("{offset} = mul i64 {index}, {stride}")));
            offset
        };
        address = byte_offset(&address, &offset, &mut instrs, ssa);
    }
    let (operand, ty) = load_member(&place.ty, &address, &mut instrs, ssa);
    instrs.extend(release_borrowed_call_temporary(
        place.root, &owner, expr_map, ssa,
    ));
    Some(EmittedValue {
        ty,
        operand,
        instrs,
    })
}

/// `let [[a, b], [c, d]] = m.rows` で、行列を箱に写さずに読める `struct` の式を返す。
pub(super) fn destructured_struct(
    pattern: &MirPattern,
    value: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<MirExprId> {
    fn matches(pattern: &MirPattern, ty: &CStructFieldType) -> bool {
        match (&pattern.kind, ty) {
            (MirPatternKind::Wildcard, _) => true,
            (MirPatternKind::Var { .. }, ty) => reads_without_box(ty),
            (MirPatternKind::Slice(slice), CStructFieldType::Array { element, length }) => {
                slice.rest.is_none()
                    && slice.tail.is_empty()
                    && slice.head.len() as u64 == *length
                    && slice.head.iter().all(|item| matches(item, element))
            }
            _ => false,
        }
    }
    let place = array_place(value, expr_map, ssa)?;
    (matches!(pattern.kind, MirPatternKind::Slice(_))
        && place.indexes.is_empty()
        && matches(pattern, &place.ty))
    .then_some(place.root)
}

/// `destructured_struct` が返した `struct` の値から、パターンの名前を束縛する。
pub(super) fn bind_destructured(
    pattern: &MirPattern,
    value: MirExprId,
    root: EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    fn bind(
        pattern: &MirPattern,
        ty: &CStructFieldType,
        address: &str,
        instrs: &mut Vec<LlvmInstr>,
        expr_map: &HashMap<MirExprId, &MirExpr>,
        ssa: &mut LlvmBuilder,
    ) {
        match (&pattern.kind, ty) {
            (MirPatternKind::Slice(slice), CStructFieldType::Array { element, .. }) => {
                let stride = ssa
                    .type_mapping
                    .c_struct_field_layout(element)
                    .expect("検証済みの要素配置")
                    .size;
                for (index, item) in slice.head.iter().enumerate() {
                    let offset = (index as u64 * stride).to_string();
                    let slot = byte_offset(address, &offset, instrs, ssa);
                    bind(item, element, &slot, instrs, expr_map, ssa);
                }
            }
            (MirPatternKind::Var { .. }, ty) => {
                let (operand, llvm_type) = load_member(ty, address, instrs, ssa);
                instrs.extend(bind_pattern_operand_recursive(
                    pattern,
                    operand,
                    llvm_type,
                    pattern.ty.as_deref(),
                    false,
                    expr_map,
                    ssa,
                ));
            }
            _ => {}
        }
    }
    let place = array_place(value, expr_map, ssa).expect("確認済みの配列");
    let owner = root.operand.clone();
    let base = root_address(root, ssa);
    let mut instrs = base.instrs;
    let address = byte_offset(&base.operand, &place.offset.to_string(), &mut instrs, ssa);
    bind(pattern, &place.ty, &address, &mut instrs, expr_map, ssa);
    instrs.extend(release_borrowed_call_temporary(
        place.root, &owner, expr_map, ssa,
    ));
    instrs
}

/// 値のまま扱われている `struct` のフィールドを読む。
pub(super) fn field(
    value: &EmittedValue,
    field: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let mapping = ssa.type_mapping.clone();
    let InlineAggregate::Struct(name) = from_llvm_type(&value.ty, &mapping)? else {
        return None;
    };
    let (_, fields) = mapping.c_struct(&name)?;
    let index = fields.iter().position(|member| member.name == field)?;
    let result = ssa.new_tmp("struct_field");
    let mut instrs = value.instrs.clone();
    instrs.push(LlvmInstr::ExtractValue {
        result: result.clone(),
        aggregate_ty: value.ty.clone(),
        aggregate: value.operand.clone(),
        index,
    });
    let member = &fields[index].ty;
    let value = EmittedValue {
        ty: field_type(member, &mapping),
        operand: result,
        instrs,
    };
    if reads_without_box(member) {
        return Some(value);
    }
    // 配列の配列は、値としては箱で扱う。
    let mut address = fixed_array::materialize(value, ssa);
    address.operand = c_structs::read_value(member, &address.operand, &mut address.instrs, ssa);
    Some(address)
}

/// 箱に入っていれば中身を取り出す。
pub(super) fn as_value(
    aggregate: &InlineAggregate,
    value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if value.ty == ssa.pointer_type() {
        aggregate.unbox_value(value, ssa)
    } else {
        value
    }
}

/// 値のまま扱われている `struct` から、パターンのフィールドを取り出す。
pub(super) fn pattern_field(
    operand: &str,
    ty: &str,
    name: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let value = EmittedValue {
        ty: ty.into(),
        operand: operand.into(),
        instrs: Vec::new(),
    };
    let value = field(&value, name, ssa)?;
    if value.ty == ssa.pointer_type() {
        // 束縛した名前は自分の参照を持つので、写した配列の参照はスコープの終わりに放す。
        if let Some(scope) = ssa.return_scopes.last_mut() {
            scope.stack_owned_fields.push(value.operand.clone());
        }
    }
    Some(value)
}

/// 二つの集約値を中身で比べる。同じ型の `struct` か固定長配列でなければ、受け取った値を返す。
#[expect(
    clippy::result_large_err,
    reason = "the operands go back to the caller unchanged"
)]
pub(super) fn equality(
    operands: (EmittedValue, EmittedValue),
    types: (Option<&str>, Option<&str>),
    negated: bool,
    ssa: &mut LlvmBuilder,
) -> Result<(String, Vec<LlvmInstr>), (EmittedValue, EmittedValue)> {
    let mapping = ssa.type_mapping.clone();
    let name = [&operands.0.ty, &operands.1.ty].into_iter().find_map(|ty| {
        match from_llvm_type(ty, &mapping) {
            Some(InlineAggregate::Struct(name)) => Some(name),
            _ => None,
        }
    });
    let Some(name) = name else {
        return fixed_array::equality(operands, types, negated, ssa);
    };
    let aggregate = InlineAggregate::Struct(name.clone());
    let left = as_value(&aggregate, operands.0, ssa);
    let right = as_value(&aggregate, operands.1, ssa);
    let mut instrs = left.instrs;
    instrs.extend(right.instrs);
    let equal = equal_fields(&name, &left.operand, &right.operand, &mut instrs, ssa);
    if !negated {
        return Ok((equal, instrs));
    }
    let different = ssa.new_tmp("structs_different");
    instrs.push(LlvmInstr::Raw(format!(
        "{different} = xor i1 {equal}, true"
    )));
    Ok((different, instrs))
}

fn equal_fields(
    name: &str,
    left: &str,
    right: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let mapping = ssa.type_mapping.clone();
    let (_, fields) = mapping.c_struct(name).expect("確認済みの構造体");
    let mut result: Option<String> = None;
    for (index, field) in fields.iter().enumerate() {
        let [lhs, rhs] = [left, right].map(|aggregate| {
            let element = ssa.new_tmp("compared_field");
            instrs.push(LlvmInstr::ExtractValue {
                result: element.clone(),
                aggregate_ty: struct_type(name),
                aggregate: aggregate.into(),
                index,
            });
            element
        });
        let same = equal_members(&field.ty, &lhs, &rhs, instrs, ssa);
        result = Some(both_equal(result, same, instrs, ssa));
    }
    result.unwrap_or_else(|| "true".into())
}

fn both_equal(
    before: Option<String>,
    same: String,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let Some(before) = before else {
        return same;
    };
    let both = ssa.new_tmp("structs_equal");
    instrs.push(LlvmInstr::Raw(format!("{both} = and i1 {before}, {same}")));
    both
}

fn equal_members(
    ty: &CStructFieldType,
    lhs: &str,
    rhs: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let llvm_type = field_type(ty, &ssa.type_mapping);
    match ty {
        CStructFieldType::Struct { name } => equal_fields(name, lhs, rhs, instrs, ssa),
        CStructFieldType::Array { element, length } => {
            let mut result = None;
            for index in 0..*length as usize {
                let [lhs, rhs] = [lhs, rhs].map(|aggregate| {
                    let item = ssa.new_tmp("compared_element");
                    instrs.push(LlvmInstr::ExtractValue {
                        result: item.clone(),
                        aggregate_ty: llvm_type.clone(),
                        aggregate: aggregate.into(),
                        index,
                    });
                    item
                });
                let same = equal_members(element, &lhs, &rhs, instrs, ssa);
                result = Some(both_equal(result, same, instrs, ssa));
            }
            result.unwrap_or_else(|| "true".into())
        }
        _ => {
            let same = ssa.new_tmp("fields_equal");
            let comparison = if matches!(llvm_type.as_str(), "float" | "double") {
                "fcmp oeq"
            } else {
                "icmp eq"
            };
            instrs.push(LlvmInstr::Raw(format!(
                "{same} = {comparison} {llvm_type} {lhs}, {rhs}"
            )));
            same
        }
    }
}
