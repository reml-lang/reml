//! ボックス化された固定長二次元配列の書き込みを下げる。

use super::*;
use reml_analysis_model::fixed_integer_semantics::{FixedArrayElement, FixedScalarMatrixType};

pub(super) struct Place {
    root: MirExprId,
    row: MirExprId,
    column: MirExprId,
    element: FixedArrayElement,
}

pub(super) fn assignment_place(
    target: MirExprId,
    exprs: &HashMap<MirExprId, &MirExpr>,
) -> Option<Place> {
    let MirExprKind::Index {
        target: row_expr,
        index: column,
    } = exprs.get(&target)?.kind
    else {
        return None;
    };
    let MirExprKind::Index {
        target: root,
        index: row,
    } = exprs.get(&row_expr)?.kind
    else {
        return None;
    };
    let ty = &exprs.get(&root)?.ty;
    let matrix = FixedScalarMatrixType::from_type_token(ty)
        .or_else(|| FixedScalarMatrixType::borrow_from_type_token(ty).map(|(matrix, _)| matrix))?;
    Some(Place {
        root,
        row,
        column,
        element: matrix.row.element,
    })
}

pub(super) fn borrow_local(
    binding: &LocalBinding,
    ty: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (_, writable) = FixedScalarMatrixType::borrow_from_type_token(ty)?;
    let source = binding.source_ty.as_deref()?;
    if writable && FixedScalarMatrixType::from_type_token(source).is_some() {
        return Some(EmittedValue {
            ty: ssa.pointer_type(),
            operand: binding.ptr.clone(),
            instrs: Vec::new(),
        });
    }
    if !writable && is_writable_borrow(source) {
        let slot = emit_local_binding_value(binding.clone(), ssa, "matrix_write_place");
        return Some(load_matrix(slot, ssa));
    }
    None
}

pub(super) fn is_writable_borrow(ty: &str) -> bool {
    FixedScalarMatrixType::borrow_from_type_token(ty).is_some_and(|(_, mutable)| mutable)
}

pub(super) fn load_matrix(mut place: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let result = ssa.new_tmp("matrix_value");
    place.instrs.push(LlvmInstr::Load {
        result: result.clone(),
        ty: ssa.pointer_type(),
        ptr: place.operand,
    });
    place.operand = result;
    place
}

fn slot(
    place: &Place,
    exprs: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_writable_borrow(&exprs[&place.root].ty) {
        return emit_value_expr(place.root, exprs, ssa);
    }
    if let Some(binding) =
        direct_local_name(place.root, exprs).and_then(|name| ssa.resolve_local(&name))
    {
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: binding.ptr,
            instrs: Vec::new(),
        };
    }
    emit_typed_fallback_value(
        ssa,
        ssa.pointer_type(),
        "二次元配列の書き込みには局所の格納先が必要です",
    )
}

fn store(
    slot: String,
    row: EmittedValue,
    column: EmittedValue,
    value: EmittedValue,
    element: FixedArrayElement,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> String {
    let row = coerce_numeric_scalar(row, "i64", false, ssa, "matrix row");
    let column = coerce_numeric_scalar(column, "i64", false, ssa, "matrix column");
    let value = coerce_numeric_scalar(
        value,
        &fixed_array::scalar_type(element),
        fixed_array::scalar_is_unsigned(element),
        ssa,
        "fixed matrix assignment",
    );
    let value =
        ensure_typed_call_arg_pointer(value, Some(&fixed_array::scalar_label(element)), ssa);
    instrs.extend(row.instrs);
    instrs.extend(column.instrs);
    instrs.extend(value.instrs);
    let before = panic_flow::generation(ssa, instrs);
    let symbol = "@reml_fixed_matrix_write_checked_v1";
    let ptr = ssa.pointer_type();
    ssa.register_decl(format!("declare void {symbol}({ptr}, i64, i64, {ptr})"));
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: symbol.into(),
        args: vec![
            (ptr.clone(), slot),
            ("i64".into(), row.operand),
            ("i64".into(), column.operand),
            (ptr, value.operand.clone()),
        ],
    });
    instrs.push(release_inline_arc(value.operand, ssa));
    before
}

