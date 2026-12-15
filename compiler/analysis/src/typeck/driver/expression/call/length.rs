//! Resolves the predeclared length operation through the sequence's representation.

use super::super::super::{
    expand_type_aliases, infer_expr_with_state, make_typed, BuiltinType, Expr, Ident, InferState,
    StdApiId, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::super::comparison::{identifier, invoke};

pub(super) fn infer<'a>(
    expr: &Expr,
    mut operands: impl Iterator<Item = &'a Expr>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let span = expr.span;
    if let Some(operand) = operands.next().filter(|_| operands.next().is_none()) {
        let mut value = infer_expr_with_state(operand, state);
        let storage_length = [
            ("Buffer", reml_contracts::stdlib::v3::BUFFER_LEN),
            ("Queue", reml_contracts::stdlib::v3::QUEUE_LEN),
        ]
        .into_iter()
        .find(|(container, _)| super::super::assign::storage_receiver(&value, container, state));
        if let Some((_, operation)) = storage_length {
            return super::infer_storage_call(
                operation,
                span,
                vec![operand.clone()],
                value,
                state,
            );
        }
        let ty = state.solver.substitution().apply(&value.ty);
        let ty = expand_type_aliases(&ty, state.env, state.violations);
        if matches!(&ty, Type::App { constructor, arguments } if constructor == "List" && arguments.len() == 1)
        {
            const LIST_LEN: &str = "std.collections.list.len";
            let result = Type::builtin(BuiltinType::Int);
            value.ty = ty.clone();
            let mut callee = identifier(
                span,
                LIST_LEN,
                Type::arrow(vec![ty], result.clone()),
                Vec::new(),
            );
            callee.std_api_id = Some(StdApiId::from_canonical_path(LIST_LEN));
            return invoke(callee, vec![value], result);
        }
        let sequence = match &ty {
            Type::Ref { target, .. } => target.as_ref(),
            ty => ty,
        };
        if matches!(sequence, Type::FixedArray { .. } | Type::Slice { .. }) {
            value.ty = ty;
            let dicts = value.dict_ref_ids.clone();
            return make_typed(
                expr,
                TypedExprKindDraft::FieldAccess {
                    target: Box::new(value),
                    field: Ident {
                        name: "len".into(),
                        span,
                    },
                },
                Type::builtin(BuiltinType::Int),
                dicts,
            );
        }
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                operand.span,
                "type.len.argument",
                "len の引数には配列、スライス、Buffer、Queue、List のいずれかを指定してください。"
                    .into(),
            ));
    } else {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                span,
                "type.len.arity",
                "len の引数は一つです。".into(),
            ));
    }
    make_typed(
        expr,
        TypedExprKindDraft::Unknown,
        Type::builtin(BuiltinType::Int),
        Vec::new(),
    )
}
