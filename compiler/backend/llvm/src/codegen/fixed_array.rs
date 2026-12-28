//! Lowers fixed scalar arrays to LLVM aggregate values and borrowed addresses.

use super::*;
use crate::type_mapping::INTEGER_SLICE_LLVM_TYPE;
use reml_analysis_model::fixed_integer_semantics::{
    integer_slice_borrow, FixedArrayElement, FixedScalarArrayType as Shape,
};

pub(super) fn owned_shape(ty: &str) -> Option<Shape> {
    Shape::from_type_token(ty)
}

pub(super) fn shape(ty: &str) -> Option<Shape> {
    owned_shape(ty).or_else(|| Shape::borrow_from_type_token(ty).map(|(shape, _)| shape))
}

pub(super) fn read_borrow_shape(ty: &str) -> Option<Shape> {
    Shape::borrow_from_type_token(ty).and_then(|(shape, writable)| (!writable).then_some(shape))
}

pub(super) fn type_length(token: &str) -> Option<u64> {
    let token = token
        .trim()
        .trim_start_matches('&')
        .trim_start_matches("write ")
        .trim();
    let (_, length) = token.strip_prefix('[')?.strip_suffix(']')?.rsplit_once(';')?;
    length.trim().parse().ok()
}

#[derive(Clone, Copy)]
pub(super) enum ArrayLayout {
    Fixed(Shape),
    Slice(FixedIntegerType),
}

impl ArrayLayout {
    fn element(self) -> FixedArrayElement {
        match self {
            Self::Fixed(shape) => shape.element,
            Self::Slice(element) => FixedArrayElement::Integer(element),
        }
    }
}

pub(super) fn access_layout(ty: &str) -> Option<ArrayLayout> {
    shape(ty)
        .map(ArrayLayout::Fixed)
        .or_else(|| integer_slice_borrow(ty).map(|(element, _)| ArrayLayout::Slice(element)))
}

pub(super) fn slice_argument(
    mut value: EmittedValue,
    source_ty: Option<&str>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let Some((shape, _)) = source_ty.and_then(Shape::borrow_from_type_token) else {
        return value;
    };
    if value.ty == llvm_type(shape) {
        value = materialize(value, ssa);
    }
    if value.ty != ssa.pointer_type() {
        ssa.record_recovery_error(
            "backend.lowering.integer_slice_requires_place",
            &ssa.pointer_type(),
            &value.ty,
            "借用スライスを作るには整数配列のアドレスが必要です",
        );
        value.operand = "null".into();
    }
    let ty = INTEGER_SLICE_LLVM_TYPE;
    let with_length = ssa.new_tmp("slice_with_length");
    let slice = ssa.new_tmp("integer_slice");
    value.instrs.extend([
        LlvmInstr::Raw(format!("{with_length} = insertvalue {ty} undef, i64 {}, 0", shape.length)),
        LlvmInstr::Raw(format!("{slice} = insertvalue {ty} {with_length}, ptr {}, 1", value.operand)),
    ]);
    EmittedValue {
        ty: ty.into(),
        operand: slice,
        instrs: value.instrs,
    }
}

pub(super) fn load_slice_argument(
    address: String,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let slice = ssa.new_tmp("integer_slice_arg");
    instrs.push(LlvmInstr::Load {
        result: slice.clone(),
        ty: INTEGER_SLICE_LLVM_TYPE.into(),
        ptr: address,
    });
    slice
}

fn slice_field(
    slice: &str,
    index: usize,
    name: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let result = ssa.new_tmp(name);
    instrs.push(LlvmInstr::ExtractValue {
        result: result.clone(),
        aggregate_ty: INTEGER_SLICE_LLVM_TYPE.into(),
        aggregate: slice.into(),
        index,
    });
    result
}

pub(super) fn slice_length(mut value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let operand = slice_field(&value.operand, 0, "slice_length", &mut value.instrs, ssa);
    EmittedValue {
        ty: "i64".into(),
        operand,
        instrs: value.instrs,
    }
}

pub(super) fn scalar_type(element: FixedArrayElement) -> String {
    match element {
        FixedArrayElement::Integer(integer) => format!("i{}", integer.bits),
        FixedArrayElement::Float64 => "double".into(),
    }
}

pub(super) fn scalar_is_unsigned(element: FixedArrayElement) -> bool {
    matches!(element, FixedArrayElement::Integer(integer) if !integer.signed)
}

/// 要素をボックス化するときの型名。
pub(super) fn scalar_label(element: FixedArrayElement) -> String {
    match element {
        FixedArrayElement::Integer(integer) => integer.label(),
        FixedArrayElement::Float64 => "Float64".into(),
    }
}

fn element_type(shape: Shape) -> String {
    scalar_type(shape.element)
}

