//! Infers unary expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    expand_type_aliases, infer_expr_with_expected, infer_expr_with_state, make_typed,
    operator_traits, typed, unify_with_span, BuiltinType, Constraint, Expr, ExprKind, Ident,
    InferState, IntBase, Literal, LiteralKind, Type, TypedExprDraft, TypedExprKindDraft, UnaryOp,
};
use super::binary::overload;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    outer_expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Unary {
        operator,
        expr: inner,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let result = if matches!(operator, UnaryOp::BitNot) {
            infer_expr_with_expected(inner, outer_expected, state)
        } else {
            infer_expr_with_state(inner, state)
        };
        if let (
            UnaryOp::Neg,
            ExprKind::Literal(Literal {
                value: LiteralKind::Int { value, raw, base },
            }),
        ) = (operator, &inner.kind)
        {
            let value = LiteralKind::Int {
                value: -*value,
                raw: format!("-{raw}"),
                base: base.clone(),
            };
            return make_typed(
                expr,
                TypedExprKindDraft::Literal(Literal { value }),
                Type::builtin(BuiltinType::Int),
                Vec::new(),
            );
        }
        let result = if matches!(operator, UnaryOp::Neg) {
            let mut operands = [result];
            if let Some(call) =
                overload::resolve(expr.span, operator_traits::NEG, "-", &mut operands, state)
            {
                return call;
            }
            if let Some(failed) =
                overload::reject(expr.span, operator_traits::NEG, "-", &operands, state)
            {
                return failed;
            }
            let [result] = operands;
            result
        } else {
            result
        };
        let deref_element_ty =
            (matches!(operator, UnaryOp::Deref)).then(|| state.var_gen.fresh_type());
        let expected = match operator {
            UnaryOp::Not => Type::builtin(BuiltinType::Bool),
            UnaryOp::BitNot => {
                let ty = expand_type_aliases(
                    &state.solver.substitution().apply(&result.ty),
                    state.env,
                    state.violations,
                );
                match &ty {
                    Type::Builtin(builtin)
                        if builtin.is_signed_integer() || builtin.is_unsigned_integer() =>
                    {
                        ty
                    }
                    _ => Type::builtin(BuiltinType::Int),
                }
            }
            UnaryOp::Neg => match &result.ty {
                Type::Builtin(builtin) if builtin.is_signed_integer() || builtin.is_float() => {
                    Type::builtin(*builtin)
                }
                _ => Type::builtin(BuiltinType::Int),
            },
            UnaryOp::Deref => Type::app(
                "Box",
                vec![deref_element_ty
                    .clone()
                    .expect("deref element type should exist")],
            ),
            UnaryOp::Custom(_) => result.ty.clone(),
        };
        state.stats.constraints += 1;
        state.metrics.record_constraint("unary.operand");
        state
            .constraints
            .push(Constraint::equal(result.ty.clone(), expected.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            expected.clone(),
            result.ty.clone(),
            result.span,
            state.violations,
        );
        let ty = match operator {
            UnaryOp::Deref => state
                .solver
                .substitution()
                .apply(&deref_element_ty.expect("deref element type should exist")),
            _ => state.solver.substitution().apply(&expected),
        };
        match operator {
            UnaryOp::Neg => {
                let value = if matches!(&ty, Type::Builtin(builtin) if builtin.is_float()) {
                    // Subtracting from negative zero also negates the operand's zero sign under round-to-nearest, ties-to-even.
                    LiteralKind::Float { raw: "-0.0".into() }
                } else {
                    LiteralKind::Int {
                        value: 0,
                        raw: "0".into(),
                        base: IntBase::Base10,
                    }
                };
                let zero_literal = Literal { value };
                let zero_expr = TypedExprDraft {
                    span: expr.span,
                    kind: TypedExprKindDraft::Literal(zero_literal),
                    ty: expected.clone(),
                    std_api_id: None,
                    runtime_call_id: None,
                    factory_layout: None,
                    pending_assertion: None,
                    dict_ref_ids: Vec::new(),
                };
                make_typed(
                    expr,
                    TypedExprKindDraft::Binary {
                        operator: "-".into(),
                        left: Box::new(zero_expr),
                        right: Box::new(result),
                    },
                    ty,
                    Vec::new(),
                )
            }
            UnaryOp::Not => {
                let false_literal = Literal {
                    value: LiteralKind::Bool { value: false },
                };
                let false_expr = TypedExprDraft {
                    span: expr.span,
                    kind: TypedExprKindDraft::Literal(false_literal),
                    ty: Type::builtin(BuiltinType::Bool),
                    std_api_id: None,
                    runtime_call_id: None,
                    factory_layout: None,
                    pending_assertion: None,
                    dict_ref_ids: Vec::new(),
                };
                make_typed(
                    expr,
                    TypedExprKindDraft::Binary {
                        operator: "==".into(),
                        left: Box::new(result),
                        right: Box::new(false_expr),
                    },
                    ty,
                    Vec::new(),
                )
            }
            UnaryOp::BitNot => {
                let placeholder = make_typed(
                    expr,
                    TypedExprKindDraft::Literal(Literal {
                        value: LiteralKind::Int {
                            value: 0,
                            raw: "0".into(),
                            base: IntBase::Base10,
                        },
                    }),
                    Type::builtin(BuiltinType::Int),
                    Vec::new(),
                );
                make_typed(
                    expr,
                    TypedExprKindDraft::Binary {
                        operator: "~".into(),
                        left: Box::new(result),
                        right: Box::new(placeholder),
                    },
                    ty,
                    Vec::new(),
                )
            }
            UnaryOp::Deref => {
                // Dereference is the consuming spelling of `Box.unbox`. Keep it as a
                // typed call so MIR/backend ownership lowering cannot lose the operand.
                let callee = TypedExprDraft {
                    span: expr.span,
                    kind: TypedExprKindDraft::Identifier {
                        ident: Ident {
                            name: "Box.unbox".into(),
                            span: expr.span,
                        },
                    },
                    ty: Type::arrow(vec![result.ty.clone()], ty.clone()),
                    std_api_id: None,
                    runtime_call_id: None,
                    factory_layout: None,
                    pending_assertion: None,
                    dict_ref_ids: Vec::new(),
                };
                make_typed(
                    expr,
                    TypedExprKindDraft::Call {
                        callee: Box::new(callee),
                        args: vec![result.clone()],
                        qualified: Some(typed::QualifiedCall {
                            kind: typed::QualifiedCallKind::TypeMethod,
                            owner: Some("Box".into()),
                            name: Some("unbox".into()),
                            impl_id: Some("Box".into()),
                            witness: None,
                            identity: Some(Box::new(typed::ResolvedCallIdentity {
                                owner_kind: typed::ResolvedOwnerKind::Type,
                                package_id: "builtin".into(),
                                def_id: "Box.unbox".into(),
                                declaring_trait_id: None,
                                trait_arguments: Vec::new(),
                                self_type: Some(result.ty.identity_label()),
                                witness_id: Some("Box".into()),
                                item_kind: typed::ResolvedItemKind::ReceiverMethod,
                            })),
                            evaluation: Some(Box::new(typed::CallEvaluationPlan {
                                receiver_evaluations: 1,
                                argument_order: vec![0],
                            })),
                        }),
                        resolved_function: None,
                        extern_binding: None,
                        invoked_latent_effects: Vec::new(),
                        invocation_types: Vec::new(),
                        evaluation_order: Vec::new(),
                        is_constructor: false,
                    },
                    ty,
                    result.dict_ref_ids.clone(),
                )
            }
            UnaryOp::Custom(_) => make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                ty,
                result.dict_ref_ids.clone(),
            ),
        }
    }
}
