//! Reml の値を箱に入れて C に預け、番地から取り戻す。

use super::*;

/// 値の所有を箱に移し、箱の番地を返す。値の入れ方は `Some(value)` と同じ。
pub(super) fn hold(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let [value] = args else { return None };
    let mut value =
        super::super::value::call::try_some(std::slice::from_ref(value), expr_map, ssa)?;
    if value.ty == NULLABLE_C_ADDRESS_LLVM_TYPE {
        // C ポインタの `Some` は番地のままなので、ほかの値と同じ箱に入れる。
        value = box_pointer(from_native(value, false), false, ssa);
        value = emit_native_option_some(value, ssa);
    }
    let address = call(value, "@reml_held_new_v1", ssa);
    Some(from_native(address, false))
}

/// 預けた値を読む。`take` なら箱も解放する。
pub(super) fn release(
    take: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let [address] = args else { return None };
    let pointer = CObjectPointer::from_type_token(&expr_map.get(address)?.ty)?;
    let held = pointer
        .target
        .strip_suffix('>')
        .and_then(|target| target.split_once('<'))
        .filter(|(name, _)| name.rsplit(['.', ':']).next() == Some("Held"))
        .map(|(_, value)| value.trim().to_owned())
        .filter(|_| !pointer.nullable && (!take || pointer.mutable));
    let Some(ty) = held else {
        ssa.record_recovery_error(
            "backend.c_pointer.held_unresolved",
            "`Held<T>` への C ポインタ",
            &pointer.target,
            "預けた値の型を決められません",
        );
        return Some(unit());
    };
    let address = emit_pointer(*address, false, expr_map, ssa);
    let address = EmittedValue {
        ty: "ptr".into(),
        ..address
    };
    let symbol = if take {
        "@reml_held_take_v1"
    } else {
        "@reml_held_read_v1"
    };
    let mut payload = call(address, symbol, ssa);
    if let Some(nullable) = c_address_nullability(&ty) {
        let owner = payload.operand.clone();
        let mut address = unbox_pointer(payload, nullable, ssa);
        address.instrs.push(release_inline_arc(owner, ssa));
        return Some(address);
    }
    let mut instrs = std::mem::take(&mut payload.instrs);
    let (operand, ty) =
        convert_propagate_payload(&payload, &format!("Option<{ty}>"), ssa, &mut instrs);
    Some(EmittedValue {
        ty,
        operand,
        instrs,
    })
}

fn call(mut value: EmittedValue, symbol: &str, ssa: &mut LlvmBuilder) -> EmittedValue {
    ssa.register_decl(format!("declare ptr {symbol}(ptr)"));
    let result = ssa.new_tmp("held");
    value.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: "ptr".into(),
        callee: symbol.into(),
        args: vec![("ptr".into(), value.operand)],
    });
    value.ty = "ptr".into();
    value.operand = result;
    value
}