pub(super) fn extract_element(
    array: &str,
    position: i64,
    shape: Shape,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> (String, String) {
    let ty = element_type(shape);
    let index = if position < 0 {
        shape.length.checked_sub(position.unsigned_abs())
    } else {
        Some(position as u64)
    };
    let Some(index) = index.filter(|index| *index < shape.length) else {
        // This arm's length check is false.
        return (if ty == "double" { "0.0" } else { "0" }.into(), ty);
    };
    let operand = ssa.new_tmp("fixed_elem");
    instrs.push(LlvmInstr::ExtractValue {
        result: operand.clone(),
        aggregate_ty: llvm_type(shape),
        aggregate: array.into(),
        index: index as usize,
    });
    (operand, ty)
}

pub(super) fn llvm_type(shape: Shape) -> String {
    format!("[{} x {}]", shape.length, element_type(shape))
}

pub(super) fn llvm_shape(ty: &str) -> Option<Shape> {
    let (length, element) = ty.strip_prefix('[')?.strip_suffix(']')?.split_once(" x ")?;
    Some(Shape {
        element: FixedArrayElement::from_type_token(element)?,
        length: length.parse().ok()?,
    })
}

pub(super) fn box_value(value: EmittedValue, shape: Shape, ssa: &mut LlvmBuilder) -> EmittedValue {
    if shape.length == 0 {
        let mut boxed = emit_boxed_sequence_from_args(Vec::new(), INTRINSIC_ARRAY_FROM, ssa);
        boxed.instrs.splice(..0, value.instrs);
        return boxed;
    }
    let element_ty = element_type(shape);
    let token = scalar_label(shape.element);
    let array = materialize(value, ssa);
    let mut instrs = array.instrs;
    let pointer = ssa.pointer_type();
    let items = ssa.new_tmp("array_boxed_items");
    instrs.push(ssa.scoped_stack_slot(items.clone(), format!("[{} x {pointer}]", shape.length)));
    each_array_index(shape.length, &mut instrs, ssa, |index, instrs, ssa| {
        let ptr = element_address(&array.operand, index, shape, instrs, ssa);
        let operand = ssa.new_tmp("boxed_array_elem");
        instrs.push(LlvmInstr::Load {
            result: operand.clone(),
            ty: element_ty.clone(),
            ptr,
        });
        let element = ensure_typed_call_arg_pointer(
            EmittedValue {
                ty: element_ty.clone(),
                operand,
                instrs: Vec::new(),
            },
            Some(&token),
            ssa,
        );
        instrs.extend(element.instrs);
        let slot = boxed_element_address(&items, index, instrs, ssa);
        instrs.push(LlvmInstr::Store {
            ty: pointer.clone(),
            ptr: slot,
            value: element.operand,
        });
    });
    register_array_from_decl(ssa);
    let result = ssa.new_tmp("boxed_array");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: pointer.clone(),
        callee: INTRINSIC_ARRAY_FROM.into(),
        args: vec![
            (ssa.target_sized_integer_type(), shape.length.to_string()),
            (pointer.clone(), items.clone()),
        ],
    });
    each_array_index(shape.length, &mut instrs, ssa, |index, instrs, ssa| {
        let slot = boxed_element_address(&items, index, instrs, ssa);
        let element = ssa.new_tmp("array_box_to_release");
        instrs.push(LlvmInstr::Load {
            result: element.clone(),
            ty: pointer.clone(),
            ptr: slot,
        });
        instrs.push(release_inline_arc(element, ssa));
    });
    EmittedValue {
        ty: pointer,
        operand: result,
        instrs,
    }
}

/// Returns the address of a comparison operand's elements.
/// Reads a variable in place when `stable`, since copies of long arrays can exhaust the stack.
fn compared_elements(
    mut value: EmittedValue,
    shape: Shape,
    stable: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let loaded_from = match value.instrs.last().map(long_arrays::inner) {
        Some(LlvmInstr::Load { result, ty, ptr })
            if stable && *result == value.operand && *ty == llvm_type(shape) =>
        {
            Some(ptr.clone())
        }
        _ => None,
    };
    if let Some(operand) = loaded_from {
        value.instrs.pop();
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand,
            instrs: value.instrs,
        };
    }
    let array = if value.ty == ssa.pointer_type() {
        unbox_value(value, shape, ssa)
    } else {
        value
    };
    materialize(array, ssa)
}

