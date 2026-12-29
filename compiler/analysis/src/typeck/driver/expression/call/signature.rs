//! Determines a call's signature and trait obligations from the callee's source.
use super::super::super::{
    attach_std_api_id, build_generic_map, collect_scheme_trait_obligations_with_map, infer_expr_with_state, insert_generic, is_self_param,
    is_value_member, lookup_trait_method_return_type, make_typed, render_qualified_access,
    type_from_annotation_with_alias_args, typed, warn_deprecated_alias, BuiltinType, Expr,
    ExprKind, FactoryLayoutDraft, Ident, InferState, TraitMethodImpl, TraitObligation, Type,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use crate::parser::ast::TraitItemKind;
use reml_mir::native_io::NativeIoMethod;
use std::collections::HashMap;
pub(super) struct SignatureDispatch<'a> {
    pub(super) qualified_call: &'a Option<typed::QualifiedCall>,
    pub(super) resolved_impl: &'a Option<Box<TraitMethodImpl>>,
    pub(super) dict_dispatch_call: bool,
    pub(super) dict_dispatch_return: &'a Option<Type>,
    pub(super) trait_resolution_failed: bool,
    /// `T.decode(value)` の `T`。
    pub(super) static_target: Option<&'a Type>,
}
pub(super) struct CallSignature {
    pub(super) callee_result: TypedExprDraft,
    pub(super) callee_trait_obligations: Vec<TraitObligation>,
    pub(super) invocation_types: Vec<Type>,
    pub(super) factory_type_arguments: Vec<Type>,
    pub(super) direct_callee_name: Option<String>,
    pub(super) param_types: Vec<Type>,
    pub(super) result_type: Type,
    pub(super) skip_signature_unify: bool,
}
pub(super) fn infer(
    callee_expr: &Expr,
    expanded_count: usize,
    typed_args: &[Box<TypedExprDraft>],
    constructor_call: &Option<(String, Type)>,
    dispatch: SignatureDispatch<'_>,
    state: &mut InferState<'_, '_>,
) -> CallSignature {
    let SignatureDispatch {
        qualified_call,
        resolved_impl,
        dict_dispatch_call,
        dict_dispatch_return,
        trait_resolution_failed,
        static_target,
    } = dispatch;
    let value_member = is_value_member(callee_expr, state.env);
    // Dictionary dispatch supplies the callee for a generic trait call.
    // Inferring `Show::show` as the generated name `Show__show` would report an unresolved
    // identifier before dictionary rewriting. Keep only the required signature in the
    // typed draft. apply_dict_passing will select the concrete implementation callee.
    let trait_placeholder_signature = if dict_dispatch_call || trait_resolution_failed {
        let (requires_unsafe, declared_params, declared_result, bounds) = qualified_call
            .as_ref()
            .and_then(|call| dictionary_signature(call, typed_args, static_target, state))
            .unwrap_or_default();
        let params = typed_args
            .iter()
            .enumerate()
            .map(|(index, arg)| {
                declared_params
                    .get(index)
                    .cloned()
                    .flatten()
                    .unwrap_or_else(|| state.solver.substitution().apply(&arg.ty))
            })
            .collect::<Vec<_>>();
        let result = declared_result
            .or_else(|| dict_dispatch_return.clone())
            .unwrap_or_else(|| {
                qualified_call
                    .as_ref()
                    .and_then(|call| {
                        let owner = call.owner.as_deref()?;
                        let method = call.name.as_deref()?;
                        lookup_trait_method_return_type(
                            state.context.trait_method_impls,
                            owner,
                            method,
                            state.env,
                        )
                    })
                    .unwrap_or_else(|| state.var_gen.fresh_type())
            });
        Some((params, result, requires_unsafe, bounds))
    } else {
        None
    };
    let direct_callee_name = if value_member {
        None
    } else {
        render_qualified_access(callee_expr)
    };
    let direct_callee_binding = direct_callee_name.as_deref().and_then(|name| {
        // Only the implementation selected by the solver can access its internal provider.
        // Apply ordinary visibility rules if source code uses the same identifier.
        if resolved_impl
            .as_ref()
            .is_some_and(|implementation| implementation.function_name == name)
        {
            state.env.lookup(name)
        } else {
            state.env.lookup_source(name)
        }
    });
    let mut factory_type_arguments = Vec::new();
    let (mut callee_result, callee_trait_obligations) = if let Some((params, result, requires_unsafe, bounds)) =
        &trait_placeholder_signature
    {
        (
            make_typed(
                callee_expr,
                TypedExprKindDraft::Unknown,
                Type::arrow(params.clone(), result.clone()).with_call_safety(*requires_unsafe),
                Vec::new(),
            ),
            bounds.clone(),
        )
    } else if let Some((name, ty)) = &constructor_call {
        (
            make_typed(
                callee_expr,
                TypedExprKindDraft::Identifier {
                    ident: Ident {
                        name: name.clone(),
                        span: callee_expr.span(),
                    },
                },
                ty.clone(),
                Vec::new(),
            ),
            Vec::new(),
        )
    } else if let (Some(name), Some(binding)) = (direct_callee_name.as_ref(), direct_callee_binding)
    {
        if !binding.imported {
            warn_deprecated_alias(
                state.violations,
                callee_expr.span,
                name,
                state.env.lookup_surface_metadata(name),
            );
        }
        state
            .stats
            .record_local_reference(name, callee_expr.span(), Some(binding));
        state
            .env
            .record_editor_local_reference(callee_expr.span(), Some(binding));
        let (ty, obligations, substitution) =
            binding.scheme.instantiate_with_substitution(state.var_gen);
        if binding
            .semantic_definition
            .as_ref()
            .is_some_and(|definition| state.env.can_generalize_result(definition))
        {
            factory_type_arguments = binding
                .scheme
                .quantifiers
                .iter()
                .map(|variable| substitution.apply(&Type::var(*variable)))
                .collect();
        }
        let mut typed = attach_std_api_id(
            make_typed(
                callee_expr,
                TypedExprKindDraft::Identifier {
                    ident: Ident {
                        name: name.clone(),
                        span: callee_expr.span(),
                    },
                },
                ty,
                Vec::new(),
            ),
            state.env,
            name.as_str(),
        );
        if !binding.scheme.factory_layout_types.is_empty() {
            typed.factory_layout = Some(FactoryLayoutDraft::Instantiation(
                binding.scheme.instantiate_factory_layouts(&substitution),
            ));
        }
        (typed, obligations)
    } else {
        (infer_expr_with_state(callee_expr, state), Vec::new())
    };
    callee_result.ty = state.solver.substitution().apply(&callee_result.ty);
    // `&self` のメソッドの中の `self(…)` のように、借用した関数もそのまま呼べる。
    if let Type::Ref { target, mutable: false } = &callee_result.ty {
        if matches!(target.as_ref(), Type::Arrow { .. } | Type::Forall { .. }) {
            callee_result.ty = (**target).clone();
        }
    }
    let invocation_types = if let Type::Forall { arity, .. } = &callee_result.ty {
        let variables = (0..*arity)
            .map(|_| state.var_gen.next_type_var())
            .collect::<Vec<_>>();
        callee_result.ty = callee_result
            .ty
            .open_forall(&variables)
            .expect("関数型の型引数の個数が一致する");
        variables.into_iter().map(Type::var).collect()
    } else {
        Vec::new()
    };
    let reader_signature = resolved_impl
        .is_none()
        .then(|| generic_reader_signature(callee_expr, qualified_call.as_ref(), typed_args, state))
        .flatten();
    let variadic = direct_callee_name.as_deref()
        .and_then(|name| state.env.lookup_surface_metadata(name))
        .is_some_and(|metadata| metadata.extern_c_variadic);
    let (param_types, result_type, skip_signature_unify) = if let Some((params, result, effects)) =
        reader_signature
    {
        let expected = Type::arrow_with_effects(
            params.clone(),
            result.clone(),
            effects,
        );
        if expanded_count != params.len() {
            state.violations.push(TypecheckViolation::type_mismatch(
                callee_expr.span,
                expected.clone(),
                Type::arrow(
                    typed_args.iter().map(|arg| arg.ty.clone()).collect(),
                    result.clone(),
                ),
                None,
            ));
        }
        callee_result.ty = expected;
        (params, result, true)
    } else if let Some((params, result, ..)) = trait_placeholder_signature {
        (params, result, true)
    } else if let Some((params, result)) =
        callback_signature(callee_result.std_api_id, typed_args, state)
    {
        callee_result.ty = Type::arrow_with_effects(
            params.clone(),
            result.clone(),
            callee_result.ty.call_effects().map(<[_]>::to_vec),
        );
        (params, result, true)
    } else if let Some(Type::Arrow { parameters, result, .. }) = variadic.then_some(&callee_result.ty) {
        if expanded_count < parameters.len() {
            state.violations.push(TypecheckViolation::ffi_call_boundary(
                callee_expr.span(), "extern C", "ffi.varargs.missing_arguments",
                "可変長引数の前に宣言された固定引数をすべて渡してください",
            ));
        }
        for argument in typed_args.iter().skip(parameters.len()) {
            let actual = state.solver.substitution().apply(&argument.ty);
            if !reml_mir::c_scalar::c_variadic_argument_supported(&actual.label()) {
                state.violations.push(TypecheckViolation::ffi_call_boundary(
                    argument.span, "extern C", "ffi.varargs.argument_unsupported",
                    "追加引数は固定幅の C スカラー、対象 C 基本整数型、または CStrView で指定してください",
                ));
            }
        }
        (parameters.clone(), result.as_ref().clone(), true)
    } else if let Some((params, result)) = super::super::c_function_pointer_parts(&callee_result.ty)
    {
        if params.len() != expanded_count {
            state
                .violations
                .push(super::super::super::TypecheckViolation::ffi_call_boundary(
                    callee_expr.span(),
                    "FnPtr",
                    "ffi.contract.arity_mismatch",
                    &format!(
                        "C 関数ポインタの引数は {} 個必要ですが、{} 個指定されています",
                        params.len(),
                        expanded_count
                    ),
                ));
        }
        (params.to_vec(), result.clone(), true)
    } else {
        (
            typed_args
                .iter()
                .map(|_| state.var_gen.fresh_type())
                .collect(),
            state.var_gen.fresh_type(),
            false,
        )
    };

    CallSignature {
        callee_result,
        callee_trait_obligations,
        invocation_types,
        factory_type_arguments,
        direct_callee_name,
        param_types,
        result_type,
        skip_signature_unify,
    }
}

