//! Infers field access expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    attach_std_api_id, constructor_type_from_binding, core_constructors,
    declared_record_field_type, expand_type_aliases, infer_expr_with_state, is_nominal_record_type,
    is_private_sum_type, is_value_member, lookup_qualified_type_constructor,
    lookup_type_decl_with_qualified_fallback, make_typed, normalize_builtin_member_alias,
    render_qualified_access, type_from_annotation, unresolved_source_namespace_member,
    unresolved_std_namespace_member, warn_deprecated_alias, BuiltinType, Expr, ExprKind, Ident,
    InferState, Type, TypeDeclKind, TypeEnv, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};
use crate::parser::ast::TypeDeclBody;
use reml_contracts::stdlib_api::moved_library_path;

mod builder_fields;
pub(super) mod settled;
mod structural_fields;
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
    let ExprKind::FieldAccess {
        target,
        field,
        static_access,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let value_member = is_value_member(expr, state.env);
        let qualified = if value_member {
            None
        } else {
            render_qualified_access(expr)
        };
        if let Some(qualified) = qualified.as_ref() {
            if let Some(moved) = moved_library_path(qualified) {
                // `a.b.c` は、`a.b` を調べた後にもう一度ここへ来ることがある。
                if !state.violations.iter().any(|violation| {
                    violation.code == "language.module.moved"
                        && violation.span.is_some_and(|span| span.start == expr.span.start)
                }) {
                    state
                        .violations
                        .push(TypecheckViolation::library_module_moved(
                            expr.span, qualified, &moved,
                        ));
                }
                return make_typed(
                    expr,
                    TypedExprKindDraft::Unknown,
                    state.var_gen.fresh_type(),
                    Vec::new(),
                );
            }
            if let Some(binding) =
                lookup_qualified_type_constructor(state.env, qualified.as_str(), *static_access)
            {
                state
                    .env
                    .record_editor_constructor_reference(expr.span, qualified, binding);
                if !static_access {
                    warn_deprecated_alias(
                        state.violations,
                        expr.span,
                        qualified,
                        state.env.lookup_type_constructor_surface(qualified),
                    );
                }
                let ty = constructor_type_from_binding(
                    binding,
                    state.var_gen,
                    state.env,
                    state.violations,
                );
                let ty = state.solver.substitution().apply(&ty);
                if core_constructors::lookup(state.env, qualified)
                    .is_some_and(|core| std::ptr::eq(core, binding))
                {
                    return core_constructors::value(expr, binding, ty, false);
                }
                let newtype = state.env.lookup_type_decl(&binding.parent).is_some_and(|decl| {
                    matches!(decl.kind, super::super::TypeDeclKind::Newtype)
                });
                return core_constructors::value(expr, binding, ty, newtype);
            }
        }
        if let Some(member) = unresolved_std_namespace_member(expr, state.env) {
            state
                .violations
                .push(TypecheckViolation::value_unresolved_ident(
                    field.span, &member,
                ));
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                state.var_gen.fresh_type(),
                Vec::new(),
            );
        }
        let canonical =
            qualified.map(|path| normalize_builtin_member_alias(&path, state.env).unwrap_or(path));
        let source_binding = canonical
            .as_deref()
            .is_some_and(|path| state.env.lookup_source(path).is_some());
        if let Some(owner) = (!value_member)
            .then(|| render_qualified_access(target))
            .flatten()
        {
            if !source_binding
                && state.env.lookup_source(&owner).is_none()
                && lookup_type_decl_with_qualified_fallback(state.env, &owner).is_some_and(
                    |binding| {
                        binding.kind == TypeDeclKind::Sum
                            || matches!(
                                &binding.body,
                                Some(TypeDeclBody::Alias { ty })
                                    if type_from_annotation(ty, None, state.env, &mut Vec::new())
                                        .is_some_and(|ty| is_private_sum_type(&ty, state.env))
                            )
                            || core_constructors::is_core_owner(state.env, &owner)
                    },
                )
            {
                state
                    .violations
                    .push(TypecheckViolation::value_unresolved_ident(
                        field.span,
                        &format!("{owner}.{}", field.name),
                    ));
                return make_typed(
                    expr,
                    TypedExprKindDraft::Unknown,
                    Type::builtin(BuiltinType::Unknown),
                    Vec::new(),
                );
            }
        }
        if matches!(target.kind, ExprKind::Identifier(_)) {
            if let Some(member) = unresolved_source_namespace_member(expr, state.env) {
                let violation =
                    TypecheckViolation::cfg_excluded_name(field.span, &member, state.env)
                        .unwrap_or_else(|| {
                            TypecheckViolation::module_item_unresolved(field.span, &member)
                        });
                state.violations.push(violation);
                return make_typed(
                    expr,
                    TypedExprKindDraft::Unknown,
                    Type::builtin(BuiltinType::Unknown),
                    Vec::new(),
                );
            }
        }
        // 名前空間で解決した項目は、途中の名前空間を値として評価せず参照できる。
        if let Some(canonical) = canonical {
            if let Some(binding) = state.env.lookup_source(&canonical) {
                if let Some(value) = super::super::comptime::reference(expr, binding) {
                    return value;
                }
                if !binding.imported {
                    warn_deprecated_alias(
                        state.violations,
                        expr.span,
                        &canonical,
                        state.env.lookup_surface_metadata(&canonical),
                    );
                }
                let ty = binding.scheme.instantiate(state.var_gen);
                let mut ty = state.solver.substitution().apply(&ty);
                if let Some(kind) = super::extern_function_value(
                    state.env,
                    state.violations,
                    &canonical,
                    expr.span,
                    &mut ty,
                ) {
                    return make_typed(expr, kind, ty, Vec::new());
                }
                let kind = TypedExprKindDraft::Identifier {
                    ident: Ident {
                        name: canonical.clone(),
                        span: expr.span,
                    },
                };
                let typed = make_typed(expr, kind, ty, Vec::new());
                return attach_std_api_id(typed, state.env, canonical.as_str());
            }
        }
        // 型名だけの式には型がないので、解決できないメンバーをここで拒否する。
        if let ExprKind::Identifier(owner) = &target.kind {
            if !value_member
                && state.env.lookup_type_decl(&owner.name).is_some()
                && state
                    .env
                    .lookup(&format!("{}.{}", owner.name, field.name))
                    .is_none()
            {
                state
                    .violations
                    .push(TypecheckViolation::value_unresolved_ident(
                        field.span,
                        &format!("{}.{}", owner.name, field.name),
                    ));
                return make_typed(
                    expr,
                    TypedExprKindDraft::Unknown,
                    state.var_gen.fresh_type(),
                    Vec::new(),
                );
            }
        }
        let mut target_result = receiver.unwrap_or_else(|| infer_expr_with_state(target, state));
        if !static_access && super::super::c_structs::is_pointer_value(&target_result, state) {
            let (operation, operands) = super::super::c_structs::field_operation(target, field, None);
            return super::call::infer_storage_call(
                operation,
                expr.span,
                operands,
                target_result,
                state,
            );
        }
        if field.name == "value"
            && !static_access
            && super::assign::storage_receiver(&target_result, "Slot", state)
        {
            return super::call::infer_storage_call(
                reml_contracts::stdlib::v3::SLOT_GET,
                expr.span,
                vec![(**target).clone()],
                target_result,
                state,
            );
        }
        let target_ty = state.solver.substitution().apply(&target_result.ty);
        let sequence = match &target_ty {
            Type::Ref { target, .. } => target.as_ref(),
            ty => ty,
        };
        if !static_access
            && field.name == "len"
            && matches!(sequence, Type::FixedArray { .. } | Type::Slice { .. })
        {
            return make_typed(
                expr,
                TypedExprKindDraft::FieldAccess {
                    target: Box::new(target_result),
                    field: field.clone(),
                },
                Type::builtin(BuiltinType::Int),
                Vec::new(),
            );
        }
        state.env.record_editor_c_struct_fields(field, &target_ty);
        let is_security_policy = if field.name == "allow_traversal" {
            let policy_shape = expand_type_aliases(
                &Type::app("SecurityPolicy", Vec::new()),
                state.env,
                state.violations,
            );
            target_ty == policy_shape
                || matches!(
                    &target_ty,
                    Type::App { constructor, .. }
                        if constructor.rsplit('.').next() == Some("SecurityPolicy")
                )
        } else {
            false
        };
        let canonical_field = if is_security_policy {
            state
                .violations
                .push(TypecheckViolation::deprecated_stdlib_field(
                    field.span,
                    "SecurityPolicy",
                    "allow_traversal",
                    "allow_relative",
                ));
            Ident {
                name: "allow_relative".to_string(),
                span: field.span,
            }
        } else {
            field.clone()
        };
        let record_shape = expand_type_aliases(sequence, state.env, state.violations);
        let structural_record = matches!(record_shape, Type::Record { .. });
        let field_target = if structural_record && matches!(target_ty, Type::Ref { .. }) {
            &record_shape
        } else if is_c_struct(sequence, state.env) {
            sequence
        } else {
            &target_ty
        };
        if let Some(field_ty) = declared_record_field_type(
            field_target,
            canonical_field.name.as_str(),
            state.env,
            state.violations,
        ) {
            let mut field_ty = state.solver.substitution().apply(&field_ty);
            if structural_record {
                let resolved = expand_type_aliases(&field_ty, state.env, state.violations);
                // 別名のままでは、実行側が値の所有を判断できない。
                field_ty = resolved.clone();
                if super::super::immutable::can_copy(&resolved, state) {
                    mark_record_read(&mut target_result, state);
                } else if matches!(target_ty, Type::Ref { .. }) {
                    if matches!(&resolved, Type::Record { .. })
                        || matches!(&resolved, Type::App { constructor, .. }
                            if matches!(constructor.as_str(), "Buffer" | "Slot" | "Queue" | "ReadView" | "Table"))
                    {
                        field_ty = Type::reference(resolved, false);
                    } else if !super::super::immutable::can_share(&resolved, state) {
                        state.violations.push(TypecheckViolation::unique_ownership(
                            field.span,
                            "ownership.storage.borrowed_field_requires_copy",
                            "借用レコードからこのフィールドの所有権を取り出せません。",
                            Vec::new(),
                        ));
                    }
                }
                if matches!(
                    target_result.kind,
                    TypedExprKindDraft::Identifier { .. } | TypedExprKindDraft::FieldAccess { .. }
                ) {
                    let ty = state.solver.substitution().apply(&target_result.ty);
                    if let Some(shape) =
                        super::super::immutable::shared_record_shape(&ty, state.env, |shape| {
                            super::super::immutable::can_share(shape, state)
                        })
                    {
                        target_result.ty = shape;
                    }
                }
            }
            return make_typed(
                expr,
                TypedExprKindDraft::FieldAccess {
                    target: Box::new(target_result),
                    field: canonical_field,
                },
                field_ty,
                Vec::new(),
            );
        }
        if !static_access
            && state.env.has_prop_named(&field.name)
            && super::super::props::is_receiver_prop(&target_ty, &field.name, state)
        {
            return super::call::infer_property(expr, target_result, state);
        }
        let private_zoned_local = field.name == "local"
            && matches!(&target_ty, Type::App { constructor, .. } if constructor.as_str() == "ZonedDateTime")
            && state
                .env
                .lookup_type_decl("ZonedDateTime")
                .is_some_and(|binding| binding.kind == TypeDeclKind::Opaque);
        if is_nominal_record_type(&target_ty, state.env) || private_zoned_local {
            state
                .violations
                .push(TypecheckViolation::value_unknown_member(
                    field.span,
                    &target_ty.source_display().to_string(),
                    &field.name,
                ));
            return make_typed(
                expr,
                TypedExprKindDraft::FieldAccess {
                    target: Box::new(target_result),
                    field: field.clone(),
                },
                state.var_gen.fresh_type(),
                Vec::new(),
            );
        }
        if let Some(result_ty) = builder_fields::result_type(&target_ty, field, state.var_gen) {
            return make_typed(
                expr,
                TypedExprKindDraft::FieldAccess {
                    target: Box::new(target_result),
                    field: field.clone(),
                },
                state.solver.substitution().apply(&result_ty),
                Vec::new(),
            );
        }
        let receiver_ty = target_ty.clone();
        let result_ty = structural_fields::result_type(
            field,
            &target_result,
            target_ty,
            structural_fields::StructuralFieldState {
                env: state.env,
                var_gen: state.var_gen,
                solver: state.solver,
                constraints: state.constraints,
                stats: state.stats,
                metrics: state.metrics,
                violations: state.violations,
            },
        );
        settled::record(field, &receiver_ty, &result_ty, state);
        make_typed(
            expr,
            TypedExprKindDraft::FieldAccess {
                target: Box::new(target_result),
                field: canonical_field,
            },
            state.solver.substitution().apply(&result_ty),
            Vec::new(),
        )
    }
}

fn is_c_struct(ty: &Type, env: &TypeEnv) -> bool {
    matches!(ty, Type::App { constructor, .. }
        if lookup_type_decl_with_qualified_fallback(env, constructor)
            .is_some_and(|declaration| declaration.kind == TypeDeclKind::CStruct))
}

/// Copy フィールドを読むときは、元の束縛と途中のフィールドを移動しない。
fn mark_record_read(expr: &mut TypedExprDraft, state: &mut InferState<'_, '_>) {
    let ty = state.solver.substitution().apply(&expr.ty);
    let shape = expand_type_aliases(&ty, state.env, state.violations);
    if !matches!(shape, Type::Record { .. }) {
        return;
    }
    match &mut expr.kind {
        TypedExprKindDraft::Identifier { .. } => {}
        TypedExprKindDraft::FieldAccess { target, .. } => mark_record_read(target, state),
        _ => return,
    }
    expr.ty = Type::reference(shape, false);
}
