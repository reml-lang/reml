//! 直和型の書き込み借用は、所有されるポインタを保持する格納位置を指す。

use super::{
    bind_pattern_value_with_source, emit_managed_value_retain, emit_typed_fallback_value,
    expr_binding_requires_managed_retain, release_inline_arc, EmittedValue, LlvmBuilder, LlvmInstr,
    LocalBinding, MirExpr, MirExprId, MirPattern, MirPatternKind,
};
use std::collections::HashMap;

pub(super) fn referent<'a>(ty: &'a str, ssa: &LlvmBuilder) -> Option<&'a str> {
    let target = ty.strip_prefix("&write ")?;
    ssa.is_declared_sum(target.split('<').next()?)
        .then_some(target)
}

pub(super) fn borrow_local(
    binding: &LocalBinding,
    ty: &str,
    ssa: &LlvmBuilder,
) -> Option<EmittedValue> {
    let target = referent(ty, ssa)?;
    (binding.source_ty.as_deref() == Some(target)).then(|| EmittedValue {
        ty: ssa.pointer_type(),
        operand: binding.ptr.clone(),
        instrs: Vec::new(),
    })
}

pub(super) fn load_match_target(
    value: &mut EmittedValue,
    ty: &str,
    ssa: &mut LlvmBuilder,
) -> Option<String> {
    referent(ty, ssa)?;
    let result = ssa.new_tmp("borrowed_sum");
    let place = std::mem::replace(&mut value.operand, result.clone());
    value.instrs.push(LlvmInstr::Load {
        result,
        ty: ssa.pointer_type(),
        ptr: place.clone(),
    });
    Some(place)
}

pub(super) fn bind_fields(
    pattern: &mut MirPattern,
    place: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let MirPatternKind::Constructor { args, .. } = &mut pattern.kind else {
        return Vec::new();
    };
    let [record] = args.as_mut_slice() else {
        return Vec::new();
    };
    let MirPatternKind::Record { fields, .. } = &mut record.kind else {
        return Vec::new();
    };
    let mut instrs = Vec::new();
    let ptr = ssa.pointer_type();
    let record_ty = record.ty.as_deref().and_then(|ty| ty.strip_prefix("&write "));
    for field in fields {
        let Some(child) = &mut field.value else {
            continue;
        };
        let Some(child_ty) = child.ty.as_deref().filter(|ty| referent(ty, ssa).is_some()) else {
            continue;
        };
        let MirPatternKind::Var { name } = &child.kind else {
            continue;
        };
        let Some(index) = record_ty.and_then(|ty| ssa.record_field_index(ty, &field.key)) else {
            return emit_typed_fallback_value(ssa, ptr, "書き込み借用のフィールド配置がありません")
                .instrs;
        };
        let callee = "@reml_adt_write_record_field_v1";
        ssa.register_decl(format!("declare {ptr} {callee}({ptr}, i64)"));
        let address = ssa.new_tmp("child_place");
        instrs.push(LlvmInstr::Call {
            result: Some(address.clone()),
            ret_ty: ptr.clone(),
            callee: callee.into(),
            args: vec![
                (ptr.clone(), place.into()),
                ("i64".into(), index.to_string()),
            ],
        });
        instrs.extend(bind_pattern_value_with_source(
            name,
            address,
            &ptr,
            &field.key,
            Some(child_ty),
            expr_map,
            ssa,
        ));
        // 残りのパターン束縛は、子の値を再度読み出さない。
        child.kind = MirPatternKind::Wildcard;
    }
    instrs
}

pub(super) fn store(
    place: String,
    value_id: MirExprId,
    value: String,
    source_ty: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let ty = ssa.pointer_type();
    let mut instrs = if expr_binding_requires_managed_retain(value_id, expr_map, ssa) {
        emit_managed_value_retain(&value, &ty, Some(source_ty), ssa)
    } else {
        Vec::new()
    };
    let old = ssa.new_tmp("replaced_sum");
    instrs.push(LlvmInstr::Load {
        result: old.clone(),
        ty: ty.clone(),
        ptr: place.clone(),
    });
    instrs.push(LlvmInstr::Store {
        value,
        ty,
        ptr: place,
    });
    instrs.push(release_inline_arc(old, ssa));
    instrs
}