/// Compares two scalar arrays by element. Returns the operands when the types are not such arrays.
/// The type checker rejects comparisons of borrowed scalar arrays.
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
    let (Some(left_ty), Some(right_ty)) = types else {
        return Err(operands);
    };
    let Some(shape) = owned_shape(left_ty).filter(|left| owned_shape(right_ty) == Some(*left))
    else {
        return Err(operands);
    };
    // Evaluating the right operand can change the variable that the left one names.
    let right_only_reads = operands
        .1
        .instrs
        .iter()
        .map(long_arrays::inner)
        .all(|instr| matches!(instr, LlvmInstr::Load { .. } | LlvmInstr::Comment(_)));
    let left = compared_elements(operands.0, shape, right_only_reads, ssa);
    let right = compared_elements(operands.1, shape, true, ssa);
    let mut instrs = left.instrs;
    instrs.extend(right.instrs);
    let bool_ty = ssa.bool_type();
    let equal_slot = ssa.new_tmp("arrays_equal_addr");
    instrs.push(ssa.scoped_stack_slot(equal_slot.clone(), bool_ty.clone()));
    instrs.push(LlvmInstr::Store {
        ty: bool_ty.clone(),
        ptr: equal_slot.clone(),
        value: "true".into(),
    });
    if shape.length != 0 {
        let element_ty = element_type(shape);
        each_array_index(shape.length, &mut instrs, ssa, |index, instrs, ssa| {
            let [lhs, rhs] = [&left.operand, &right.operand].map(|array| {
                let ptr = element_address(array, index, shape, instrs, ssa);
                let element = ssa.new_tmp("compared_elem");
                instrs.push(LlvmInstr::Load {
                    result: element.clone(),
                    ty: element_ty.clone(),
                    ptr,
                });
                element
            });
            let same = ssa.new_tmp("elements_equal");
            let ty = element_ty.clone();
            instrs.push(match shape.element {
                FixedArrayElement::Integer(_) => LlvmInstr::Icmp {
                    result: same.clone(),
                    pred: "eq".into(),
                    ty,
                    lhs,
                    rhs,
                },
                FixedArrayElement::Float64 => LlvmInstr::Fcmp {
                    result: same.clone(),
                    pred: "oeq".into(),
                    ty,
                    lhs,
                    rhs,
                },
            });
            let before = ssa.new_tmp("arrays_equal_before");
            instrs.push(LlvmInstr::Load {
                result: before.clone(),
                ty: bool_ty.clone(),
                ptr: equal_slot.clone(),
            });
            let after = ssa.new_tmp("arrays_equal_after");
            instrs.push(LlvmInstr::Raw(format!(
                "{after} = and {bool_ty} {before}, {same}"
            )));
            instrs.push(LlvmInstr::Store {
                ty: bool_ty.clone(),
                ptr: equal_slot.clone(),
                value: after,
            });
        });
    }
    let equal = ssa.new_tmp("arrays_equal");
    instrs.push(LlvmInstr::Load {
        result: equal.clone(),
        ty: bool_ty.clone(),
        ptr: equal_slot,
    });
    if !negated {
        return Ok((equal, instrs));
    }
    let different = ssa.new_tmp("arrays_different");
    instrs.push(LlvmInstr::Icmp {
        result: different.clone(),
        pred: "eq".into(),
        ty: bool_ty,
        lhs: equal,
        rhs: "false".into(),
    });
    Ok((different, instrs))
}

fn boxed_element_address(
    items: &str,
    index: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let slot = ssa.new_tmp("array_box_slot");
    instrs.push(LlvmInstr::Raw(format!(
        "{slot} = getelementptr inbounds ptr, ptr {items}, i64 {index}"
    )));
    slot
}

