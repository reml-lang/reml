//! Infers assignment expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    coerce_expected_literal, expand_type_aliases, infer_expr_with_state, make_typed, typed,
    unify_with_span, validate_assignment_target_mutability, BuiltinType, Expr, ExprKind,
    InferState, Literal, LiteralKind, Span, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft, TypedStmtDraft, TypedStmtKindDraft, ViolationNote,
};
use reml_contracts::stdlib::v3::{BUFFER_SET, SLOT_SET, TABLE_INSERT};

pub(super) fn storage_receiver(
    receiver: &TypedExprDraft,
    container: &str,
    state: &mut InferState<'_, '_>,
) -> bool {
    let ty = state.solver.substitution().apply(&receiver.ty);
    let ty = expand_type_aliases(&ty, state.env, state.violations);
    let accessed = match &ty {
        Type::Ref { target, .. } => target.as_ref(),
        _ => &ty,
    };
    matches!(
        accessed,
        Type::App { constructor, arguments } if constructor.as_str() == container
            && arguments.len() == if matches!(container, "Map" | "Table") { 2 } else { 1 }
    )
}

/// What an index receiver allows a write to do.
#[derive(Default)]
struct ElementPlace<'a> {
    fixed_array_length: Option<u64>,
    integer_slice: bool,
    writable_integer_slice: bool,
    array_is_borrowed: bool,
    borrowed_array_is_writable: bool,
    matrix_row: Option<(&'a Expr, &'a Expr, u64)>,
}

fn element_place<'a>(
    receiver: &'a Expr,
    inferred: &TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> ElementPlace<'a> {
    let mut place = ElementPlace::default();
    let ty = state.solver.substitution().apply(&inferred.ty);
    let ty = expand_type_aliases(&ty, state.env, state.violations);
    let array_ty = match &ty {
        Type::Ref { target, mutable } => {
            place.array_is_borrowed = true;
            place.borrowed_array_is_writable =
                *mutable && matches!(receiver.kind, ExprKind::Identifier(_));
            target.as_ref()
        }
        _ => &ty,
    };
    if let Type::FixedArray { element, length } = array_ty {
        if writable_element(element) {
            place.fixed_array_length = Some(*length);
        }
    }
    if let (
        Some(_),
        ExprKind::Index {
            target: base,
            index: row,
        },
        TypedExprKindDraft::Index {
            target: typed_base, ..
        },
    ) = (place.fixed_array_length, &receiver.kind, &inferred.kind)
    {
        let base_ty = state.solver.substitution().apply(&typed_base.ty);
        let base_ty = expand_type_aliases(&base_ty, state.env, state.violations);
        let matrix = match &base_ty {
            Type::Ref { target, mutable } => {
                place.array_is_borrowed = true;
                place.borrowed_array_is_writable =
                    *mutable && matches!(base.kind, ExprKind::Identifier(_));
                target.as_ref()
            }
            _ => &base_ty,
        };
        if let Type::FixedArray { element, length } = matrix {
            if matches!(element.as_ref(), Type::FixedArray { element, .. } if writable_element(element))
            {
                place.matrix_row = Some((base.as_ref(), row.as_ref(), *length));
            }
        }
    }
    place.integer_slice = matches!(array_ty, Type::Slice { element }
        if matches!(element.as_ref(), Type::Builtin(builtin) if builtin.is_integer()));
    place.writable_integer_slice = place.borrowed_array_is_writable && place.integer_slice;
    place
}

/// The declaration span of the local variable that a write changes.
fn written_local(place: &Expr, state: &InferState<'_, '_>) -> Option<Span> {
    match &place.kind {
        ExprKind::Identifier(ident) => state
            .env
            .lookup(&ident.name)
            .and_then(|binding| binding.local_var_span),
        _ => None,
    }
}

/// Infers an assembly output, which follows the places that assignment accepts.
///
/// Returns `false` when the target is not such a place; the caller reports it unless a more
/// specific diagnostic has already been added.
pub(super) fn infer_asm_output(
    target: &Expr,
    state: &mut InferState<'_, '_>,
) -> (TypedExprDraft, bool) {
    match &target.kind {
        ExprKind::Identifier(_) | ExprKind::FieldAccess { .. } => {
            validate_assignment_target_mutability(target, state.env, state.violations);
            (infer_expr_with_state(target, state), true)
        }
        ExprKind::Index {
            target: receiver,
            index,
        } => {
            let inferred = infer_expr_with_state(receiver, state);
            // These containers are written by calling them, not by storing to an address.
            let by_call = ["Buffer", "Table", "Map"]
                .iter()
                .any(|container| storage_receiver(&inferred, container, state));
            let element = element_place(receiver, &inferred, state);
            let result = super::index::infer_with_receiver(target, Some(inferred), state);
            let writable = match element.fixed_array_length {
                // A two-dimensional array element has no address to hand to the assembly.
                _ if element.matrix_row.is_some() => false,
                Some(length)
                    if written_local(receiver, state).is_some()
                        || element.borrowed_array_is_writable =>
                {
                    check_constant_index(index, length, state);
                    true
                }
                _ => element.writable_integer_slice,
            };
            (result, writable && !by_call)
        }
        _ => (infer_expr_with_state(target, state), false),
    }
}

