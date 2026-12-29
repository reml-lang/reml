//! 元のレコードと更新式を一度ずつ評価し、新しいレコードを組み立てる。

use super::super::{
    coerce_expected_literal, expand_type_aliases, infer_expr_with_expected, infer_expr_with_state,
    make_typed, unify_with_span, BuiltinType, Constraint, Expr, ExprKind, HashSet, Ident,
    InferState, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::literal::declared_record_shape;
use super::operand_bindings::{bind_operand, with_operand_bindings};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::RecordUpdate { target, fields } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    let update_index = state.metrics.typed_exprs;
    let mut base = infer_expr_with_state(target, state);
    let base_ty = state.solver.substitution().apply(&base.ty);
    let expanded = match &base_ty {
        Type::Record { .. } => base_ty.clone(),
        _ => expand_type_aliases(&base_ty, state.env, state.violations),
    };
    let (shape, type_name) = match &expanded {
        Type::App { constructor, .. } => (
            declared_record_shape(&expanded, state),
            Some(constructor.to_string()),
        ),
        _ => (Some(expanded), None),
    };
    let Some(Type::Record {
        fields: base_fields,
    }) = shape
    else {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                target.span,
                "type.record.update.not_record",
                format!("`with` で更新できるレコード型が必要です。実際の型は `{base_ty}` です"),
            ));
        for field in fields {
            infer_expr_with_state(&field.value, state);
        }
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            Type::builtin(BuiltinType::Unknown),
            Vec::new(),
        );
    };
    let mut updated = HashSet::new();
    let mut values = Vec::with_capacity(base_fields.len());
    let mut dicts = base.dict_ref_ids.clone();
    for field in fields {
        let name = &field.key.name;
        let expected = base_fields
            .get(name)
            .map(|expected| state.solver.substitution().apply(expected));
        let mut value = infer_expr_with_expected(&field.value, expected.as_ref(), state);
        state.env.mark_editor_field_shorthand(&field.key, field.value.span);
        if !updated.insert(name.as_str()) {
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    field.key.span,
                    "type.record.update.duplicate_field",
                    format!("`with` でフィールド `{name}` を複数回指定しています"),
                ));
            continue;
        }
        let Some(expected) = expected else {
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    field.key.span,
                    "type.record.update.unknown_field",
                    format!(
                        "元のレコードにフィールド `{name}` はありません{}",
                        state.env.prop_field_hint(name)
                    ),
                ));
            continue;
        };
        coerce_expected_literal(&mut value, &expected, state);
        state.stats.constraints += 1;
        state.metrics.record_constraint("record.update.field");
        state.metrics.record_unify_call();
        state
            .constraints
            .push(Constraint::equal(expected.clone(), value.ty.clone()));
        unify_with_span(
            state.env,
            state.solver,
            expected,
            value.ty.clone(),
            value.span,
            state.violations,
        );
        dicts.extend(value.dict_ref_ids.iter().copied());
        values.push((name.clone(), value));
    }
    let name = format!("__reml_with${update_index}");
    let statement = bind_operand(&mut base, &name);
    for (name, ty) in base_fields {
        if updated.contains(name.as_str()) {
            continue;
        }
        let field = Ident {
            name: name.clone(),
            span: target.span,
        };
        let value = make_typed(
            target,
            TypedExprKindDraft::FieldAccess {
                target: Box::new(base.clone()),
                field,
            },
            ty,
            Vec::new(),
        );
        values.push((name, value));
    }
    let record = make_typed(
        expr,
        TypedExprKindDraft::Record {
            fields: values,
            type_name,
        },
        base_ty,
        dicts,
    );
    with_operand_bindings(record, vec![statement])
}
