//! Resolves method, trait, and receiver dispatch using solver proofs and declaration identities.
use super::super::super::{
    declared_record_field_type, explicit_trait_head_matches, filter_trait_candidates_by_arguments,
    filter_trait_candidates_by_return_type, impl_target_label_from_type, infer_expr_boxed,
    inherent_function_has_receiver, is_builtin_structural_receiver_method,
    lookup_trait_method_return_type, normalize_impl_target_for_match,
    read_borrowed_receiver, read_borrowed_string, resolve_prelude_receiver_method, resolve_trait_associated_item, resolve_trait_method_by_name,
    resolve_trait_method_impl, stream_borrow, trait_method_has_receiver, trait_solver_failure_from_blocked, type_is_stringifiable, typed,
    unify_with_span, BuiltinType, ConstraintSolver, Expr, FunctionContext, Ident, InferState, Span,
    TraitMethodImpl, Type, TypeEnv, TypecheckViolation, TypedExprDraft,
};
use super::syntax::CallSyntax;
pub(super) struct DispatchOutcome {
    pub(super) qualified_call: Option<typed::QualifiedCall>,
    pub(super) desugared_callee: Option<Expr>,
    pub(super) resolved_impl: Option<Box<TraitMethodImpl>>,
    pub(super) resolved_receiver_ty: Option<Type>,
    pub(super) dict_dispatch_call: bool,
    pub(super) dict_dispatch_return: Option<Type>,
    pub(super) trait_resolution_failed: bool,
    /// 同じトレイトの実装が複数あり、残りの引数の型で選ぶ必要がある。
    pub(super) select_by_arguments: bool,
}
// Keep boxing TypedExprDraft to limit the size of recursive stack frames.
#[allow(clippy::vec_box)]
pub(super) fn resolve(
    expr: &Expr,
    callee: &Expr,
    syntax: CallSyntax,
    expanded_args: &mut Vec<Expr>,
    typed_args: &mut Vec<Box<TypedExprDraft>>,
    explicit_witness: (Option<Type>, Vec<Type>),
    member: Option<Box<TypedExprDraft>>,
    state: &mut InferState<'_, '_>,
) -> DispatchOutcome {
    let CallSyntax {
        qualified_call,
        desugared_callee,
        method_call,
        receiver_method_call,
    } = syntax;
    let (explicit_witness_target, explicit_witness_arguments) = explicit_witness;
    let mut outcome = DispatchOutcome {
        qualified_call,
        desugared_callee,
        resolved_impl: None,
        resolved_receiver_ty: None,
        dict_dispatch_call: false,
        dict_dispatch_return: None,
        trait_resolution_failed: false,
        select_by_arguments: false,
    };
    if let Some(method) = method_call.as_ref() {
        resolve_method(
            callee,
            method,
            expanded_args,
            typed_args,
            &mut outcome,
            MethodState {
                env: state.env,
                solver: state.solver,
                violations: state.violations,
                context: state.context,
            },
        );
    } else if let Some(receiver) = receiver_method_call.as_ref() {
        resolve_receiver(expr, callee, receiver, typed_args, &mut outcome, member, state);
    } else {
        resolve_qualified(
            expr,
            callee,
            typed_args,
            (&explicit_witness_target, &explicit_witness_arguments),
            &mut outcome,
            QualifiedState {
                env: state.env,
                solver: state.solver,
                violations: state.violations,
                context: state.context,
            },
        );
    }
    outcome
}
/// レシーバーだけでは決まらなかった実装を、型を推論した引数から選ぶ。
#[allow(clippy::vec_box)]
pub(super) fn select_by_arguments(
    expr: &Expr,
    callee: &Expr,
    typed_args: &[Box<TypedExprDraft>],
    outcome: &mut DispatchOutcome,
    state: &mut InferState<'_, '_>,
) {
    resolve_qualified(
        expr,
        callee,
        typed_args,
        (&None, &[]),
        outcome,
        QualifiedState {
            env: state.env,
            solver: state.solver,
            violations: state.violations,
            context: state.context,
        },
    );
}
pub(super) struct MethodState<'a, 'ctx> {
    pub(super) env: &'a TypeEnv,
    pub(super) solver: &'a ConstraintSolver,
    pub(super) violations: &'a mut Vec<TypecheckViolation>,
    pub(super) context: FunctionContext<'ctx>,
}
struct QualifiedState<'a, 'ctx> {
    env: &'a TypeEnv,
    solver: &'a mut ConstraintSolver,
    violations: &'a mut Vec<TypecheckViolation>,
    context: FunctionContext<'ctx>,
}