/// 辞書経由の呼び出しでは、実装関数の代わりにトレイトの宣言から契約を得る。
pub(super) fn dictionary_signature(
    call: &typed::QualifiedCall,
    args: &[Box<TypedExprDraft>],
    static_target: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<(bool, Vec<Option<Type>>, Option<Type>, Vec<TraitObligation>)> {
    let identity = state.env.trait_identity(call.owner.as_deref()?)?;
    let declaration = state.env.trait_declaration(identity)?;
    let method = call.name.as_deref()?;
    let signature = declaration.items.iter().find_map(|item| match &item.kind {
        TraitItemKind::Function { signature, .. } if signature.name.name == method => {
            Some(signature)
        }
        _ => None,
    })?;
    let mut generics = build_generic_map(&declaration.generics, state.var_gen);
    for generic in &signature.generics {
        insert_generic(&mut generics, &generic.name, state.var_gen);
    }
    let mut aliases = HashMap::new();
    let has_receiver = signature
        .params
        .first()
        .is_some_and(|param| is_self_param(&param.pattern));
    let self_type = if has_receiver {
        args.first().map(|receiver| &receiver.ty)
    } else {
        static_target
    };
    {
        if let Some(receiver) = self_type {
            let receiver = state.solver.substitution().apply(receiver);
            let obligation = state
                .context
                .where_trait_obligations
                .iter()
                .find(|obligation| {
                    &obligation.trait_identity == identity
                        && state.solver.substitution().apply(&obligation.target_ty) == receiver
                });
            if let Some(obligation) = obligation {
                for (parameter, ty) in declaration.generics.iter().zip(&obligation.arguments) {
                    aliases.insert(parameter.name.clone(), ty.clone());
                }
            }
            aliases.insert("Self".into(), receiver);
        }
    }
    let resolve = |annotation| {
        type_from_annotation_with_alias_args(
            annotation,
            Some(&generics),
            Some(&aliases),
            state.env,
            &mut Vec::new(),
        )
    };
    let parameters = signature
        .params
        .iter()
        .map(|param| param.type_annotation.as_ref().and_then(resolve))
        .collect();
    let result = signature.ret_type.as_ref().and_then(resolve);
    let bounds = if signature.where_clause.is_empty() {
        Vec::new()
    } else {
        // `Self` とトレイトの型引数は、受け手から決まった型に合わせる。
        insert_generic(&mut generics, "Self", state.var_gen);
        for (name, ty) in &aliases {
            if let Some(variable) = generics.get(name) {
                let _ = state.solver.unify(Type::var(*variable), ty.clone());
            }
        }
        collect_scheme_trait_obligations_with_map(
            &signature.where_clause,
            Some(&generics),
            state.env,
            &mut Vec::new(),
        )
    };
    Some((signature.is_unsafe, parameters, result, bounds))
}

fn generic_reader_signature(
    callee: &Expr,
    qualified: Option<&typed::QualifiedCall>,
    args: &[Box<TypedExprDraft>],
    state: &InferState<'_, '_>,
) -> Option<(Vec<Type>, Type, Option<Vec<String>>)> {
    let reader = state.env.trait_identity("std.io.Reader")?;
    if let Some(call) = qualified {
        if call.name.as_deref() != Some("read")
            || call
                .owner
                .as_deref()
                .and_then(|name| state.env.trait_identity(name))
                != Some(reader)
        {
            return None;
        }
    } else if !matches!(&callee.kind, ExprKind::FieldAccess { field, .. } if field.name == "read") {
        return None;
    }
    let substitution = state.solver.substitution();
    let receiver = substitution.apply(&args.first()?.ty);
    let mut bounds = state
        .context
        .where_trait_obligations
        .iter()
        .filter(|bound| {
            substitution.apply(&bound.target_ty) == receiver
                && (bound.trait_identity == *reader
                    || qualified.is_none()
                        && state.context.trait_method_impls.keys().any(|key| {
                            key.trait_identity == bound.trait_identity && key.method_name == "read"
                        }))
        });
    if bounds.next()?.trait_identity != *reader || bounds.next().is_some() {
        return None;
    }
    let native_read = state.env.lookup(NativeIoMethod::Read.symbol())?;
    let Type::Arrow {
        parameters, result, ..
    } = &native_read.scheme.ty
    else {
        return None;
    };
    let [_, buffer] = parameters.as_slice() else {
        return None;
    };
    Some((
        vec![receiver, buffer.clone()],
        (**result).clone(),
        native_read.scheme.ty.call_effects().map(<[_]>::to_vec),
    ))
}

fn callback_signature(
    id: Option<super::super::super::StdApiId>,
    args: &[Box<TypedExprDraft>],
    state: &mut InferState<'_, '_>,
) -> Option<(Vec<Type>, Type)> {
    use reml_mir::c_scalar::{CFunctionPointer, C_CALLBACK_HANDLE};
    if id != Some(super::CALLBACK_BIND) {
        return None;
    }
    let [callback, _descriptor, _fallback] = args else {
        return None;
    };
    let callable = state.solver.substitution().apply(&callback.ty);
    if let Type::Arrow {
        parameters, result, ..
    } = &callable
    {
        let labels = parameters.iter().map(Type::label).collect::<Vec<_>>();
        if CFunctionPointer::from_signature(labels.iter().map(String::as_str), &result.label())
            .is_some_and(|signature| signature.scalar_signature().is_some())
        {
            let parameters = if parameters.is_empty() {
                Type::builtin(BuiltinType::Unit)
            } else {
                Type::app("Tuple", parameters.clone())
            };
            let handle = Type::app(C_CALLBACK_HANDLE, vec![parameters, result.as_ref().clone()]);
            let fallback = result.as_ref().clone();
            return Some((
                vec![callable, Type::app("FfiFnSig", vec![]), fallback],
                Type::app("Result", vec![handle, Type::app("FfiError", vec![])]),
            ));
        }
    }
    state.violations.push(super::super::super::TypecheckViolation::ffi_call_boundary(
        callback.span,
        "bind_fn_ptr",
        "ffi.contract.callback_signature",
        "C コールバックには固定幅 C スカラーの引数と、スカラーまたは Unit の戻り値を持つ関数が必要です",
    ));
    None
}