pub(super) fn lower_write(
    label: String,
    place: Place,
    value: MirExprId,
    exprs: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next: &str,
    defers: Option<&[MirExprId]>,
) -> (Vec<BasicBlock>, Vec<LlvmBlock>, bool) {
    let slot = slot(&place, exprs, ssa);
    let mut blocks = Vec::new();
    let mut operands = Vec::new();
    let mut current = label.clone();
    for (id, stage) in [
        (place.row, "column"),
        (place.column, "value"),
        (value, "store"),
    ] {
        let next = format!("{label}.{stage}");
        let (_, evaluated, operand, diverges) =
            lower_expr_to_operand_blocks(current, id, exprs, ssa, &next, defers);
        blocks.extend(evaluated);
        let Some((operand, ty)) = operand else {
            blocks[0].instrs.splice(..0, slot.instrs);
            return (summaries(&blocks), blocks, diverges);
        };
        operands.push(EmittedValue {
            operand,
            ty,
            instrs: Vec::new(),
        });
        current = next;
    }
    blocks[0].instrs.splice(..0, slot.instrs);
    let [row, column, value] = operands.try_into().ok().expect("行、列、代入値");
    let mut instrs = Vec::new();
    let before = store(
        slot.operand,
        row,
        column,
        value,
        place.element,
        ssa,
        &mut instrs,
    );
    let changed = panic_flow::changed(before, ssa, &mut instrs);
    let failed = format!("{current}.panic");
    blocks.push(LlvmBlock {
        label: current,
        instrs,
        terminator: LlvmTerminator::BrCond {
            cond: changed,
            then_bb: failed.clone(),
            else_bb: next.into(),
        },
    });
    if ssa.panic_propagation && ssa.return_abi.is_some() {
        blocks.extend(panic_flow::propagate(failed, exprs, ssa));
    } else {
        blocks.push(LlvmBlock {
            label: failed,
            instrs: vec![panic_flow::finish(ssa)],
            terminator: LlvmTerminator::Unreachable,
        });
    }
    (summaries(&blocks), blocks, false)
}

pub(super) fn emit_write(
    place: Place,
    value: MirExprId,
    exprs: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let EmittedValue {
        operand: slot,
        mut instrs,
        ..
    } = slot(&place, exprs, ssa);
    let row = emit_index(place.row, exprs, ssa, &mut instrs);
    let column = emit_index(place.column, exprs, ssa, &mut instrs);
    let value = emit_value_expr(value, exprs, ssa);
    let before = store(slot, row, column, value, place.element, ssa, &mut instrs);
    if ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(instrs.len());
    } else {
        let changed = panic_flow::changed(before, ssa, &mut instrs);
        let failed = ssa.new_tmp("matrix_write_failed");
        let done = ssa.new_tmp("matrix_write_done");
        instrs.extend([
            LlvmInstr::Raw(format!("br i1 {changed}, label {failed}, label {done}")),
            LlvmInstr::Raw(format!("{}:", failed.trim_start_matches('%'))),
            panic_flow::finish(ssa),
            LlvmInstr::Raw("unreachable".into()),
            LlvmInstr::Raw(format!("{}:", done.trim_start_matches('%'))),
        ]);
    }
    instrs
}

fn emit_index(
    id: MirExprId,
    exprs: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> EmittedValue {
    let mut value = emit_value_expr(id, exprs, ssa);
    instrs.append(&mut value.instrs);
    value
}

fn summaries(blocks: &[LlvmBlock]) -> Vec<BasicBlock> {
    blocks.iter().map(llvm_block_to_basic_block).collect()
}
