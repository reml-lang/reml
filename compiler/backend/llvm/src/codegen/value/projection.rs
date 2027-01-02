//! Evaluates tuple and collection projections, extracts and unboxes payloads, and applies the index ABI.
use super::super::{fixed_array, inline_aggregate, requires_numeric_unboxing};
use super::super::{
    coerce_numeric_scalar, direct_local_name, emit_managed_value_retain,
    emit_raw_string_owner_call, emit_value_expr, intrinsic_unbox_for_type, is_array_type_token,
    is_list_type_token, map_type_token_to_llvm, projected_owner_type, projection_owns_type,
    register_foreign_owner_decls, register_index_access_decl, register_refcount_decls,
    register_tuple_get_decl, register_unbox_decl, release_borrowed_call_temporary,
    release_inline_arc, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    INTRINSIC_ARRAY_GET, INTRINSIC_FOREIGN_OWNER_PAYLOAD, INTRINSIC_INC_REF,
    INTRINSIC_INDEX_ACCESS, INTRINSIC_TUPLE_GET, INTRINSIC_VALUE_I64,
};
use std::collections::HashMap;

pub(in crate::codegen) fn tuple(
    ty: &str,
    target: &MirExprId,
    index: &usize,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let target_value = emit_value_expr(*target, expr_map, ssa);
    let target_owner = target_value.operand.clone();
    let value = get_tuple_element(target_value, index, ssa);
    let value = finish_tuple(ty, value, ssa);
    finish_aggregate_projection(value, ty, *target, &target_owner, expr_map, ssa)
}

pub(super) fn finish_aggregate_projection(
    mut value: EmittedValue,
    ty: &str,
    target: MirExprId,
    target_owner: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let target_ty = expr_map.get(&target).map_or("", |expr| expr.ty.as_str());
    let owns_value = expr_map
        .get(&target)
        .is_some_and(|target| projection_owns_type(ty, target, expr_map, ssa));
    if owns_value {
        if value.ty == ssa.string_type() {
            value
                .instrs
                .extend(emit_raw_string_owner_call(&value.operand, true, ssa));
        } else if ssa.ctor_registry.owns_resource(projected_owner_type(ty)) {
            // `File` や `Rng` は複製できないが、取り出し元を解放する間だけ参照を足して移す。
            register_refcount_decls(ssa);
            value.instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: INTRINSIC_INC_REF.into(),
                args: vec![(ssa.pointer_type(), value.operand.clone())],
            });
        } else {
            value.instrs.extend(emit_managed_value_retain(
                &value.operand,
                &value.ty,
                Some(projected_owner_type(ty)),
                ssa,
            ));
        }
    }
    if value.ty != ssa.pointer_type() || owns_value || matches!(ty, "Unit" | "()") {
        // Keep the selected value alive when releasing the consumed aggregate.
        // For a checked index, these instructions run only on success.
        let moved_local = ssa.ctor_registry.owns_sync(target_ty)
            && direct_local_name(target, expr_map)
                .is_some_and(|name| ssa.relinquish_unique_local(&name, &mut value.instrs));
        if moved_local {
            value
                .instrs
                .push(release_inline_arc(target_owner.into(), ssa));
        } else {
            value.instrs.extend(release_borrowed_call_temporary(
                target,
                target_owner,
                expr_map,
                ssa,
            ));
        }
    }
    if fixed_array::read_borrow_shape(ty).is_some_and(|shape| value.ty == fixed_array::llvm_type(shape)) {
        // 箱から読み出した整数を呼び出し中に借用できる連続領域へ置く。
        fixed_array::materialize(value, ssa)
    } else {
        value
    }
}

pub(in crate::codegen) fn index(
    ty: &str,
    target: &MirExprId,
    index: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if let Some(value) = inline_aggregate::read_element(*target, *index, expr_map, ssa) {
        return value;
    }
    let source = expr_map.get(target).map_or("", |expr| expr.ty.as_str());
    if let Some(layout) = super::super::fixed_array::access_layout(source) {
        return super::super::fixed_array::read(*target, *index, layout, expr_map, ssa);
    }
    let mut target_value = emit_value_expr(*target, expr_map, ssa);
    if super::super::matrix_place::is_writable_borrow(source) {
        target_value = super::super::matrix_place::load_matrix(target_value, ssa);
    }
    let index_value = emit_value_expr(*index, expr_map, ssa);
    let array = is_array_type_token(source);
    let list = is_list_type_token(source);
    let target_owner = target_value.operand.clone();
    let value = get_index(target_value, index_value, array, list, ssa);
    if array || list {
        let value = finish_tuple(ty, value, ssa);
        finish_aggregate_projection(value, ty, *target, &target_owner, expr_map, ssa)
    } else {
        value
    }
}