#[allow(clippy::vec_box)] // Keep the recursive TypedExprDraft boxed.
fn resolve_method(
    callee: &Expr,
    method_call: &(Expr, String, Span),
    expanded_args: &mut Vec<Expr>,
    typed_args: &mut Vec<Box<TypedExprDraft>>,
    outcome: &mut DispatchOutcome,
    state: MethodState<'_, '_>,
) {
    let MethodState {
        env,
        solver,
        violations,
        context,
    } = state;
    let (_, method_name, method_span) = method_call;
    if stream_borrow::is_method(method_name) {
        if let Some(receiver) = typed_args.first_mut() {
            stream_borrow::read(receiver, env, context, solver);
        }
    }
    // `&self` の中から呼べるよう、参照の型そのものへの実装がなければ参照先で解決する。
    let property = env.has_prop_named(method_name);
    let receiver_type = |ty: Type| {
        let referent = super::super::super::pattern_referent(&ty);
        if *referent != ty
            && (property
                || resolve_trait_method_by_name(
                    context.trait_method_impls,
                    method_name,
                    &ty,
                    context,
                    env,
                    solver.substitution(),
                )
                .0
                .is_empty())
        {
            referent.clone()
        } else {
            ty
        }
    };
    if let Some(first_arg) = typed_args.first() {
        let receiver = receiver_type(solver.substitution().apply(&first_arg.ty));
        if resolve_generic_method(
            &receiver, method_name, *method_span, outcome,
            MethodState { env, solver, violations, context },
        ) {
            return;
        }
    }
    let DispatchOutcome {
        qualified_call,
        desugared_callee,
        resolved_impl,
        resolved_receiver_ty,
        trait_resolution_failed,
        select_by_arguments,
        ..
    } = outcome;
    if let Some(first_arg) = typed_args.first() {
        let resolved = receiver_type(solver.substitution().apply(&first_arg.ty));
        if let Some(target_label) = impl_target_label_from_type(&resolved) {
            let (candidates, blocked, traits) = resolve_trait_method_by_name(
                context.trait_method_impls,
                method_name.as_str(),
                &resolved,
                context,
                env,
                solver.substitution(),
            );
            if candidates.is_empty() {
                match inherent_receiver_symbol(env, &resolved, method_name) {
                    Ok(Some(symbol)) => {
                        if declared_record_field_type(&resolved, method_name, env, violations)
                            .is_some_and(|field| matches!(field, Type::Arrow { .. }))
                        {
                            violations.push(TypecheckViolation::field_method_ambiguous(
                                *method_span,
                                method_name,
                                &target_label,
                            ));
                            *trait_resolution_failed = true;
                            return;
                        }
                        *desugared_callee = Some(Expr::identifier(Ident {
                            name: symbol,
                            span: *method_span,
                        }));
                        *qualified_call = Some(inherent_receiver_call(&target_label, method_name));
                        *resolved_receiver_ty = Some(resolved);
                        return;
                    }
                    Err(matches) => {
                        violations.push(TypecheckViolation::inherent_method_ambiguous(
                            *method_span,
                            method_name,
                            &target_label,
                            matches,
                        ));
                        *trait_resolution_failed = true;
                        return;
                    }
                    Ok(None) => {}
                }
                // Prefer the existing prelude receiver method if no visible trait implementation
                // of the same-name method applies to the receiver.
                // For example, Collector.finish and DiagnosticBuilder.finish can both be visible.
                if is_builtin_structural_receiver_method(&resolved, method_name.as_str()) {
                    // Method call recognition inserts a receiver. Remove that implicit argument
                    // when calling a closure stored in a record field.
                    typed_args.remove(0);
                    expanded_args.remove(0);
                } else if method_name == "to_string" && converts_to_string(&resolved) {
                    // The caller lowers this to interpolation; another type's trait does not apply.
                    if let Some(receiver) = typed_args.first_mut() {
                        read_borrowed_string(receiver, solver);
                    }
                } else if let Some(prelude_name) =
                    resolve_prelude_receiver_method(&resolved, method_name.as_str())
                        .filter(|name| env.lookup(name.as_str()).is_some())
                {
                    *desugared_callee = Some(Expr::identifier(Ident {
                        name: prelude_name,
                        span: *method_span,
                    }));
                    if let Some(receiver) = typed_args.first_mut() {
                        read_borrowed_receiver(receiver, env, context, solver, violations);
                    }
                } else {
                    if let Some((code, reason)) = trait_solver_failure_from_blocked(&blocked) {
                        violations.push(TypecheckViolation::trait_solver_failure(
                            *method_span,
                            code,
                            &reason,
                            format!("{}::{}", target_label, method_name.as_str()),
                        ));
                    } else {
                        violations.push(TypecheckViolation::trait_method_missing(
                            *method_span,
                            method_name.as_str(),
                            target_label.as_str(),
                            blocked,
                            traits,
                        ));
                    }
                    *trait_resolution_failed = true;
                }
            } else if candidates.len() > 1
                && candidates.iter().all(|(_, candidate)| {
                    candidate.declaring_trait_id == candidates[0].1.declaring_trait_id
                })
            {
                *qualified_call = Some(typed::QualifiedCall {
                    kind: typed::QualifiedCallKind::TraitMethod,
                    owner: Some(candidates[0].0.clone()),
                    name: Some(method_name.clone()),
                    impl_id: None,
                    witness: None,
                    identity: None,
                    evaluation: None,
                });
                *select_by_arguments = true;
            } else if candidates.len() > 1 {
                let trait_names = candidates
                    .iter()
                    .map(|(trait_name, _)| trait_name.clone())
                    .collect::<Vec<_>>();
                violations.push(TypecheckViolation::trait_method_ambiguous(
                    *method_span,
                    method_name.as_str(),
                    target_label.as_str(),
                    trait_names,
                ));
                *trait_resolution_failed = true;
            } else {
                let (trait_name, impl_spec) = candidates[0].clone();
                *desugared_callee = Some(Expr::identifier(Ident {
                    name: impl_spec.function_name.clone(),
                    span: callee.span(),
                }));
                *qualified_call = Some(typed::QualifiedCall {
                    kind: typed::QualifiedCallKind::TraitMethod,
                    owner: Some(trait_name.clone()),
                    name: Some(method_name.clone()),
                    impl_id: Some(impl_spec.impl_id.clone()),
                    witness: None,
                    identity: None,
                    evaluation: None,
                });
                *resolved_impl = Some(Box::new(impl_spec.clone()));
                *resolved_receiver_ty = Some(resolved);
            }
        }
    }
}
#[allow(clippy::vec_box)] // Preserve receiver boxing and the argument insertion position.
fn resolve_receiver(
    expr: &Expr,
    callee: &Expr,
    receiver_method_call: &(Expr, String, Span),
    typed_args: &mut Vec<Box<TypedExprDraft>>,
    outcome: &mut DispatchOutcome,
    member: Option<Box<TypedExprDraft>>,
    state: &mut InferState<'_, '_>,
) {
    let (receiver_expr, method_name, method_span) = receiver_method_call;
    if outcome.desugared_callee.is_some() {
        return;
    }
    // Box the inferred receiver at each link in a method chain so the recursive frames
    // fit on the normal stack even for deep builder chains.
    let mut receiver_result =
        member.unwrap_or_else(|| infer_expr_boxed(receiver_expr, state));
    if stream_borrow::is_method(method_name) {
        stream_borrow::read(&mut receiver_result, state.env, state.context, state.solver);
    }
    let resolved = state.solver.substitution().apply(&receiver_result.ty);
    if resolve_generic_method(
        &resolved, method_name, *method_span, outcome,
        MethodState {
            env: state.env,
            solver: state.solver,
            violations: state.violations,
            context: state.context,
        },
    ) {
        typed_args.insert(0, receiver_result);
        return;
    }
    let DispatchOutcome {
        qualified_call,
        desugared_callee,
        resolved_receiver_ty,
        trait_resolution_failed,
        ..
    } = outcome;
    {
        let inherent_receiver = super::super::super::pattern_referent(&resolved);
        let inherent_target = impl_target_label_from_type(inherent_receiver)
            .map(|label| normalize_impl_target_for_match(&label));
        let inherent_name = match inherent_receiver_symbol(state.env, inherent_receiver, method_name) {
            Ok(symbol) => symbol,
            Err(candidates) => {
                state.violations.push(TypecheckViolation::inherent_method_ambiguous(
                    *method_span,
                    method_name,
                    &resolved.label(),
                    candidates,
                ));
                *trait_resolution_failed = true;
                return;
            }
        };
        let has_callable_field = declared_record_field_type(
            &resolved,
            method_name.as_str(),
            state.env,
            state.violations,
        )
        .is_some_and(|field_ty| matches!(field_ty, Type::Arrow { .. }));
        if has_callable_field
            && inherent_name
                .as_ref()
                .is_some_and(|name| state.env.lookup(name.as_str()).is_some())
        {
            state
                .violations
                .push(TypecheckViolation::field_method_ambiguous(
                    *method_span,
                    method_name,
                    inherent_target.as_deref().unwrap_or("<receiver>"),
                ));
            *trait_resolution_failed = true;
        } else if let Some((target, inherent_name)) = inherent_target
            .as_ref()
            .zip(inherent_name.as_ref())
            .filter(|(_, name)| state.env.lookup(name.as_str()).is_some())
        {
            *desugared_callee = Some(Expr::identifier(Ident {
                name: inherent_name.clone(),
                span: *method_span,
            }));
            *qualified_call = Some(inherent_receiver_call(target, method_name));
            *resolved_receiver_ty = Some(resolved);
            typed_args.insert(0, receiver_result);
        } else if let Some(reader) = state.env.trait_identity("std.io.Reader")
            .filter(|_| method_name == "read_into")
        {
            typed_args.insert(0, receiver_result);
            let owner = if state.env.trait_identity(&reader.declaration_name) == Some(reader) {
                reader.declaration_name.clone()
            } else {
                "std.io.Reader".into()
            };
            *qualified_call = Some(typed::QualifiedCall {
                kind: typed::QualifiedCallKind::TraitMethod,
                owner: Some(owner),
                name: Some("read".into()),
                impl_id: None,
                witness: None,
                identity: None,
                evaluation: None,
            });
            resolve_qualified(
                expr,
                callee,
                typed_args,
                (&None, &[]),
                outcome,
                QualifiedState {
                    env: state.env,
                    solver: state.solver,
                    violations: state.violations,
                    context: state.context,
                },
            );
        } else if method_name == "to_string" && converts_to_string(&resolved) {
            // Hand the receiver back so that the caller can lower this to interpolation.
            read_borrowed_string(&mut receiver_result, state.solver);
            typed_args.insert(0, receiver_result);
        } else if let Some(prelude_name) = if method_name == "read_up_to" {
            Some("std.io.stream.read".into())
        } else {
            resolve_prelude_receiver_method(&resolved, method_name.as_str())
        } {
            if state.env.lookup(prelude_name.as_str()).is_some() {
                *desugared_callee = Some(Expr::identifier(Ident {
                    name: prelude_name,
                    span: *method_span,
                }));
                read_borrowed_receiver(
                    &mut receiver_result,
                    state.env,
                    state.context,
                    state.solver,
                    state.violations,
                );
                typed_args.insert(0, receiver_result);
            }
        }
    }
}

