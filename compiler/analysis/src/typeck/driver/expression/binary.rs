//! Infers binary expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    coerce_numeric_literal, combine_numeric_types, expand_type_aliases, infer_expr_with_expected,
    infer_expr_with_state, lookup_type_decl_with_qualified_fallback, make_typed,
    read_borrowed_string, unify_with_span, BinaryOp, BuiltinType, Constraint, Expr, ExprKind,
    InferState, Span, StdApiId, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use reml_contracts::float_math::complex::{
    Operation as ComplexOperation, TYPE_NAME as COMPLEX_TYPE,
};

mod complex;

// 複合代入の左辺は構文解析時に一度だけ評価して保存される。
fn compound_left(left: &Expr) -> bool {
    matches!(&left.kind, ExprKind::Identifier(id) if id.name.starts_with("$assign$"))
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Binary {
        operator,
        left,
        right,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    if matches!(
        operator,
        BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::Pow
    ) {
        return infer_integer_or_power(expr, operator, left, right, expected, state);
    }
    {
        state.metrics.record_binary_expr();
        let mut left_result = infer_expr_with_state(left, state);
        let mut right_result = if compound_left(left) {
            super::propagate::site(right, None, state)
        } else {
            infer_expr_with_state(right, state)
        };
        read_borrowed_string(&mut left_result, state.solver);
        read_borrowed_string(&mut right_result, state.solver);
        if matches!(left_result.kind, TypedExprKindDraft::Literal(_)) {
            let expected = state.solver.substitution().apply(&right_result.ty);
            let expected = expand_type_aliases(&expected, state.env, state.violations);
            coerce_numeric_literal(&mut left_result, &expected);
        } else if matches!(right_result.kind, TypedExprKindDraft::Literal(_)) {
            let expected = state.solver.substitution().apply(&left_result.ty);
            let expected = expand_type_aliases(&expected, state.env, state.violations);
            coerce_numeric_literal(&mut right_result, &expected);
        }
        let complex_ty = Type::app(COMPLEX_TYPE, Vec::new());
        if matches!(operator, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul) {
            let left_ty = state.solver.substitution().apply(&left_result.ty);
            let right_ty = state.solver.substitution().apply(&right_result.ty);
            if matches!(left_ty, Type::App { .. }) || matches!(right_ty, Type::App { .. }) {
                let left_ty = expand_type_aliases(&left_ty, state.env, state.violations);
                let right_ty = expand_type_aliases(&right_ty, state.env, state.violations);
                let float_ty = Type::builtin(BuiltinType::Float);
                let complex_on_left = left_ty == complex_ty && right_ty == float_ty;
                if complex_on_left || (left_ty == float_ty && right_ty == complex_ty) {
                    return complex::mixed(
                        expr,
                        operator,
                        left_result,
                        right_result,
                        complex_on_left,
                    );
                }
            }
        }
        state.stats.constraints += 1;
        state.metrics.record_constraint("binary.operands");
        state.constraints.push(Constraint::equal(
            left_result.ty.clone(),
            right_result.ty.clone(),
        ));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            left_result.ty.clone(),
            right_result.ty.clone(),
            expr.span(),
            state.violations,
        );
        let left_ty = state.solver.substitution().apply(&left_result.ty);
        let right_ty = state.solver.substitution().apply(&right_result.ty);
        let is_complex = |ty: &Type, state: &mut InferState<'_, '_>| {
            matches!(ty, Type::App { .. })
                && expand_type_aliases(ty, state.env, state.violations) == complex_ty
        };
        if is_complex(&left_ty, state) && is_complex(&right_ty, state) {
            let operation = match operator {
                BinaryOp::Add => Some(ComplexOperation::Add),
                BinaryOp::Sub => Some(ComplexOperation::Sub),
                BinaryOp::Mul => Some(ComplexOperation::Mul),
                _ => None,
            };
            if let Some(operation) = operation {
                let path = operation.path();
                let signature = Type::arrow(vec![complex_ty.clone(); 2], complex_ty.clone());
                let mut callee =
                    super::comparison::identifier(expr.span, path, signature, Vec::new());
                callee.std_api_id = Some(StdApiId::from_canonical_path(path));
                return super::comparison::invoke(
                    callee,
                    vec![left_result, right_result],
                    complex_ty,
                );
            }
            let mut violation = TypecheckViolation::type_mismatch(
                expr.span,
                Type::builtin(BuiltinType::Float),
                complex_ty,
                matches!(operator, BinaryOp::Div).then(|| {
                    "複素数の除算には `std.math.complex.checked_div` を使ってください。".into()
                }),
            );
            violation.message = format!(
                "演算子 `{}` は `Complex` に適用できません。",
                operator.symbol()
            );
            state.violations.push(violation);
        }
        if matches!(operator, BinaryOp::Eq | BinaryOp::Ne) {
            if let Some(comparison) = super::comparison::operator(
                expr,
                operator,
                &left_ty,
                [&left_result, &right_result],
                state,
            ) {
                return comparison;
            }
            // Lowering compares records by their fields, and it does not know a source declaration.
            // Standard records keep their names, which select the native field order.
            for operand in [&mut left_result, &mut right_result] {
                let operand_ty = state.solver.substitution().apply(&operand.ty);
                let Type::App { constructor, .. } = &operand_ty else {
                    continue;
                };
                let declared_in_source =
                    lookup_type_decl_with_qualified_fallback(state.env, constructor)
                        .is_some_and(|declaration| declaration.span != Span::default());
                if declared_in_source {
                    let shape = expand_type_aliases(&operand_ty, state.env, state.violations);
                    if matches!(shape, Type::Record { .. }) {
                        operand.ty = shape;
                    }
                }
            }
        }
        if matches!(operator, BinaryOp::And | BinaryOp::Or) {
            let bool_ty = Type::builtin(BuiltinType::Bool);
            state.stats.constraints += 2;
            state.metrics.record_constraint("binary.logical");
            state
                .constraints
                .push(Constraint::equal(left_result.ty.clone(), bool_ty.clone()));
            state
                .constraints
                .push(Constraint::equal(right_result.ty.clone(), bool_ty.clone()));
            state.metrics.record_unify_call();
            unify_with_span(
                state.env,
                state.solver,
                bool_ty.clone(),
                left_result.ty.clone(),
                left_result.span,
                state.violations,
            );
            state.metrics.record_unify_call();
            unify_with_span(
                state.env,
                state.solver,
                bool_ty,
                right_result.ty.clone(),
                right_result.span,
                state.violations,
            );
        }
        let ty = match operator {
            BinaryOp::Custom(symbol) if symbol == ".." => Type::app("Range", vec![left_ty.clone()]),
            BinaryOp::Custom(symbol) if symbol == "..=" => {
                Type::app("RangeInclusive", vec![left_ty.clone()])
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                let left = expand_type_aliases(&left_ty, state.env, state.violations);
                let right = expand_type_aliases(&right_ty, state.env, state.violations);
                if matches!(operator, BinaryOp::Add)
                    && left == Type::builtin(BuiltinType::Str)
                    && right == Type::builtin(BuiltinType::Str)
                {
                    Type::builtin(BuiltinType::Str)
                } else {
                    combine_numeric_types(&left, &right)
                }
            }
            BinaryOp::And | BinaryOp::Or => Type::builtin(BuiltinType::Bool),
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => Type::builtin(BuiltinType::Bool),
            _ => combine_numeric_types(&left_ty, &right_ty),
        };
        make_typed(
            expr,
            TypedExprKindDraft::Binary {
                operator: operator.symbol().to_string(),
                left: Box::new(left_result),
                right: Box::new(right_result),
            },
            ty,
            Vec::new(),
        )
    }
}