pub(super) fn unbox_value(
    value: EmittedValue,
    shape: Shape,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = llvm_type(shape);
    let element_ty = element_type(shape);
    let mut instrs = value.instrs;
    let pointer = ssa.pointer_type();
    if shape.length == 0 {
        return EmittedValue {
            ty,
            operand: "zeroinitializer".into(),
            instrs,
        };
    }
    ssa.register_decl(format!(
        "declare {pointer} {INTRINSIC_ARRAY_GET}({pointer}, i64)"
    ));
    let array = ssa.new_tmp("array_unbox_storage");
    instrs.push(ssa.scoped_stack_slot(array.clone(), ty.clone()));
    each_array_index(shape.length, &mut instrs, ssa, |index, instrs, ssa| {
        let boxed_element = ssa.new_tmp("array_boxed_elem");
        instrs.push(LlvmInstr::Call {
            result: Some(boxed_element.clone()),
            ret_ty: pointer.clone(),
            callee: INTRINSIC_ARRAY_GET.into(),
            args: vec![
                (pointer.clone(), value.operand.clone()),
                ("i64".into(), index.into()),
            ],
        });
        let element = coerce_numeric_scalar(
            EmittedValue {
                ty: pointer.clone(),
                operand: boxed_element,
                instrs: Vec::new(),
            },
            &element_ty,
            scalar_is_unsigned(shape.element),
            ssa,
            "fixed array unboxing",
        );
        instrs.extend(element.instrs);
        let ptr = element_address(&array, index, shape, instrs, ssa);
        instrs.push(LlvmInstr::Store {
            ty: element_ty.clone(),
            ptr,
            value: element.operand,
        });
    });
    let operand = ssa.new_tmp("unboxed_array");
    instrs.push(LlvmInstr::Load {
        result: operand.clone(),
        ty: ty.clone(),
        ptr: array,
    });
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

fn each_array_index(
    length: u64,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
    visit: impl FnOnce(&str, &mut Vec<LlvmInstr>, &mut LlvmBuilder),
) {
    let first = ssa.new_tmp("array_conversion_start");
    let body = ssa.new_tmp("array_conversion_body");
    let done = ssa.new_tmp("array_conversion_done");
    let index = ssa.new_tmp("array_conversion_index");
    let next = ssa.new_tmp("array_conversion_next");
    let complete = ssa.new_tmp("array_conversion_complete");
    let block = |label: &str| LlvmInstr::Raw(format!("{}:", label.trim_start_matches('%')));
    instrs.extend([
        LlvmInstr::Raw(format!("br label {first}")),
        block(&first),
        LlvmInstr::Raw(format!("br label {body}")),
        block(&body),
        LlvmInstr::Raw(format!("{index} = phi i64 [0, {first}], [{next}, {body}]")),
    ]);
    visit(&index, instrs, ssa);
    instrs.extend([
        LlvmInstr::Raw(format!("{next} = add i64 {index}, 1")),
        LlvmInstr::Raw(format!("{complete} = icmp eq i64 {next}, {length}")),
        LlvmInstr::Raw(format!("br i1 {complete}, label {done}, label {body}")),
        block(&done),
    ]);
}

pub(super) fn literal(
    shape: Shape,
    elements: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = llvm_type(shape);
    let element_ty = element_type(shape);
    let mut operand = "zeroinitializer".to_string();
    let mut instrs = Vec::new();
    if elements.len() as u64 != shape.length {
        return emit_typed_fallback_value(ssa, ty, "fixed array literal length mismatch");
    }
    if shape.length > UNROLLED_REPEAT {
        return long_literal(shape, elements, expr_map, ssa);
    }
    for (index, id) in elements.iter().enumerate() {
        let element = emit_value_expr(*id, expr_map, ssa);
        let element = coerce_numeric_scalar(
            element,
            &element_ty,
            scalar_is_unsigned(shape.element),
            ssa,
            "fixed array element",
        );
        instrs.extend(element.instrs);
        let result = ssa.new_tmp("fixed_array");
        instrs.push(LlvmInstr::Raw(format!(
            "{result} = insertvalue {ty} {operand}, {element_ty} {}, {index}",
            element.operand
        )));
        operand = result;
    }
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

/// 長い配列のリテラルを、値を重ねずにメモリへ直接作る。定数の要素は表からまとめて写す。
fn long_literal(
    shape: Shape,
    elements: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = llvm_type(shape);
    let element_ty = element_type(shape);
    let zero = if element_ty == "double" { "0.0" } else { "0" };
    let mut instrs = Vec::new();
    let mut constants = Vec::with_capacity(elements.len());
    let mut computed = Vec::new();
    for (index, id) in elements.iter().enumerate() {
        let element = emit_value_expr(*id, expr_map, ssa);
        let integer = element.instrs.is_empty()
            && element.ty != ssa.pointer_type()
            && element_ty != "double"
            && element.operand.parse::<i128>().is_ok();
        let element = if integer {
            element
        } else {
            coerce_numeric_scalar(
                element,
                &element_ty,
                scalar_is_unsigned(shape.element),
                ssa,
                "fixed array element",
            )
        };
        let constant = element.instrs.is_empty() && !element.operand.contains('%');
        instrs.extend(element.instrs);
        if constant {
            constants.push(element.operand);
        } else {
            constants.push(zero.into());
            computed.push((index, element.operand));
        }
    }
    let source = if computed.len() == elements.len() {
        let slot = ssa.new_tmp("literal_array_slot");
        instrs.push(ssa.scoped_stack_slot(slot.clone(), ty.clone()));
        slot
    } else {
        let table = ssa.constant_array(&ty, &element_ty, &constants);
        if computed.is_empty() {
            table
        } else {
            let initial = ssa.new_tmp("literal_array_constants");
            let slot = ssa.new_tmp("literal_array_slot");
            instrs.extend([
                ssa.scoped_stack_slot(slot.clone(), ty.clone()),
                LlvmInstr::Load {
                    result: initial.clone(),
                    ty: ty.clone(),
                    ptr: table,
                },
                LlvmInstr::Store {
                    ty: ty.clone(),
                    ptr: slot.clone(),
                    value: initial,
                },
            ]);
            slot
        }
    };
    for (index, value) in computed {
        let ptr = element_address(&source, &index.to_string(), shape, &mut instrs, ssa);
        instrs.push(LlvmInstr::Store {
            ty: element_ty.clone(),
            ptr,
            value,
        });
    }
    let operand = ssa.new_tmp("literal_array");
    instrs.push(LlvmInstr::Load {
        result: operand.clone(),
        ty: ty.clone(),
        ptr: source,
    });
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

/// 要素を一つずつ書き並べる配列の長さの上限。これより長い配列はループで埋める。
pub(super) const UNROLLED_REPEAT: u64 = 16;

/// `[値; 長さ]` を下げる。値は一度だけ計算し、各要素へ同じ値を書く。
pub(super) fn repeat(
    value: MirExprId,
    length: u64,
    ty: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut element = emit_value_expr(value, expr_map, ssa);
    let source_ty = expr_map.get(&value).map(|expr| expr.ty.as_str());
    if let Some(shape) = shape(ty) {
        let element_ty = element_type(shape);
        let element = coerce_numeric_scalar(
            element,
            &element_ty,
            scalar_is_unsigned(shape.element),
            ssa,
            "repeated array element",
        );
        let array = fill(shape, element, ssa);
        return if owned_shape(ty).is_some() {
            array
        } else {
            materialize(array, ssa)
        };
    }

    let mut cleanup = release_borrowed_call_temporary(value, &element.operand, expr_map, ssa);
    element = normalize_boxed_number(element, source_ty, ssa);
    let was_scalar = element.ty != ssa.pointer_type();
    element = if let Some(aggregate) =
        inline_aggregate::of_value(&element, source_ty, &ssa.type_mapping)
    {
        aggregate.box_value(element, ssa)
    } else {
        let element = box_unsigned_integer(element, source_ty, ssa);
        ensure_tuple_element_pointer(element, ssa)
    };
    if was_scalar && element.operand != "null" {
        cleanup.push(release_inline_arc(element.operand.clone(), ssa));
    }
    let pointer = ssa.pointer_type();
    let mut instrs = element.instrs;
    let items = if length == 0 {
        "null".into()
    } else {
        let items = ssa.new_tmp("repeated_items");
        instrs.push(ssa.scoped_stack_slot(items.clone(), format!("[{length} x {pointer}]")));
        each_array_index(length, &mut instrs, ssa, |index, instrs, ssa| {
            let slot = boxed_element_address(&items, index, instrs, ssa);
            instrs.push(LlvmInstr::Store {
                ty: pointer.clone(),
                ptr: slot,
                value: element.operand.clone(),
            });
        });
        items
    };
    register_array_from_decl(ssa);
    let result = ssa.new_tmp("repeated_array");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: pointer.clone(),
        callee: INTRINSIC_ARRAY_FROM.into(),
        args: vec![
            (ssa.target_sized_integer_type(), length.to_string()),
            (pointer.clone(), items),
        ],
    });
    // 配列が各要素を保持した後で、計算した値の所有を一度だけ手放す。
    instrs.extend(cleanup);
    EmittedValue {
        ty: pointer,
        operand: result,
        instrs,
    }
}

fn fill(shape: Shape, element: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let ty = llvm_type(shape);
    let element_ty = element_type(shape);
    let mut instrs = element.instrs;
    let zero = matches!(element.operand.as_str(), "0" | "0.0" | "0x0000000000000000");
    if zero || shape.length == 0 {
        return EmittedValue {
            ty,
            operand: "zeroinitializer".into(),
            instrs,
        };
    }
    if shape.length <= UNROLLED_REPEAT {
        let mut operand = "poison".to_string();
        for index in 0..shape.length {
            let result = ssa.new_tmp("repeated_array");
            instrs.push(LlvmInstr::Raw(format!(
                "{result} = insertvalue {ty} {operand}, {element_ty} {}, {index}",
                element.operand
            )));
            operand = result;
        }
        return EmittedValue {
            ty,
            operand,
            instrs,
        };
    }
    let slot = ssa.new_tmp("repeated_array_slot");
    instrs.push(ssa.scoped_stack_slot(slot.clone(), ty.clone()));
    each_array_index(shape.length, &mut instrs, ssa, |index, instrs, ssa| {
        let ptr = element_address(&slot, index, shape, instrs, ssa);
        instrs.push(LlvmInstr::Store {
            ty: element_ty.clone(),
            ptr,
            value: element.operand.clone(),
        });
    });
    let operand = ssa.new_tmp("repeated_array");
    instrs.push(LlvmInstr::Load {
        result: operand.clone(),
        ty: ty.clone(),
        ptr: slot,
    });
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

pub(super) fn materialize(value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let mut instrs = value.instrs;
    let slot = ssa.new_tmp("fixed_array_addr");
    instrs.push(ssa.scoped_stack_slot(slot.clone(), value.ty.clone()));
    instrs.push(LlvmInstr::Store {
        ty: value.ty,
        ptr: slot.clone(),
        value: value.operand,
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: slot,
        instrs,
    }
}

pub(super) fn borrow_binding(
    binding: &LocalBinding,
    ty: &str,
    ssa: &LlvmBuilder,
) -> Option<EmittedValue> {
    let (shape, _) = Shape::borrow_from_type_token(ty)?;
    (binding.ty == llvm_type(shape) && binding.value_operand.is_none()).then(|| EmittedValue {
        ty: ssa.pointer_type(),
        operand: binding.ptr.clone(),
        instrs: Vec::new(),
    })
}

fn base_address(
    target: MirExprId,
    shape: Shape,
    use_place: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if use_place {
        if let Some(binding) = direct_local_name(target, expr_map)
            .and_then(|name| ssa.resolve_local(&name))
            .filter(|binding| binding.ty == llvm_type(shape) && binding.value_operand.is_none())
        {
            return EmittedValue {
                ty: ssa.pointer_type(),
                operand: binding.ptr,
                instrs: Vec::new(),
            };
        }
    }
    let mut value = emit_value_expr(target, expr_map, ssa);
    let owned = expr_map
        .get(&target)
        .is_some_and(|expr| owned_shape(&expr.ty).is_some());
    if owned && value.ty == ssa.pointer_type() {
        let owner = value.operand.clone();
        value = unbox_value(value, shape, ssa);
        value.instrs.extend(release_borrowed_call_temporary(
            target, &owner, expr_map, ssa,
        ));
    }
    if value.ty == llvm_type(shape) {
        materialize(value, ssa)
    } else {
        value
    }
}

fn constant_in_bounds(index: &str, length: &str) -> bool {
    matches!((index.parse::<u64>(), length.parse::<u64>()),
        (Ok(index), Ok(length)) if index < length)
}

fn in_bounds(index: &str, length: &str, ssa: &mut LlvmBuilder) -> (String, LlvmInstr) {
    let result = ssa.new_tmp("fixed_index_in_bounds");
    let comparison = LlvmInstr::Icmp {
        result: result.clone(),
        pred: "ult".into(),
        ty: "i64".into(),
        lhs: index.into(),
        rhs: length.into(),
    };
    (result, comparison)
}

fn bounds_panic(ssa: &mut LlvmBuilder) -> LlvmInstr {
    let (data, len) = ssa.intern_string_literal("array index is out of range");
    if ssa.is_wasm_target() {
        ssa.register_decl("declare void @panic(ptr)".into());
        LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@panic".into(),
            args: vec![(ssa.pointer_type(), data)],
        }
    } else {
        panic_flow::raise_message(data, len.to_string(), ssa)
    }
}

/// 添字と長さの組をすべて調べ、1つでも範囲外ならパニックにする。
pub(super) fn emit_bounds_guard(
    bounds: &[(String, String)],
    check_in_caller: bool,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let mut valid = None;
    for (index, length) in bounds {
        if constant_in_bounds(index, length) {
            continue;
        }
        let (inside, comparison) = in_bounds(index, length, ssa);
        instrs.push(comparison);
        valid = Some(match valid {
            None => inside,
            Some(before) => {
                let both = ssa.new_tmp("fixed_indexes_in_bounds");
                instrs.push(LlvmInstr::Raw(format!(
                    "{both} = and i1 {before}, {inside}"
                )));
                both
            }
        });
    }
    let Some(valid) = valid else {
        return;
    };
    let failed = ssa.new_tmp("fixed_index_failed");
    let valid_index = ssa.new_tmp("fixed_index_valid");
    instrs.extend([
        LlvmInstr::Raw(format!(
            "br i1 {valid}, label {valid_index}, label {failed}"
        )),
        LlvmInstr::Raw(format!("{}:", failed.trim_start_matches('%'))),
        bounds_panic(ssa),
    ]);
    if check_in_caller {
        instrs.push(LlvmInstr::Raw(format!("br label {valid_index}")));
    } else {
        if !ssa.is_wasm_target() {
            instrs.push(panic_flow::finish(ssa));
        }
        instrs.push(LlvmInstr::Raw("unreachable".into()));
    }
    instrs.push(LlvmInstr::Raw(format!(
        "{}:",
        valid_index.trim_start_matches('%')
    )));
    if check_in_caller {
        ssa.panic_checkpoint = Some(instrs.len());
    }
}

fn element_address(
    base: &str,
    index: &str,
    shape: Shape,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let array_ty = llvm_type(shape);
    let operand = ssa.new_tmp("fixed_elem_addr");
    instrs.push(LlvmInstr::Raw(format!(
        "{operand} = getelementptr inbounds {array_ty}, ptr {base}, i64 0, i64 {index}"
    )));
    operand
}

struct ArrayRegion {
    base: String,
    length: String,
    instrs: Vec<LlvmInstr>,
}

fn array_region(
    target: MirExprId,
    layout: ArrayLayout,
    use_place: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> ArrayRegion {
    match layout {
        ArrayLayout::Fixed(shape) => {
            let address = base_address(target, shape, use_place, expr_map, ssa);
            ArrayRegion {
                base: address.operand,
                length: shape.length.to_string(),
                instrs: address.instrs,
            }
        }
        ArrayLayout::Slice(_) => {
            let mut slice = emit_value_expr(target, expr_map, ssa);
            let length = slice_field(&slice.operand, 0, "slice_length", &mut slice.instrs, ssa);
            let base = slice_field(&slice.operand, 1, "slice_data", &mut slice.instrs, ssa);
            ArrayRegion {
                base,
                length,
                instrs: slice.instrs,
            }
        }
    }
}

fn subscript_address(
    base: &str,
    index: &str,
    layout: ArrayLayout,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    match layout {
        ArrayLayout::Fixed(shape) => element_address(base, index, shape, instrs, ssa),
        ArrayLayout::Slice(element) => {
            let address = ssa.new_tmp("slice_element_addr");
            instrs.push(LlvmInstr::Raw(format!(
                "{address} = getelementptr inbounds i{}, ptr {base}, i64 {index}", element.bits
            )));
            address
        }
    }
}

fn read_operands(
    target: MirExprId,
    index: MirExprId,
    layout: ArrayLayout,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (ArrayRegion, String) {
    let index_is_value = expr_map.get(&index).is_some_and(|expr| {
        matches!(
            expr.kind,
            MirExprKind::Literal { .. } | MirExprKind::Identifier { .. }
        )
    });
    // 添字式が配列を書き換え得るときは、先に評価した配列値を保持する。
    let mut region = array_region(target, layout, index_is_value, expr_map, ssa);
    let index = emit_value_expr(index, expr_map, ssa);
    let index = coerce_numeric_scalar(index, "i64", false, ssa, "fixed array index");
    region.instrs.extend(index.instrs);
    (region, index.operand)
}

pub(super) fn read(
    target: MirExprId,
    index: MirExprId,
    layout: ArrayLayout,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (mut region, index) = read_operands(target, index, layout, expr_map, ssa);
    emit_bounds_guard(
        &[(index.clone(), region.length.clone())],
        ssa.record_panic_checkpoint,
        &mut region.instrs,
        ssa,
    );
    load_element(region, &index, layout, ssa)
}

fn load_element(
    region: ArrayRegion,
    index: &str,
    layout: ArrayLayout,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut instrs = region.instrs;
    let ptr = subscript_address(&region.base, index, layout, &mut instrs, ssa);
    let ty = scalar_type(layout.element());
    let operand = ssa.new_tmp("fixed_elem");
    instrs.push(LlvmInstr::Load {
        result: operand.clone(),
        ty: ty.clone(),
        ptr,
    });
    EmittedValue {
        ty,
        operand,
        instrs,
    }
}

/// 対象と添字の評価は完了している。ここで失敗し得るのは範囲検査だけ。
pub(super) fn lower_checked_read(
    label: &str,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
) -> Option<OperandBlockLowering> {
    let MirExprKind::Index { target, index } = expr.kind else {
        return None;
    };
    let layout = access_layout(&expr_map.get(&target)?.ty)?;
    ssa.evaluated_operands.get(&target)?;
    ssa.evaluated_operands.get(&index)?;
    let (mut region, index) = read_operands(target, index, layout, expr_map, ssa);
    let mut blocks = Vec::new();
    let mut load_label = label.to_string();
    if !constant_in_bounds(&index, &region.length) {
        load_label = format!("{label}.index_valid");
        let failed = format!("{label}.index_panic");
        let (cond, comparison) = in_bounds(&index, &region.length, ssa);
        region.instrs.push(comparison);
        blocks.push(LlvmBlock {
            label: label.into(),
            instrs: std::mem::take(&mut region.instrs),
            terminator: LlvmTerminator::BrCond {
                cond,
                then_bb: load_label.clone(),
                else_bb: failed.clone(),
            }
            .with_debug_expr_id(expr.id),
        });
        let raise = bounds_panic(ssa);
        let mut cleanup = panic_flow::propagate_checked(failed, expr, expr_map, ssa);
        cleanup[0].instrs.insert(0, raise);
        blocks.extend(cleanup);
    }
    let value = load_element(region, &index, layout, ssa);
    blocks.push(LlvmBlock {
        label: load_label,
        instrs: value.instrs,
        terminator: LlvmTerminator::Br {
            target: next_label.into(),
        },
    });
    Some((
        summaries(&blocks),
        blocks,
        Some((value.operand, value.ty)),
        false,
    ))
}

pub(super) struct AssignmentPlace {
    target: MirExprId,
    index: MirExprId,
    layout: ArrayLayout,
}

pub(super) fn assignment_place(
    expr: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> Option<AssignmentPlace> {
    let MirExprKind::Index { target, index } = expr_map.get(&expr)?.kind else {
        return None;
    };
    let layout = access_layout(&expr_map.get(&target)?.ty)?;
    Some(AssignmentPlace {
        target,
        index,
        layout,
    })
}

fn store(
    base: &str,
    index: &str,
    value: EmittedValue,
    layout: ArrayLayout,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let element = layout.element();
    let ty = scalar_type(element);
    let value = coerce_numeric_scalar(
        value,
        &ty,
        scalar_is_unsigned(element),
        ssa,
        "fixed array assignment",
    );
    instrs.extend(value.instrs);
    let ptr = subscript_address(base, index, layout, instrs, ssa);
    instrs.push(LlvmInstr::Store {
        ptr,
        ty,
        value: value.operand,
    });
}

/// Checks the index once and returns the element's address, for operands that are read and
/// written in place.
pub(super) fn element_pointer(
    place: AssignmentPlace,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, String) {
    let region = array_region(place.target, place.layout, true, expr_map, ssa);
    let index = emit_value_expr(place.index, expr_map, ssa);
    let index = coerce_numeric_scalar(index, "i64", false, ssa, "fixed array index");
    let mut instrs = region.instrs;
    instrs.extend(index.instrs);
    emit_bounds_guard(
        &[(index.operand.clone(), region.length.clone())],
        false,
        &mut instrs,
        ssa,
    );
    let ptr = subscript_address(&region.base, &index.operand, place.layout, &mut instrs, ssa);
    let element = EmittedValue {
        ty: ssa.pointer_type(),
        operand: ptr,
        instrs,
    };
    (element, scalar_type(place.layout.element()))
}

pub(super) fn emit_write(
    place: AssignmentPlace,
    value: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let region = array_region(place.target, place.layout, true, expr_map, ssa);
    let index = emit_value_expr(place.index, expr_map, ssa);
    let index = coerce_numeric_scalar(index, "i64", false, ssa, "fixed array index");
    let mut value = emit_value_expr(value, expr_map, ssa);
    let mut instrs = region.instrs;
    instrs.extend(index.instrs);
    instrs.append(&mut value.instrs);
    emit_bounds_guard(
        &[(index.operand.clone(), region.length.clone())],
        false,
        &mut instrs,
        ssa,
    );
    store(
        &region.base,
        &index.operand,
        value,
        place.layout,
        &mut instrs,
        ssa,
    );
    instrs
}

pub(super) fn lower_write(
    label: String,
    place: AssignmentPlace,
    value_id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
    defer_lifo: Option<&[MirExprId]>,
) -> (Vec<BasicBlock>, Vec<LlvmBlock>, bool) {
    let region = array_region(place.target, place.layout, true, expr_map, ssa);
    let rhs_label = format!("{label}.rhs");
    let check_label = format!("{label}.check_index");
    let (_, mut blocks, index, index_diverges) =
        lower_expr_to_operand_blocks(label, place.index, expr_map, ssa, &rhs_label, defer_lifo);
    if let Some(first) = blocks.first_mut() {
        first.instrs.splice(..0, region.instrs);
    }
    let Some((operand, ty)) = index else {
        return (summaries(&blocks), blocks, index_diverges);
    };
    let index = coerce_numeric_scalar(
        EmittedValue {
            operand,
            ty,
            instrs: Vec::new(),
        },
        "i64",
        false,
        ssa,
        "fixed array index",
    );
    if let Some(last) = blocks.last_mut() {
        last.instrs.extend(index.instrs);
    }
    let (_, rhs_blocks, value, diverges) =
        lower_expr_to_operand_blocks(rhs_label, value_id, expr_map, ssa, &check_label, defer_lifo);
    blocks.extend(rhs_blocks);
    let Some((operand, ty)) = value else {
        return (summaries(&blocks), blocks, diverges);
    };
    let mut store_label = check_label.clone();
    if !constant_in_bounds(&index.operand, &region.length) {
        store_label = format!("{check_label}.valid");
        let fail_label = format!("{check_label}.panic");
        let (cond, comparison) = in_bounds(&index.operand, &region.length, ssa);
        blocks.push(LlvmBlock {
            label: check_label,
            instrs: vec![comparison],
            terminator: LlvmTerminator::BrCond {
                cond,
                then_bb: store_label.clone(),
                else_bb: fail_label.clone(),
            },
        });
        let raise = bounds_panic(ssa);
        let mut failed = if ssa.panic_propagation && ssa.return_abi.is_some() {
            panic_flow::propagate(fail_label, expr_map, ssa)
        } else {
            vec![LlvmBlock {
                label: fail_label,
                instrs: if ssa.is_wasm_target() {
                    Vec::new()
                } else {
                    vec![panic_flow::finish(ssa)]
                },
                terminator: LlvmTerminator::Unreachable,
            }]
        };
        failed[0].instrs.insert(0, raise);
        blocks.extend(failed);
    }
    let mut instrs = Vec::new();
    store(
        &region.base,
        &index.operand,
        EmittedValue {
            operand,
            ty,
            instrs: Vec::new(),
        },
        place.layout,
        &mut instrs,
        ssa,
    );
    blocks.push(LlvmBlock {
        label: store_label,
        instrs,
        terminator: LlvmTerminator::Br {
            target: next_label.into(),
        },
    });
    (summaries(&blocks), blocks, diverges)
}

fn summaries(blocks: &[LlvmBlock]) -> Vec<BasicBlock> {
    blocks.iter().map(llvm_block_to_basic_block).collect()
}