/// Infers an assembly operand that is read through its address.
///
/// Returns `false` when the value has no address that keeps its neighbors in place.
pub(super) fn infer_asm_read(
    target: &Expr,
    state: &mut InferState<'_, '_>,
) -> (TypedExprDraft, bool) {
    let ExprKind::Index {
        target: receiver,
        index,
    } = &target.kind
    else {
        let named = matches!(
            target.kind,
            ExprKind::Identifier(_) | ExprKind::FieldAccess { .. }
        );
        return (infer_expr_with_state(target, state), named);
    };
    let inferred = infer_expr_with_state(receiver, state);
    let element = element_place(receiver, &inferred, state);
    let result = super::index::infer_with_receiver(target, Some(inferred), state);
    let addressable = match element.fixed_array_length {
        _ if element.matrix_row.is_some() => false,
        Some(length) => {
            check_constant_index(index, length, state);
            true
        }
        None => element.integer_slice,
    };
    (result, addressable)
}

pub(super) fn infer_statement(
    span: Span,
    target: &Expr,
    value: &Expr,
    state: &mut InferState<'_, '_>,
) -> (TypedStmtDraft, Vec<typed::DictRefId>) {
    let mut fixed_array_length = None;
    let mut writable_integer_slice = false;
    let mut array_is_borrowed = false;
    let mut borrowed_array_is_writable = false;
    let mut matrix_row = None;
    let mut sum_place = None;
    let mut is_map = false;
    let target_result = match &target.kind {
        ExprKind::Unary {
            operator: crate::parser::ast::UnaryOp::Deref,
            expr: place,
        } => {
            let inferred = infer_expr_with_state(place, state);
            let ty = state.solver.substitution().apply(&inferred.ty);
            let referent = super::super::algebraic_place::writable_sum(&ty, state.env);
            sum_place = referent
                .filter(|ty| super::super::algebraic_place::can_borrow(ty, state))
                .cloned();
            inferred
        }
        ExprKind::FieldAccess {
            target: receiver,
            field,
            static_access: false,
        } => {
            let inferred = infer_expr_with_state(receiver, state);
            if super::super::c_structs::is_pointer_value(&inferred, state) {
                let (operation, operands) =
                    super::super::c_structs::field_operation(receiver, field, Some(value));
                return store(span, operation, operands, inferred, state);
            }
            if field.name == "value" && storage_receiver(&inferred, "Slot", state) {
                return store(
                    span,
                    SLOT_SET,
                    vec![(**receiver).clone(), value.clone()],
                    inferred,
                    state,
                );
            }
            super::field_access::infer_with_receiver(target, Some(inferred), state)
        }
        ExprKind::Index {
            target: receiver,
            index,
        } => {
            let inferred = infer_expr_with_state(receiver, state);
            for (container, operation) in [("Buffer", BUFFER_SET), ("Table", TABLE_INSERT)] {
                if storage_receiver(&inferred, container, state) {
                    return store(
                        span,
                        operation,
                        vec![(**receiver).clone(), (**index).clone(), value.clone()],
                        inferred,
                        state,
                    );
                }
            }
            is_map = storage_receiver(&inferred, "Map", state);
            let element = element_place(receiver, &inferred, state);
            fixed_array_length = element.fixed_array_length;
            writable_integer_slice = element.writable_integer_slice;
            array_is_borrowed = element.array_is_borrowed;
            borrowed_array_is_writable = element.borrowed_array_is_writable;
            matrix_row = element.matrix_row;
            super::index::infer_with_receiver(target, Some(inferred), state)
        }
        _ => infer_expr_with_state(target, state),
    };
    let place = match &target.kind {
        ExprKind::Index { target: array, .. }
            if fixed_array_length.is_some() && !array_is_borrowed =>
        {
            matrix_row.map_or(array.as_ref(), |(base, _, _)| base)
        }
        _ => target,
    };
    let local_var = written_local(place, state);
    let expected = sum_place
        .clone()
        .unwrap_or_else(|| state.solver.substitution().apply(&target_result.ty));
    let mut value_result = super::propagate::site(value, Some(&expected), state);
    coerce_expected_literal(&mut value_result, &expected, state);
    match (&target.kind, fixed_array_length) {
        (ExprKind::Unary { .. }, _) if sum_place.is_some() => {}
        (ExprKind::Identifier(_) | ExprKind::FieldAccess { .. }, _) => {
            validate_assignment_target_mutability(target, state.env, state.violations);
        }
        (ExprKind::Index { index, .. }, Some(length))
            if local_var.is_some() || borrowed_array_is_writable =>
        {
            if let Some((_, row, rows)) = matrix_row {
                check_constant_index(row, rows, state);
            }
            check_constant_index(index, length, state);
        }
        (ExprKind::Index { .. }, _) if writable_integer_slice => {}
        (ExprKind::Index { .. }, _) => {
            let mut violation = TypecheckViolation::immutable_assignment(target.span, "要素");
            violation.code = "language.collection.immutable_assignment";
            violation.message = "配列・列の要素に `=` で直接書き込めません。".to_string();
            violation.notes = vec![ViolationNote::plain(
                "再代入する場合は `var` の束縛全体を置き換えてください。",
            )];
            if is_map {
                violation.message = "`Map` は不変なので、`[]` で書き込めません。".to_string();
                violation.notes = vec![ViolationNote::plain(
                    "`m = m.insert(k, v)` で新しい `Map` に置き換えるか、その場で書き換えられる `Table` を使ってください。",
                )];
            }
            state.violations.push(violation);
        }
        _ => {
            let mut violation = TypecheckViolation::immutable_assignment(target.span, "代入先");
            violation.code = "language.assignment.invalid_target";
            violation.message = "左辺は書き込み可能な場所を指定してください。".to_string();
            violation.notes.clear();
            state.violations.push(violation);
        }
    }
    unify_with_span(
        state.env,
        state.solver,
        expected.clone(),
        value_result.ty.clone(),
        value.span(),
        state.violations,
    );
    super::comparison::prepare_reference(
        &mut value_result,
        &expected,
        value.span.start as usize,
        0,
        state,
    );
    let mut dicts = target_result.dict_ref_ids.clone();
    dicts.extend_from_slice(&value_result.dict_ref_ids);
    (
        TypedStmtDraft {
            span,
            kind: TypedStmtKindDraft::Assign {
                target: Box::new(target_result),
                value: Box::new(value_result),
                local_var,
            },
        },
        dicts,
    )
}