/// 名前の指すトレイトの関数が、レシーバーを取るか。
pub(super) fn call_has_receiver(
    owner: Option<&str>,
    method: Option<&str>,
    state: &InferState<'_, '_>,
) -> bool {
    owner.zip(method).is_some_and(|(owner, method)| {
        trait_method_has_receiver(
            state.context.trait_method_impls,
            owner,
            method,
            state.env,
            None,
        )
    })
}

fn converts_to_string(receiver: &Type) -> bool {
    type_is_stringifiable(receiver) || is_borrowed_string(receiver)
}

fn is_borrowed_string(receiver: &Type) -> bool {
    matches!(receiver, Type::Ref { target, .. }
        if matches!(target.as_ref(), Type::Builtin(BuiltinType::Str)))
}

/// 型引数のレシーバーでは、制約に含まれるトレイト宣言から呼び出し先を選ぶ。
fn resolve_generic_method(
    receiver: &Type,
    method: &str,
    span: Span,
    outcome: &mut DispatchOutcome,
    state: MethodState<'_, '_>,
) -> bool {
    if !matches!(receiver, Type::Var(_)) {
        return false;
    }
    let MethodState { env, solver, violations, context } = state;
    let mut owners = context.where_trait_obligations.iter()
        .filter(|bound| solver.substitution().apply(&bound.target_ty) == *receiver)
        .filter_map(|bound| env.trait_declaration(&bound.trait_identity))
        .filter(|declaration| trait_method_has_receiver(
            context.trait_method_impls, &declaration.name.name, method, env, None,
        ))
        .map(|declaration| declaration.name.name.clone())
        .collect::<Vec<_>>();
    owners.sort();
    owners.dedup();
    let [owner] = owners.as_slice() else {
        if owners.is_empty() {
            return false;
        }
        violations.push(TypecheckViolation::trait_method_ambiguous(
            span, method, &receiver.label(), owners,
        ));
        outcome.trait_resolution_failed = true;
        return true;
    };
    outcome.qualified_call = Some(typed::QualifiedCall {
        kind: typed::QualifiedCallKind::TraitMethod,
        owner: Some(owner.clone()),
        name: Some(method.into()),
        impl_id: None,
        witness: None,
        identity: None,
        evaluation: None,
    });
    outcome.dict_dispatch_call = true;
    outcome.resolved_receiver_ty = Some(receiver.clone());
    true
}

