//! 第1引数から固定長配列の要素型と長さを確定する。

use super::super::super::{
    expand_type_aliases, infer_expr_with_expected, infer_expr_with_state, is_value_member,
    make_typed, normalize_builtin_member_alias, render_qualified_access, unify_with_span,
    BuiltinType, Expr, InferState, StdApiId, Type, TypeEnv, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};
use super::super::comparison::{identifier, invoke};
use reml_contracts::stdlib::v3::ARRAY_MAP;

pub(super) fn is_callee(callee: &Expr, env: &TypeEnv) -> bool {
    if is_value_member(callee, env) {
        return false;
    }
    let Some(name) = render_qualified_access(callee) else {
        return false;
    };
    let canonical = normalize_builtin_member_alias(&name, env);
    env.lookup_surface_metadata(canonical.as_deref().unwrap_or(&name))
        .and_then(|metadata| metadata.canonical_name.as_deref())
        == Some(ARRAY_MAP)
}

pub(super) fn infer<'a>(
    expr: &Expr,
    mut operands: impl Iterator<Item = &'a Expr>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let (Some(input), Some(callback), None) = (operands.next(), operands.next(), operands.next())
    else {
        return invalid(
            expr,
            "type.array_map.arity",
            "Array.map には固定長配列と変換関数を指定してください。",
            state,
        );
    };
    let mut input_value = infer_expr_with_state(input, state);
    let input_ty = state.solver.substitution().apply(&input_value.ty);
    let input_ty = expand_type_aliases(&input_ty, state.env, state.violations);
    let Type::FixedArray { element, length } = &input_ty else {
        return invalid(
            input,
            "type.array_map.argument",
            "Array.map の第1引数には固定長配列を指定してください。",
            state,
        );
    };
    input_value.ty = input_ty.clone();
    let result_element = state.var_gen.fresh_type();
    let callback_ty = Type::arrow(vec![(**element).clone()], result_element.clone());
    let callback_value = infer_expr_with_expected(callback, Some(&callback_ty), state);
    unify_with_span(
        state.env,
        state.solver,
        callback_ty.clone(),
        callback_value.ty.clone(),
        callback.span,
        state.violations,
    );
    let result_element = state.solver.substitution().apply(&result_element);
    let result = Type::fixed_array(result_element, *length);
    let mut callee = identifier(
        expr.span,
        ARRAY_MAP,
        Type::arrow(vec![input_ty, callback_ty], result.clone()),
        Vec::new(),
    );
    callee.std_api_id = Some(StdApiId::from_canonical_path(ARRAY_MAP));
    invoke(callee, vec![input_value, callback_value], result)
}

fn invalid(
    expr: &Expr,
    code: &'static str,
    message: &str,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    state
        .violations
        .push(TypecheckViolation::record_field_error(
            expr.span,
            code,
            message.into(),
        ));
    make_typed(
        expr,
        TypedExprKindDraft::Unknown,
        Type::builtin(BuiltinType::Unknown),
        Vec::new(),
    )
}