/// 配列の中へ直接書き込める要素の型か。
fn writable_element(ty: &Type) -> bool {
    matches!(ty, Type::Builtin(builtin) if builtin.is_integer() || *builtin == BuiltinType::Float)
}

fn check_constant_index(index: &Expr, length: u64, state: &mut InferState<'_, '_>) {
    let value = match &index.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Int { value, .. },
        }) => Some(*value),
        ExprKind::Unary {
            operator: crate::parser::ast::UnaryOp::Neg,
            expr: operand,
        } => match &operand.kind {
            ExprKind::Literal(Literal {
                value: LiteralKind::Int { value, .. },
            }) => value.checked_neg(),
            _ => None,
        },
        _ => None,
    };
    if let Some(value) = value.filter(|value| *value < 0 || *value >= i128::from(length)) {
        let mut violation = TypecheckViolation::integer_constant_overflow(index.span, "Int");
        violation.code = "language.collection.index_out_of_bounds";
        violation.message = format!("添字 {value} は長さ {length} の配列の範囲外です。");
        state.violations.push(violation);
    }
}

fn store(
    span: Span,
    operation: &str,
    operands: Vec<Expr>,
    receiver: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> (TypedStmtDraft, Vec<typed::DictRefId>) {
    let call = super::call::infer_storage_call(operation, span, operands, receiver, state);
    let dicts = call.dict_ref_ids.clone();
    (
        TypedStmtDraft {
            span,
            kind: TypedStmtKindDraft::Expr {
                expr: Box::new(call),
            },
        },
        dicts,
    )
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Assign { target, value } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let (statement, dicts) = infer_statement(expr.span, target, value, state);
        let unit_expr = TypedExprDraft {
            span: expr.span,
            kind: TypedExprKindDraft::Literal(Literal {
                value: LiteralKind::Unit,
            }),
            ty: Type::builtin(BuiltinType::Unit),
            std_api_id: None,
            runtime_call_id: None,
            factory_layout: None,
            pending_assertion: None,
            dict_ref_ids: Vec::new(),
        };
        make_typed(
            expr,
            TypedExprKindDraft::Block {
                comptime: false,
                statements: vec![statement],
                tail: Some(Box::new(unit_expr)),
                defers: Vec::new(),
            },
            Type::builtin(BuiltinType::Unit),
            dicts,
        )
    }
}
