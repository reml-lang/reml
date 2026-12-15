//! Infers LLVM IR expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, native_abi_type_allowed, type_from_annotation, BuiltinType,
    Expr, ExprKind, InferState, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::LlvmIr(ir) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    if !state.context.in_unsafe_block {
        state
            .violations
            .push(TypecheckViolation::native_unsafe_required(
                expr.span(),
                "llvm_ir!",
            ));
    }
    {
        let mut inputs = Vec::new();
        let mut dicts = Vec::new();
        let mut invalid_label = None;
        for input in &ir.inputs {
            let result = infer_expr_with_state(input, state);
            dicts.extend(result.dict_ref_ids.clone());
            let resolved = state.solver.substitution().apply(&result.ty);
            if invalid_label.is_none() && !native_abi_type_allowed(&resolved) {
                invalid_label = Some(resolved.label());
            }
            inputs.push(result);
        }
        let result_ty = type_from_annotation(&ir.result_type, None, state.env, state.violations)
            .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
        let resolved_result_ty = state.solver.substitution().apply(&result_ty);
        if invalid_label.is_none() && !native_abi_type_allowed(&resolved_result_ty) {
            invalid_label = Some(resolved_result_ty.label());
        }
        if let Some(label) = invalid_label {
            state
                .violations
                .push(TypecheckViolation::llvm_ir_invalid_type(
                    expr.span(),
                    label,
                    state.context.name.map(|name| name.to_string()),
                ));
        }
        make_typed(
            expr,
            TypedExprKindDraft::LlvmIr {
                result_type: resolved_result_ty.label(),
                template: ir.template.clone(),
                inputs,
            },
            result_ty,
            dicts,
        )
    }
}
