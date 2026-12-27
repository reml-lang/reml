//! Infers indexing expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    expand_type_aliases, infer_expr_with_state, make_typed, require_shareable, unify_with_span,
    BuiltinType, Constraint, Expr, ExprKind, InferState, Span, Type, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft, ViolationNote,
};
use reml_contracts::stdlib::v3::{BUFFER_GET, MAP_GET, READ_VIEW_GET, TABLE_GET};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    infer_with_receiver(expr, None, state)
}

pub(super) fn infer_with_receiver(
    expr: &Expr,
    receiver: Option<TypedExprDraft>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Index { target, index } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let mut target_result = receiver.unwrap_or_else(|| infer_expr_with_state(target, state));
        for (container, operation) in [("Map", MAP_GET), ("Table", TABLE_GET)] {
            if super::assign::storage_receiver(&target_result, container, state) {
                if container == "Map" {
                    borrow_map(&mut target_result, state);
                }
                return read_key(operation, expr.span, target, index, target_result, state);
            }
        }
        let operation = if borrow_bytes(&mut target_result, state) {
            Some(reml_contracts::value_reads::BYTES_AT)
        } else if super::assign::storage_receiver(&target_result, "Buffer", state) {
            Some(BUFFER_GET)
        } else if super::assign::storage_receiver(&target_result, "ReadView", state) {
            Some(READ_VIEW_GET)
        } else {
            None
        };
        if let Some(operation) = operation {
            return super::call::infer_storage_call(
                operation,
                expr.span,
                vec![(**target).clone(), (**index).clone()],
                target_result,
                state,
            );
        }
        let index_result = infer_expr_with_state(index, state);
        if untyped_receiver(&target_result, &index_result, state) {
            state.violations.push(annotation_required(target.span));
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                state.var_gen.fresh_type(),
                Vec::new(),
            );
        }
        let element_ty = state.var_gen.fresh_type();
        let target_ty = state.solver.substitution().apply(&target_result.ty);
        let array_ty = match expand_type_aliases(&target_ty, state.env, state.violations) {
            Type::FixedArray { length, .. } => Type::fixed_array(element_ty.clone(), length),
            Type::Slice { .. } => Type::slice(element_ty.clone()),
            Type::Ref { target, mutable } => match *target {
                Type::FixedArray { length, .. } => {
                    Type::reference(Type::fixed_array(element_ty.clone(), length), mutable)
                }
                Type::Slice { .. } => Type::reference(Type::slice(element_ty.clone()), mutable),
                _ => Type::app("List", vec![element_ty.clone()]),
            },
            _ => Type::app("List", vec![element_ty.clone()]),
        };
        state.stats.constraints += 1;
        state.metrics.record_constraint("index.target");
        state.constraints.push(Constraint::equal(
            target_result.ty.clone(),
            array_ty.clone(),
        ));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            array_ty.clone(),
            target_result.ty.clone(),
            target_result.span,
            state.violations,
        );
        let int_ty = Type::builtin(BuiltinType::Int);
        state.stats.constraints += 1;
        state.metrics.record_constraint("index.type");
        state
            .constraints
            .push(Constraint::equal(index_result.ty.clone(), int_ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            int_ty,
            index_result.ty.clone(),
            index_result.span,
            state.violations,
        );
        let mut dicts = target_result.dict_ref_ids.clone();
        dicts.extend(index_result.dict_ref_ids.clone());
        make_typed(
            expr,
            TypedExprKindDraft::Index {
                target: Box::new(target_result),
                index: Box::new(index_result),
            },
            state.solver.substitution().apply(&element_ty),
            dicts,
        )
    }
}

/// `Map` と `Table` の `x[k]` は、`get` の結果が `None` なら panic する。
fn read_key(
    operation: &str,
    span: Span,
    target: &Expr,
    key: &Expr,
    receiver: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ty = match state.solver.substitution().apply(&receiver.ty) {
        Type::Ref { target, .. } => *target,
        ty => ty,
    };
    let operands = vec![target.clone(), key.clone()];
    let found = super::call::infer_storage_call(operation, span, operands, receiver, state);
    // キーは秘密の値かもしれないので、文に含めない。
    let container = match &ty {
        Type::App { constructor, .. } if !ty.free_type_variables().is_empty() => {
            constructor.to_string()
        }
        _ => ty.source_display().to_string(),
    };
    let message = format!(
        "指定したキーが `{container}` にありません。キーがない場合も扱うには `get` を使ってください。"
    );
    // 受け手と呼び出しの範囲が同じ `expect` は、利用者が書いたものと区別される。
    let operands = vec![key.clone(), Expr::string(message, span)];
    super::call::infer_storage_call("Option.expect", span, operands, found, state)
}

/// 受け手が `bytes` かその借用なら、不変の値として読める型にする。
fn borrow_bytes(receiver: &mut TypedExprDraft, state: &mut InferState<'_, '_>) -> bool {
    let ty = state.solver.substitution().apply(&receiver.ty);
    let ty = match expand_type_aliases(&ty, state.env, state.violations) {
        Type::Ref { target, .. } => *target,
        ty => ty,
    };
    let found = matches!(ty, Type::Builtin(BuiltinType::Bytes));
    if found {
        receiver.ty = ty;
    }
    found
}

/// `Map.get` は一意所有の値を持つ `Map` を消費する。`[]` は消費しないので、写せる値だけを読む。
fn borrow_map(receiver: &mut TypedExprDraft, state: &mut InferState<'_, '_>) {
    let ty = state.solver.substitution().apply(&receiver.ty);
    let ty = match expand_type_aliases(&ty, state.env, state.violations) {
        Type::Ref { target, .. } => *target,
        ty => ty,
    };
    if let Type::App { arguments, .. } = &ty {
        if let Some(value) = arguments.last() {
            require_shareable(
                value,
                receiver.span,
                state.env,
                state.context,
                state.solver,
                state.violations,
            );
        }
    }
    receiver.ty = ty;
}

/// 型の決まらない受け手を整数以外で読むなら、`List` ではなくキーで読む型の可能性がある。
fn untyped_receiver(
    receiver: &TypedExprDraft,
    index: &TypedExprDraft,
    state: &InferState<'_, '_>,
) -> bool {
    let resolve = |value: &TypedExprDraft| state.solver.substitution().apply(&value.ty);
    let receiver = match resolve(receiver) {
        Type::Ref { target, .. } => *target,
        ty => ty,
    };
    matches!(receiver, Type::Var(_))
        && !matches!(
            resolve(index),
            Type::Var(_) | Type::Builtin(BuiltinType::Int)
        )
}

fn annotation_required(span: Span) -> TypecheckViolation {
    let mut violation = TypecheckViolation::immutable_assignment(span, "要素");
    violation.code = "type.index.annotation_required";
    violation.message = "`[]` で読む対象の型が決まっていません。".to_string();
    violation.notes = vec![ViolationNote::plain(
        "キーで読む場合は、`Map<K, V>` や `&Table<K, V>` のように対象の型を注釈してください。",
    )];
    violation
}
