//! Infers inline assembly expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    assignment_target_root, infer_expr_with_state, make_typed, native_abi_type_allowed,
    validate_assignment_target_mutability, BuiltinType, Expr, ExprKind, InferState,
    InlineAsmInputDraft, InlineAsmOutputDraft, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::InlineAsm(asm) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    if !state.context.in_unsafe_block {
        state
            .violations
            .push(TypecheckViolation::native_unsafe_required(
                expr.span(),
                "inline_asm",
            ));
    }
    {
        let mut outputs = Vec::new();
        let mut inputs = Vec::new();
        let mut dicts = Vec::new();
        let mut invalid_label = None;
        for output in &asm.outputs {
            if assignment_target_root(&output.target).is_none() {
                state
                    .violations
                    .push(TypecheckViolation::inline_asm_output_invalid(
                        output.target.span(),
                        state.context.name.map(|name| name.to_string()),
                    ));
            } else {
                validate_assignment_target_mutability(&output.target, state.env, state.violations);
            }
            let result = infer_expr_with_state(&output.target, state);
            dicts.extend(result.dict_ref_ids.clone());
            let resolved = state.solver.substitution().apply(&result.ty);
            if invalid_label.is_none() && !native_abi_type_allowed(&resolved) {
                invalid_label = Some(resolved.label());
            }
            outputs.push(InlineAsmOutputDraft {
                constraint: output.constraint.clone(),
                target: Box::new(result),
            });
        }
        for input in &asm.inputs {
            let result = infer_expr_with_state(&input.expr, state);
            dicts.extend(result.dict_ref_ids.clone());
            let resolved = state.solver.substitution().apply(&result.ty);
            if invalid_label.is_none() && !native_abi_type_allowed(&resolved) {
                invalid_label = Some(resolved.label());
            }
            inputs.push(InlineAsmInputDraft {
                constraint: input.constraint.clone(),
                expr: Box::new(result),
            });
        }
        if let Some(label) = invalid_label {
            state
                .violations
                .push(TypecheckViolation::inline_asm_invalid_type(
                    expr.span(),
                    label,
                    state.context.name.map(|name| name.to_string()),
                ));
        }
        make_typed(
            expr,
            TypedExprKindDraft::InlineAsm {
                template: asm.template.clone(),
                outputs,
                inputs,
                clobbers: asm.clobbers.clone(),
                options: asm.options.clone(),
            },
            Type::builtin(BuiltinType::Unit),
            dicts,
        )
    }
}