fn infer_integer_or_power(
    expr: &Expr,
    operator: &BinaryOp,
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    state.metrics.record_binary_expr();
    let int = Type::builtin(BuiltinType::Int);
    let bitwise = matches!(
        operator,
        BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor
    );
    let power = matches!(operator, BinaryOp::Pow);
    let compound = compound_left(left);
    let mut left = infer_expr_with_expected(left, expected, state);
    let resolved = |ty: &Type, state: &mut InferState<'_, '_>| {
        let ty = state.solver.substitution().apply(ty);
        expand_type_aliases(&ty, state.env, state.violations)
    };
    let mut left_ty = resolved(&left.ty, state);
    let mut right = if compound {
        super::propagate::site(right, bitwise.then_some(&left_ty), state)
    } else {
        infer_expr_with_expected(right, bitwise.then_some(&left_ty), state)
    };
    let mut right_ty = resolved(&right.ty, state);
    let integer = |ty: &Type| matches!(ty, Type::Builtin(builtin) if builtin.is_signed_integer() || builtin.is_unsigned_integer());
    let float = |ty: &Type| matches!(ty, Type::Builtin(builtin) if builtin.is_float());
    if expected.is_none()
        && matches!(left.kind, TypedExprKindDraft::Literal(_))
        && (bitwise || power && float(&left_ty) && float(&right_ty))
    {
        coerce_numeric_literal(&mut left, &right_ty);
        left_ty = resolved(&left.ty, state);
    }
    if bitwise {
        coerce_numeric_literal(&mut right, &left_ty);
        right_ty = resolved(&right.ty, state);
    }

    if !(integer(&left_ty) || power && float(&left_ty)) {
        unify_with_span(
            state.env,
            state.solver,
            int.clone(),
            left_ty.clone(),
            left.span,
            state.violations,
        );
        left_ty = int.clone();
    }
    if power && float(&left_ty) && float(&right_ty) {
        coerce_numeric_literal(&mut right, &left_ty);
        right_ty = resolved(&right.ty, state);
    }
    let right_expected = if bitwise || power && float(&left_ty) && float(&right_ty) {
        left_ty.clone()
    } else {
        int
    };
    unify_with_span(
        state.env,
        state.solver,
        right_expected,
        right_ty,
        right.span,
        state.violations,
    );
    make_typed(
        expr,
        TypedExprKindDraft::Binary {
            operator: operator.symbol().to_string(),
            left: Box::new(left),
            right: Box::new(right),
        },
        left_ty,
        Vec::new(),
    )
}