fn get_tuple_element(
    target_value: EmittedValue,
    index: &usize,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let result = ssa.new_tmp("tuple_elem");
    let mut instrs = target_value.instrs;
    register_tuple_get_decl(ssa);
    instrs.push(LlvmInstr::Comment(format!(
        "tuple_get {}[{}]",
        target_value.operand, index
    )));
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_TUPLE_GET.into(),
        args: vec![
            (ssa.pointer_type(), target_value.operand),
            (ssa.target_sized_integer_type(), index.to_string()),
        ],
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn finish_tuple(ty: &str, value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let EmittedValue {
        operand: result,
        mut instrs,
        ..
    } = value;
    if let Some(aggregate) = inline_aggregate::from_type_token(ty, &ssa.type_mapping) {
        let value = EmittedValue {
            ty: ssa.pointer_type(),
            operand: result,
            instrs,
        };
        return aggregate.unbox_value(value, ssa);
    }
    if let Some(shape) = fixed_array::owned_shape(ty).or_else(|| fixed_array::read_borrow_shape(ty)) {
        let value = EmittedValue { ty: ssa.pointer_type(), operand: result, instrs };
        return fixed_array::unbox_value(value, shape, ssa);
    }
    if ssa.is_parse_parser(ty) {
        register_foreign_owner_decls(ssa);
        let payload = ssa.new_tmp("tuple_parse_value");
        instrs.push(LlvmInstr::Call {
            result: Some(payload.clone()),
            ret_ty: ssa.pointer_type(),
            callee: INTRINSIC_FOREIGN_OWNER_PAYLOAD.into(),
            args: vec![(ssa.pointer_type(), result)],
        });
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: payload,
            instrs,
        };
    }
    let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    let numeric = requires_numeric_unboxing(&expected_ty, Some(ty));
    let carrier = if expected_ty == "float" {
        "double"
    } else if numeric {
        "i64"
    } else {
        expected_ty.as_str()
    };
    if let Some(unbox) = intrinsic_unbox_for_type(carrier, Some(ty), ssa) {
        register_unbox_decl(ssa, unbox, carrier);
        let unboxed = ssa.new_tmp("tuple_unbox");
        instrs.push(LlvmInstr::Comment("tuple_access unbox".into()));
        instrs.push(LlvmInstr::Call {
            result: Some(unboxed.clone()),
            ret_ty: carrier.into(),
            callee: unbox.into(),
            args: vec![(ssa.pointer_type(), result)],
        });
        let value = EmittedValue {
            ty: carrier.into(),
            operand: unboxed,
            instrs,
        };
        return coerce_numeric_scalar(value, &expected_ty, false, ssa, "tuple projection");
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn get_index(
    target_value: EmittedValue,
    index_value: EmittedValue,
    array: bool,
    list: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let result = ssa.new_tmp("index");
    let mut instrs = target_value.instrs;
    instrs.extend(index_value.instrs);
    let mut index_operand = index_value.operand;
    if index_value.ty != "i64" {
        let cast = ssa.new_tmp("index_i64");
        instrs.push(LlvmInstr::Call {
            result: Some(cast.clone()),
            ret_ty: "i64".into(),
            callee: INTRINSIC_VALUE_I64.into(),
            args: vec![("i64".into(), index_operand.clone())],
        });
        index_operand = cast;
    }
    instrs.push(LlvmInstr::Comment(format!(
        "index_access {}[{}]",
        target_value.operand, index_operand
    )));
    let propagating = (array || list) && ssa.record_panic_checkpoint;
    let symbol = if array || list {
        let ptr = ssa.pointer_type();
        let symbol = match (list, propagating) {
            (true, true) => "@reml_list_index_propagating_v1",
            (true, false) => "@reml_list_index_v1",
            (false, true) => "@reml_array_get_propagating",
            (false, false) => INTRINSIC_ARRAY_GET,
        };
        ssa.register_decl(format!("declare {ptr} {symbol}({ptr}, i64)"));
        symbol
    } else {
        register_index_access_decl(ssa);
        INTRINSIC_INDEX_ACCESS
    };
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: symbol.into(),
        args: vec![
            (ssa.pointer_type(), target_value.operand),
            ("i64".into(), index_operand),
        ],
    });
    if propagating {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}