fn inherent_receiver_call(target: &str, method: &str) -> typed::QualifiedCall {
    typed::QualifiedCall {
        kind: typed::QualifiedCallKind::TypeMethod,
        owner: Some(target.into()),
        name: Some(method.into()),
        impl_id: Some(target.into()),
        witness: None,
        identity: None,
        evaluation: None,
    }
}

pub(in crate::typeck::driver) fn inherent_receiver_symbol(
    env: &TypeEnv,
    ty: &Type,
    method: &str,
) -> Result<Option<String>, Vec<String>> {
    if let Some(target) = impl_target_label_from_type(ty) {
        let exact = format!("impl__{target}__{method}");
        if env.lookup(&exact).is_some() {
            return Ok(Some(exact));
        }
    }
    let Type::App { constructor, arguments } = ty else {
        return Ok(None);
    };
    // 別のモジュールの型は `module.Type`。公開された固有メソッドは同じモジュール名で登録される。
    let imported = constructor.rsplit_once('.');
    if let Some((module, name)) = imported.filter(|_| arguments.is_empty()) {
        let symbol = format!("{module}.impl__{name}__{method}");
        if env.lookup(&symbol).is_some() {
            return Ok(Some(symbol));
        }
    }
    let prefix = match imported {
        Some((module, name)) => format!("{module}.impl__{name}<"),
        None => format!("impl__{constructor}<"),
    };
    let suffix = format!(">__{method}");
    let mut matches = env
        .inherent_item_symbols()
        .filter(|symbol| symbol.starts_with(&prefix) && symbol.ends_with(&suffix))
        .filter(|symbol| {
            let Some(binding) = env.lookup(symbol) else { return false };
            let Type::Arrow { parameters, .. } = &binding.scheme.ty else { return false };
            let Some(receiver) = parameters.first() else { return false };
            !receiver.free_type_variables().is_empty()
                && ConstraintSolver::new()
                    .unify(super::super::super::pattern_referent(receiver).clone(), ty.clone())
                    .is_ok()
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    matches.sort();
    matches.dedup();
    if matches.len() > 1 {
        Err(matches)
    } else {
        Ok(matches.pop())
    }
}
fn resolve_qualified(
    expr: &Expr,
    callee: &Expr,
    typed_args: &[Box<TypedExprDraft>],
    explicit_witness: (&Option<Type>, &[Type]),
    outcome: &mut DispatchOutcome,
    state: QualifiedState<'_, '_>,
) {
    let QualifiedState {
        env,
        solver,
        violations,
        context,
    } = state;
    let (explicit_witness_target, explicit_witness_arguments) = explicit_witness;
    let DispatchOutcome {
        qualified_call,
        desugared_callee,
        resolved_impl,
        resolved_receiver_ty,
        dict_dispatch_call,
        dict_dispatch_return,
        trait_resolution_failed,
        ..
    } = outcome;
    if let Some(call) = qualified_call.as_mut() {
        if matches!(
            call.kind,
            typed::QualifiedCallKind::TypeMethod | typed::QualifiedCallKind::TypeAssoc
        ) {
            if let (Some(owner), Some(method)) = (call.owner.as_ref(), call.name.as_ref()) {
                let target = normalize_impl_target_for_match(owner);
                let inherent_name = format!("impl__{target}__{method}");
                if env.lookup(inherent_name.as_str()).is_some() {
                    if !matches!(desugared_callee.as_ref().map(|expr| &expr.kind),
                        Some(super::ExprKind::Identifier(ident)) if ident.name == inherent_name)
                    {
                        *desugared_callee = Some(Expr::identifier(Ident {
                            name: inherent_name.clone(),
                            span: callee.span(),
                        }));
                    }
                    if inherent_function_has_receiver(env, inherent_name.as_str(), target.as_str())
                    {
                        call.kind = typed::QualifiedCallKind::TypeMethod;
                        *resolved_receiver_ty = typed_args
                            .first()
                            .map(|argument| solver.substitution().apply(&argument.ty));
                    } else {
                        call.kind = typed::QualifiedCallKind::TypeAssoc;
                    }
                    call.impl_id = Some(target);
                } else if let Some((symbol, target)) =
                    super::super::super::imported_static_member(owner, method, env)
                {
                    if inherent_function_has_receiver(env, &symbol, target) {
                        *resolved_receiver_ty = typed_args
                            .first()
                            .map(|argument| solver.substitution().apply(&argument.ty));
                    } else {
                        call.kind = typed::QualifiedCallKind::TypeAssoc;
                    }
                } else {
                    let matches = super::super::super::generic_member_symbols(owner, method, env);
                    if let [(symbol, target, has_receiver)] = matches.as_slice() {
                        *desugared_callee = Some(Expr::identifier(Ident {
                            name: symbol.clone(),
                            span: callee.span(),
                        }));
                        if *has_receiver {
                            call.kind = typed::QualifiedCallKind::TypeMethod;
                            *resolved_receiver_ty = typed_args
                                .first()
                                .map(|argument| solver.substitution().apply(&argument.ty));
                        } else {
                            call.kind = typed::QualifiedCallKind::TypeAssoc;
                        }
                        call.impl_id = Some(target.clone());
                    } else if !matches.is_empty() {
                        violations.push(TypecheckViolation::inherent_method_ambiguous(
                            callee.span(),
                            method,
                            owner,
                            matches.into_iter().map(|(symbol, ..)| symbol).collect(),
                        ));
                        *trait_resolution_failed = true;
                    }
                }
            }
        } else if matches!(call.kind, typed::QualifiedCallKind::TraitMethod) {
            if let (Some(owner), Some(method)) = (call.owner.as_ref(), call.name.as_ref()) {
                let trait_name = owner.as_str();
                if let Some(first_arg) = typed_args.first().filter(|_| {
                    trait_method_has_receiver(
                        context.trait_method_impls,
                        trait_name,
                        method.as_str(),
                        env,
                        explicit_witness_target
                            .as_ref()
                            .map(|target| (target, explicit_witness_arguments)),
                    )
                }) {
                    // 借用したレシーバーは、参照先の型の実装を選ぶ。
                    let actual_receiver = super::super::super::pattern_referent(
                        &solver.substitution().apply(&first_arg.ty),
                    )
                    .clone();
                    let resolved = if let Some(explicit) = explicit_witness_target {
                        unify_with_span(
                            env,
                            solver,
                            explicit.clone(),
                            actual_receiver,
                            callee.span(),
                            violations,
                        );
                        solver.substitution().apply(explicit)
                    } else {
                        actual_receiver
                    };
                    if let Some(target_label) = impl_target_label_from_type(&resolved) {
                        let (mut candidates, blocked) = resolve_trait_method_impl(
                            context.trait_method_impls,
                            trait_name,
                            method.as_str(),
                            &resolved,
                            context,
                            env,
                            solver.substitution(),
                        );
                        candidates.retain(|candidate| {
                            candidate.item_kind == "method" && candidate.has_receiver
                        });
                        if call.witness.is_some() {
                            candidates.retain(|candidate| {
                                explicit_trait_head_matches(
                                    candidate,
                                    &resolved,
                                    explicit_witness_arguments,
                                )
                            });
                        }
                        if candidates.len() > 1 {
                            filter_trait_candidates_by_arguments(
                                &mut candidates,
                                typed_args,
                                env,
                                solver.substitution(),
                            );
                        }
                        if candidates.len() > 1 && context.root_expr_span == Some(expr.span) {
                            if let Some(expected) = context.root_return_ty {
                                candidates = filter_trait_candidates_by_return_type(
                                    candidates, expected, env,
                                );
                            }
                        }
                        if candidates.is_empty() {
                            if let Some((code, reason)) =
                                trait_solver_failure_from_blocked(&blocked)
                            {
                                violations.push(TypecheckViolation::trait_solver_failure(
                                    callee.span(),
                                    code,
                                    &reason,
                                    format!("{trait_name}<{}>", target_label.as_str()),
                                ));
                            } else {
                                violations.push(TypecheckViolation::trait_impl_missing(
                                    callee.span(),
                                    trait_name,
                                    method.as_str(),
                                    target_label.as_str(),
                                    blocked,
                                ));
                            }
                            *trait_resolution_failed = true;
                        } else if candidates.len() > 1 {
                            let impls = candidates
                                .iter()
                                .map(|candidate| candidate.impl_id.clone())
                                .collect::<Vec<_>>();
                            violations.push(TypecheckViolation::trait_impl_ambiguous(
                                callee.span(),
                                trait_name,
                                method.as_str(),
                                target_label.as_str(),
                                impls,
                            ));
                            *trait_resolution_failed = true;
                        } else {
                            let impl_spec = candidates[0].clone();
                            *desugared_callee = Some(Expr::identifier(Ident {
                                name: impl_spec.function_name.clone(),
                                span: callee.span(),
                            }));
                            call.impl_id = Some(impl_spec.impl_id.clone());
                            *resolved_impl = Some(Box::new(impl_spec));
                            *resolved_receiver_ty = Some(resolved);
                        }
                    } else if context.where_trait_obligations.iter().any(|bound| {
                        env.trait_identity(owner) == Some(&bound.trait_identity)
                            && solver.substitution().apply(&bound.target_ty) == resolved
                    }) {
                        let trait_name = owner.as_str();
                        // Keep a type variable under a where bound generic even when exactly one implementation is visible.
                        // Retaining the dictionary ABI preserves function value passing and keeps semantics stable
                        // when additional implementations become available.
                        *dict_dispatch_call = true;
                        *resolved_receiver_ty = Some(resolved.clone());
                        if dict_dispatch_return.is_none() {
                            *dict_dispatch_return = lookup_trait_method_return_type(
                                context.trait_method_impls,
                                trait_name,
                                method.as_str(),
                                env,
                            );
                        }
                    }
                } else if let Some(target) = explicit_witness_target
                    .as_ref()
                    .map(|target| solver.substitution().apply(target))
                    .filter(|target| {
                        matches!(target, Type::Var(_))
                            && context.where_trait_obligations.iter().any(|bound| {
                                env.trait_identity(owner) == Some(&bound.trait_identity)
                                    && solver.substitution().apply(&bound.target_ty) == *target
                            })
                    })
                {
                    // `T.decode(value)` は、制約の辞書が示す実装を呼ぶ。
                    *dict_dispatch_call = true;
                    *resolved_receiver_ty = Some(target);
                } else {
                    let (mut candidates, blocked) = resolve_trait_associated_item(
                        context.trait_method_impls,
                        trait_name,
                        method.as_str(),
                        "method",
                        explicit_witness_target.as_ref(),
                        context,
                        env,
                        solver.substitution(),
                    );
                    if call.witness.is_some() {
                        candidates.retain(|candidate| {
                            explicit_witness_target.as_ref().is_some_and(|target| {
                                explicit_trait_head_matches(
                                    candidate,
                                    target,
                                    explicit_witness_arguments,
                                )
                            })
                        });
                    }
                    if candidates.len() > 1 && context.root_expr_span == Some(expr.span) {
                        if let Some(expected) = context
                            .root_return_ty
                            .filter(|ty| ty.free_type_variables().is_empty())
                        {
                            candidates =
                                filter_trait_candidates_by_return_type(candidates, expected, env);
                        }
                    }
                    if candidates.is_empty() {
                        if let Some((code, reason)) = trait_solver_failure_from_blocked(&blocked) {
                            violations.push(TypecheckViolation::trait_solver_failure(
                                callee.span(),
                                code,
                                &reason,
                                format!("{trait_name}::<{}>", method.as_str()),
                            ));
                        } else {
                            violations.push(TypecheckViolation::trait_impl_missing(
                                callee.span(),
                                trait_name,
                                method.as_str(),
                                "<associated-return>",
                                blocked,
                            ));
                        }
                        *trait_resolution_failed = true;
                    } else if candidates.len() > 1 {
                        let impls = candidates
                            .iter()
                            .map(|candidate| candidate.impl_id.clone())
                            .collect::<Vec<_>>();
                        violations.push(TypecheckViolation::trait_impl_ambiguous(
                            callee.span(),
                            trait_name,
                            method.as_str(),
                            "<associated-return>",
                            impls,
                        ));
                        *trait_resolution_failed = true;
                    } else {
                        let impl_spec = candidates[0].clone();
                        *desugared_callee = Some(Expr::identifier(Ident {
                            name: impl_spec.function_name.clone(),
                            span: callee.span(),
                        }));
                        call.impl_id = Some(impl_spec.impl_id.clone());
                        *resolved_receiver_ty = Some(
                            explicit_witness_target
                                .clone()
                                .unwrap_or_else(|| impl_spec.head_target.clone()),
                        );
                        *resolved_impl = Some(Box::new(impl_spec));
                    }
                }
            }
        }
    }
}
