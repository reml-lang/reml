//! Infers call expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    apply_execution_graph_call_contract, attach_resolved_call_identity,
    bind_associated_type_obligations, expand_type_aliases, is_format_callee, is_value_member,
    make_typed, render_qualified_access, type_is_stringifiable, unify_with_span, unresolved_source_namespace_member, unresolved_std_namespace_member,
    validate_call_trait_obligations, BuiltinType, Expr, ExprKind, InferState, Span, SurfaceRole,
    Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
    TypedInterpolatedStringSegmentDraft,
};

use super::super::operator_traits;
use super::binary::overload;
use super::operand_bindings::{bind_operand, with_operand_bindings};

mod arguments;
mod array_map;
mod buffered;
mod callbacks;
mod constructors;
mod default_operands;
mod dictionary;
mod dispatch;
mod format;
mod length;
mod obligations;
mod parameters;
mod signature;
mod syntax;

pub(in crate::typeck::driver) use dispatch::inherent_receiver_symbol;
use super::super::typed;

pub(in crate::typeck::driver) const CALLBACK_BIND: super::super::StdApiId =
    super::super::StdApiId::from_canonical_path(reml_mir::c_scalar::C_CALLBACK_BIND);
const CALLBACK_FREE: super::super::StdApiId =
    super::super::StdApiId::from_canonical_path(reml_mir::c_scalar::C_CALLBACK_FREE);

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    infer_call(expr, false, None, None, expected, None, state)
}

pub(super) fn infer_with_pipe(
    expr: &Expr,
    from_pipe: bool,
    backward: Option<(&Expr, Span)>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    infer_call(expr, from_pipe, backward, None, None, None, state)
}

/// 型を確認済みの受け手を標準の格納操作の第1引数に渡す。
pub(super) fn infer_storage_call(
    name: &str,
    span: super::super::Span,
    operands: Vec<Expr>,
    receiver: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let callee = Expr::identifier(super::super::Ident {
        name: name.into(),
        span,
    });
    infer_call(
        &Expr::call(callee, operands, span),
        false,
        None,
        Some(Box::new(receiver)),
        None,
        None,
        state,
    )
}

/// 走査対象を再評価せず、標準トレイトのレシーバーとして渡す。
pub(super) fn infer_into_iter_call(
    source: &Expr,
    receiver: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let span = source.span;
    let owner = Expr::identifier(super::super::Ident {
        name: reml_contracts::stdlib::v3::INTO_ITER.into(),
        span,
    });
    let callee = Expr {
        kind: ExprKind::FieldAccess {
            target: Box::new(owner),
            field: super::super::Ident {
                name: "into_iter".into(),
                span,
            },
            static_access: true,
        },
        span,
    };
    infer_call(
        &Expr::call(callee, vec![source.clone()], span),
        false,
        None,
        Some(Box::new(receiver)),
        None,
        None,
        state,
    )
}

/// `prop` は `()` を付けずに参照し、メソッドは `()` を付けて呼ぶ。
fn check_property_use(
    callee: &Expr,
    call: Option<&typed::QualifiedCall>,
    is_member_access: bool,
    state: &mut InferState<'_, '_>,
) {
    let property = call.and_then(|call| {
        let method = matches!(
            call.kind,
            typed::QualifiedCallKind::TypeMethod | typed::QualifiedCallKind::TraitMethod
        );
        let (owner, name) = (call.owner.as_deref()?, call.name.as_deref()?);
        let property = match call.kind {
            typed::QualifiedCallKind::TypeMethod => {
                super::super::props::is_inherent_prop(state.env, owner, name)
            }
            _ => state.env.is_prop(owner, name),
        };
        (method && property).then(|| name.to_owned())
    });
    match property {
        Some(name) if !is_member_access => state.violations.push(TypecheckViolation::property(
            callee.span(),
            "language.prop.called",
            format!("`{name}` は算出プロパティです。`()` を付けずに `値.{name}` と書いてください。"),
        )),
        None if is_member_access => state.violations.push(TypecheckViolation::property(
            callee.span(),
            "language.prop.unresolved",
            "この値の型では、算出プロパティを一つに決められません。".to_owned(),
        )),
        _ => {}
    }
}

/// `value.name` を、受け手を推論し直さずに引数なしのメソッド呼び出しとして扱う。
pub(super) fn infer_property(
    access: &Expr,
    receiver: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let call = Expr::call(access.clone(), Vec::new(), access.span);
    infer_call(
        &call,
        false,
        None,
        None,
        None,
        Some(Box::new(receiver)),
        state,
    )
}

fn infer_call(
    expr: &Expr,
    from_pipe: bool,
    backward: Option<(&Expr, Span)>,
    receiver: Option<Box<TypedExprDraft>>,
    expected: Option<&Type>,
    mut member: Option<Box<TypedExprDraft>>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Call { callee, args } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    let expected_success = state
        .stats
        .expected_success
        .take_if(|(span, _)| *span == expr.span)
        .map(|(_, ty)| ty);
    let selection =
        syntax::static_trait_selection(callee, state.context, state.env, state.violations);
    let callee = selection.as_ref().unwrap_or(callee);
    if let Some(result) = super::list_items::operation(expr, callee, args, state) {
        return result;
    }
    state.metrics.record_call_site();
    let call_site = state.metrics.call_sites;
    if !from_pipe && backward.is_none() && receiver.is_none() {
        if let Some(layout) = super::type_selection::infer_c_layout_call(expr, callee, args, state) {
            return layout;
        }
        if let Some(offset) = super::type_selection::infer_offset_call(expr, callee, args, state) {
            return offset;
        }
    }
    let resolved_function = match &callee.kind {
        ExprKind::Identifier(ident) => state
            .env
            .lookup(ident.name.as_str())
            .and_then(|binding| binding.semantic_definition.clone()),
        _ => None,
    };
    if array_map::is_callee(callee, state.env) {
        return array_map::infer(expr, args.iter().chain(backward.map(|(value, _)| value)), state);
    }
    if let Some(canonical) = unresolved_std_namespace_member(callee, state.env) {
        state
            .violations
            .push(TypecheckViolation::value_unresolved_ident(
                callee.span(),
                canonical.as_str(),
            ));
        state.stats.unresolved_identifiers += 1;
        state.metrics.record_unresolved_identifier();
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            state.var_gen.fresh_type(),
            Vec::new(),
        );
    }
    if let Some(canonical) = unresolved_source_namespace_member(callee, state.env) {
        state.violations.push(
            TypecheckViolation::cfg_excluded_name(callee.span(), &canonical, state.env)
                .unwrap_or_else(|| {
                    TypecheckViolation::module_item_unresolved(callee.span(), &canonical)
                }),
        );
        state.stats.unresolved_identifiers += 1;
        state.metrics.record_unresolved_identifier();
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            Type::builtin(BuiltinType::Unknown),
            Vec::new(),
        );
    }
    let builtin_printf = matches!(&callee.kind, ExprKind::Identifier(ident) if ident.name == "printf")
        && state.env.lookup_source("printf").is_none();
    if builtin_printf || (!is_value_member(callee, state.env) && is_format_callee(callee)) {
        if let Some((_, operator)) = backward {
            state
                .violations
                .push(TypecheckViolation::backward_pipe_no_parameter(operator));
        }
        return if builtin_printf {
            format::infer_print(expr, args, state)
        } else {
            format::infer(expr, args, state)
        };
    }
    if matches!(&callee.kind, ExprKind::Identifier(ident) if ident.name == "len")
        && state.env.lookup_source("len").is_none()
    {
        return length::infer(expr, args.iter().chain(backward.map(|(value, _)| value)), state);
    }
    if matches!(&callee.kind, ExprKind::Identifier(ident) if ident.name == "compare")
        && state.env.lookup_source("compare").is_none()
    {
        if let Some((_, operator)) = backward {
            state.violations.push(TypecheckViolation::backward_pipe_no_parameter(operator));
        }
        return super::ordering::infer(expr, args, state);
    }
    let Some(syntax::CallSyntax {
        mut qualified_call,
        mut desugared_callee,
        mut method_call,
        mut receiver_method_call,
    }) = syntax::resolve(callee, state.context, state.env, state.violations)
    else {
        state.stats.unresolved_identifiers += 1;
        state.metrics.record_unresolved_identifier();
        return make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            state.var_gen.fresh_type(),
            Vec::new(),
        );
    };
    let explicit_witness =
        syntax::explicit_witness(callee, state.context, state.env, state.violations);
    let static_target = explicit_witness.0.clone();
    // レシーバーで宣言を特定してから、残りの実引数を宣言順に割り当てる。
    let receiver_expr = method_call
        .as_ref()
        .or(receiver_method_call.as_ref())
        .map(|(value, _, _)| value.clone());
    let is_member_access = member.is_some();
    let mut receiver = receiver;
    let mut implicit_receiver = None;
    let early_dispatch = receiver_expr.map(|receiver_expr| {
        let mut receiver_args = Vec::new();
        let mut typed_receiver = Vec::new();
        if method_call.is_some() {
            typed_receiver.push(
                member
                    .take()
                    .unwrap_or_else(|| super::super::infer_expr_boxed(&receiver_expr, state)),
            );
            receiver_args.push(receiver_expr.clone());
        }
        let outcome = dispatch::resolve(
            expr,
            callee,
            syntax::CallSyntax {
                qualified_call: qualified_call.take(),
                desugared_callee: desugared_callee.take(),
                method_call: method_call.take(),
                receiver_method_call: receiver_method_call.take(),
            },
            &mut receiver_args,
            &mut typed_receiver,
            (None, Vec::new()),
            member.take(),
            state,
        );
        if let Some(typed_receiver) = typed_receiver.pop() {
            receiver = Some(typed_receiver);
            implicit_receiver = Some(receiver_expr);
        }
        outcome
    });
    if let (ExprKind::FieldAccess { field, .. }, Some(value), None, false) =
        (&callee.kind, &receiver, &backward, from_pipe)
    {
        if let Some(operator) = overload::bound_method(value, &field.name, args.len(), state) {
            let mut operands = vec![value.as_ref().clone()];
            for arg in args {
                operands.push(super::super::infer_expr_with_state(arg, state));
            }
            let symbol = operator_traits::symbol_of(operator);
            let call = overload::resolve(expr.span, operator, symbol, &mut operands, state);
            if let Some(call) =
                call.or_else(|| overload::reject(expr.span, operator, symbol, &operands, state))
            {
                return call;
            }
        }
    }
    // A primitive's `to_string()` has the same meaning as interpolating the receiver alone.
    if args.is_empty()
        && backward.is_none()
        && !from_pipe
        && implicit_receiver.is_some()
        && early_dispatch.as_ref().is_some_and(|dispatch| {
            dispatch.desugared_callee.is_none()
                && dispatch.qualified_call.is_none()
                && !dispatch.trait_resolution_failed
        })
        && matches!(&callee.kind, ExprKind::FieldAccess { field, .. } if field.name == "to_string")
        && receiver.as_ref().is_some_and(|value| {
            type_is_stringifiable(&state.solver.substitution().apply(&value.ty))
        })
    {
        if let Some(value) = receiver.take() {
            let dicts = value.dict_ref_ids.clone();
            return make_typed(
                expr,
                TypedExprKindDraft::InterpolatedString {
                    segments: vec![TypedInterpolatedStringSegmentDraft::Expr(value)],
                },
                Type::builtin(BuiltinType::Str),
                dicts,
            );
        }
    }
    let (call_callee, call_qualification) = early_dispatch.as_ref().map_or(
        (desugared_callee.as_ref(), qualified_call.as_ref()),
        |dispatch| {
            (
                dispatch.desugared_callee.as_ref(),
                dispatch.qualified_call.as_ref(),
            )
        },
    );
    let arguments::ExpandedArguments {
        values: mut expanded_args,
        mut evaluation_order,
        default_inputs,
        mut piped_slot,
        has_declaration_slots,
    } = arguments::expand(
        callee,
        call_callee,
        call_qualification,
        arguments::ArgumentSources {
            operands: args,
            receiver: implicit_receiver.as_ref(),
            from_pipe,
            backward,
        },
        state,
    );
    let shuffle_method = implicit_receiver.is_some()
        && matches!(call_callee.map(|callee| &callee.kind),
            Some(ExprKind::Identifier(ident)) if ident.name == "std.random.shuffle")
        && expanded_args.len() == 2;
    let default_operands = match default_operands::DefaultOperands::prepare(
        expr.span,
        &mut expanded_args,
        &mut evaluation_order,
        &default_inputs,
        state,
    ) {
        Ok(operands) => operands,
        Err(violation) => {
            state.violations.push(violation);
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                Vec::new(),
            );
        }
    };
    let constructor_call = match constructors::check(expr, callee, &mut expanded_args, state) {
        std::ops::ControlFlow::Break(result) => return result,
        std::ops::ControlFlow::Continue(constructor) => constructor,
    };
    if constructor_call.is_some() {
        qualified_call = None;
        desugared_callee = None;
        method_call = None;
        receiver_method_call = None;
    }
    if let (Some((_, Type::Arrow { result, .. })), Some(expected)) = (&constructor_call, expected) {
        let expected = state.solver.substitution().apply(expected);
        let expected = expand_type_aliases(&expected, state.env, state.violations);
        if matches!((result.as_ref(), &expected),
            (Type::App { constructor: actual, .. }, Type::App { constructor: wanted, .. })
            if actual == wanted)
        {
            unify_with_span(
                state.env, state.solver, expected, result.as_ref().clone(), expr.span, state.violations,
            );
        }
    }
    // 宣言が解決済みなら、引数を読む前に戻り値の期待型から得られる情報を渡す。
    let mut expected_parameters = constructor_call
        .as_ref()
        .map(|(_, ty)| ty.clone())
        .or_else(|| {
            let callee = early_dispatch
                .as_ref()
                .and_then(|dispatch| dispatch.desugared_callee.as_ref())
                .or(desugared_callee.as_ref())
                .unwrap_or(callee);
            if is_value_member(callee, state.env) {
                return None;
            }
            let name = render_qualified_access(callee)?;
            // 別のモジュールの実装の関数は、選ばれたときだけ参照できる。
            let selected = early_dispatch
                .as_ref()
                .and_then(|dispatch| dispatch.resolved_impl.as_ref())
                .is_some_and(|implementation| implementation.function_name == name);
            let binding = if selected {
                state.env.lookup(&name)
            } else {
                state.env.lookup_source(&name)
            };
            let scheme = &binding?.scheme;
            // 宣言の型変数のまま渡すと、引数の構築子の型引数が呼び出しをまたいで固定される。
            let mut ty = scheme.instantiate(state.var_gen);
            let wanted = match (&ty, expected, &expected_success) {
                (Type::Arrow { result, .. }, Some(wanted), _) => Some((result.as_ref(), wanted)),
                // `try f(…)` では、成功した値の型が分かっている。
                (Type::Arrow { result, .. }, None, Some(wanted)) => {
                    obligations::success_type(result).map(|success| (success, wanted))
                }
                _ => None,
            };
            if let Some((result, wanted)) = wanted {
                // 仮の照合で宣言の型変数や呼び出し側の未決定変数を固定しない。
                // 後段の通常の呼び出し検査で制約・効果・型の不一致を検査する。
                if !scheme.quantifiers.is_empty() {
                    let wanted = state.solver.substitution().apply(wanted);
                    if wanted.free_type_variables().is_empty() {
                        let mut context = crate::typeck::ConstraintSolver::new();
                        let pattern = expand_type_aliases(result, state.env, state.violations);
                        let wanted = expand_type_aliases(&wanted, state.env, state.violations);
                        if context.unify(pattern, wanted).is_ok() {
                            ty = context.substitution().apply(&ty);
                        }
                    }
                }
            }
            Some(ty)
        })
        .and_then(|ty| match ty {
            Type::Arrow { parameters, .. } => Some(parameters),
            _ => None,
        })
        .unwrap_or_default();
    if constructor_call.is_some() {
        for parameter in &mut expected_parameters {
            *parameter = state.solver.substitution().apply(parameter);
        }
    }
    if shuffle_method && expected_parameters.len() == 2 {
        expected_parameters.swap(0, 1);
    }
    let mut typed_args = match &default_operands {
        Some(operands) => {
            operands.infer_initial(&expanded_args, receiver, &expected_parameters, state)
        }
        None => arguments::infer_initial(&expanded_args, receiver, &expected_parameters, state),
    };
    if shuffle_method {
        // ソース順で受け手を評価し、既存の shuffle には乱数源を先に渡す。
        expanded_args.swap(0, 1);
        typed_args.swap(0, 1);
        piped_slot = piped_slot.map(|slot| 1 - slot);
        evaluation_order = vec![1, 0];
    }
    // TraitMethodImpl carries a canonical proof and is relatively large. Allocate it on the heap
    // so recursive infer_expr frames in a long method chain do not overflow
    // the default test thread stack.
    let dispatch::DispatchOutcome {
        mut qualified_call,
        desugared_callee,
        resolved_impl,
        resolved_receiver_ty,
        dict_dispatch_call,
        dict_dispatch_return,
        trait_resolution_failed,
        ..
    } = early_dispatch
        .map(|mut outcome| {
            if outcome.select_by_arguments {
                dispatch::select_by_arguments(expr, callee, &typed_args, &mut outcome, state);
            }
            outcome
        })
        .unwrap_or_else(|| {
            dispatch::resolve(
                expr,
                callee,
                syntax::CallSyntax {
                    qualified_call,
                    desugared_callee,
                    method_call,
                    receiver_method_call,
                },
                &mut expanded_args,
                &mut typed_args,
                explicit_witness,
                None,
                state,
            )
        });
    if !trait_resolution_failed {
        check_property_use(callee, qualified_call.as_ref(), is_member_access, state);
    }
    // `T.decode(value)` の第1引数は、レシーバーではない。
    let static_dictionary_call = dict_dispatch_call
        && static_target.is_some()
        && qualified_call.as_ref().is_some_and(|call| {
            !dispatch::call_has_receiver(call.owner.as_deref(), call.name.as_deref(), state)
        });
    let callee_expr = desugared_callee.as_ref().unwrap_or(callee);
    let signature::CallSignature {
        mut callee_result,
        callee_trait_obligations,
        invocation_types,
        factory_type_arguments,
        direct_callee_name,
        param_types,
        result_type,
        skip_signature_unify,
    } = signature::infer(
        callee_expr,
        expanded_args.len(),
        &typed_args,
        &constructor_call,
        signature::SignatureDispatch {
            qualified_call: &qualified_call,
            resolved_impl: &resolved_impl,
            dict_dispatch_call,
            dict_dispatch_return: &dict_dispatch_return,
            trait_resolution_failed,
            static_target: static_target.as_ref(),
        },
        state,
    );
    if let (Some(target), Some(call), Some(_)) = (
        &static_target,
        &qualified_call,
        resolved_impl
            .as_ref()
            .filter(|implementation| !implementation.has_receiver),
    ) {
        // `impl<T> Decode for List<T>` の `T` を、選んだ型から決める。
        let declared = signature::dictionary_signature(call, &typed_args, Some(target), state)
            .and_then(|(_, _, result, _)| result);
        if let (Some(declared), Type::Arrow { result, .. }) = (declared, &callee_result.ty) {
            unify_with_span(
                state.env,
                state.solver,
                declared,
                result.as_ref().clone(),
                expr.span,
                state.violations,
            );
        }
    }
    if let Some((value, operator)) = backward.filter(|_| !has_declaration_slots) {
        if let Type::Arrow { parameters, .. } = &callee_result.ty {
            let implicit = usize::from(implicit_receiver.is_some());
            if parameters.len() == implicit {
                state
                    .violations
                    .push(TypecheckViolation::backward_pipe_no_parameter(operator));
            } else if typed_args.len() == parameters.len() + 1 {
                let slot = parameters.len() - implicit;
                let mut violation =
                    TypecheckViolation::named_arg_duplicate(value.span, slot.to_string());
                let mut note = super::super::ViolationNote::plain("先に指定した実引数です。");
                note.span = args.get(slot - 1).map(|argument| argument.span);
                violation.notes.push(note);
                state.violations.push(violation);
            }
        }
    }
    let is_constructor = !dict_dispatch_call
        && !trait_resolution_failed
        && (constructor_call.is_some()
            || matches!(&callee_expr.kind, ExprKind::Identifier(ident)
                if matches!(ident.name.as_str(), "Some" | "Ok" | "Err")
                && state.env.lookup_source(&ident.name).is_none()));
    let extern_binding = match &callee_result.kind {
        TypedExprKindDraft::Identifier { ident } => state
            .env
            .lookup_surface_metadata(&ident.name)
            .filter(|metadata| metadata.role == SurfaceRole::UserExtern)
            .map(|metadata| metadata.canonical_name.as_ref().unwrap_or(&ident.name).clone()),
        _ => None,
    };
    parameters::bind(
        expr,
        callee_expr,
        &mut typed_args,
        &expanded_args,
        parameters::ParameterSignature {
            callee_ty: &callee_result.ty,
            param_types: &param_types,
            result_type: &result_type,
            std_api_id: callee_result.std_api_id,
            is_extern: extern_binding.is_some(),
            dict_dispatch_call,
            skip_signature_unify,
            self_receiver: resolved_impl
                .as_ref()
                .is_some_and(|implementation| implementation.has_receiver)
                || (resolved_receiver_ty.is_some()
                    && (dict_dispatch_call && !static_dictionary_call
                        || qualified_call.as_ref().is_some_and(|call| {
                            matches!(call.kind, super::super::typed::QualifiedCallKind::TypeMethod)
                        }))),
        },
        state,
    );
    if let Some(operands) = &default_operands {
        operands.infer_defaults(&expanded_args, &mut typed_args, state);
    }
    for (index, (arg, expected)) in typed_args.iter_mut().zip(&param_types).enumerate() {
        super::comparison::prepare_reference(arg, expected, call_site, index, state);
    }
    obligations::attach(
        &expanded_args,
        &mut typed_args,
        &param_types,
        obligations::ObligationState {
            env: state.env,
            var_gen: state.var_gen,
            solver: state.solver,
            dict_refs: state.dict_refs,
            violations: state.violations,
            context: state.context,
        },
    );
    callbacks::bind_collector_output(
        expr.span,
        callee_result.std_api_id,
        &callee_trait_obligations,
        state,
    );
    obligations::determine_by_result(
        &callee_trait_obligations,
        &result_type,
        expected,
        expected_success.as_ref(),
        state,
    );
    let callee_trait_proofs = validate_call_trait_obligations(
        &callee_trait_obligations,
        state.solver.substitution(),
        state.env,
        state.context,
        expr.span,
        state.violations,
    );
    bind_associated_type_obligations(
        &callee_trait_obligations,
        &callee_trait_proofs,
        expr.span,
        state,
    );

    let iter_collect_callbacks = callbacks::iter_collect(
        expr.span,
        callee_result.std_api_id,
        &callee_trait_proofs,
        callbacks::CallbackState {
            env: state.env,
            var_gen: state.var_gen,
            violations: state.violations,
            context: state.context,
        },
    );
    if callee_result.std_api_id == Some(callbacks::TRY_COLLECT) {
        if let Some((witness, _)) = &iter_collect_callbacks {
            callbacks::bind_try_collect_result(
                expr.span,
                &param_types,
                &result_type,
                witness,
                state,
            );
        }
    }
    let io_stream_callback = callbacks::io_stream(
        expr.span,
        callee_result.std_api_id,
        &callee_trait_proofs,
        state.env,
        state.var_gen,
        state.context,
    );

    let mut dict_ids = dictionary::collect(
        expr.span,
        &mut typed_args,
        callee_trait_proofs,
        dictionary::DictionaryInputs {
            callee_result: &callee_result,
            obligations: &callee_trait_obligations,
            result_type: &result_type,
            resolved_impl: resolved_impl.as_deref(),
            resolved_receiver_ty: resolved_receiver_ty.as_ref(),
        },
        dictionary::DictionaryState {
            solver: state.solver,
            dict_refs: state.dict_refs,
            constraints: state.constraints,
            trait_method_impls: state.context.trait_method_impls,
        },
    );

    if let Some((callbacks, collect_error_audit)) = iter_collect_callbacks {
        typed_args.extend(callbacks.map(Box::new));
        if callee_result.std_api_id == Some(callbacks::TRY_COLLECT) {
            typed_args.push(Box::new(callbacks::collector_audit_argument(
                expr.span,
                collect_error_audit,
            )));
        }
    }
    if let Some(callback) = io_stream_callback {
        typed_args.push(Box::new(callback));
    }

    if !state.context.in_unsafe_block
        && state
            .solver
            .substitution()
            .apply(&callee_result.ty)
            .requires_unsafe_call()
    {
        let name = qualified_call
            .as_ref()
            .and_then(|call| call.name.as_deref())
            .or(direct_callee_name.as_deref())
            .unwrap_or("関数値");
        state.violations.push(TypecheckViolation::unsafe_call_required(
            expr.span,
            name,
            from_pipe || backward.is_some(),
        ));
    }
    let indirect_c = super::c_function_pointer_parts(&callee_result.ty).is_some();
    if matches!(
        callee_result.std_api_id,
        Some(CALLBACK_BIND | CALLBACK_FREE)
    ) && !state.context.in_unsafe_block
    {
        state.violations.push(TypecheckViolation::ffi_call_boundary(
            expr.span,
            direct_callee_name.as_deref().unwrap_or("CallbackHandle"),
            "ffi.contract.unsafe_required",
            "C コールバックの登録と解放は `unsafe` 式または `unsafe { ... }` で囲んでください",
        ));
    }
    if (extern_binding.is_some() || indirect_c) && !state.context.in_unsafe_block {
        state.violations.push(TypecheckViolation::ffi_call_boundary(
            expr.span,
            extern_binding.as_deref().unwrap_or("FnPtr"),
            "ffi.contract.unsafe_required",
            "C ABI の呼び出しは `unsafe` 式または `unsafe { ... }` で囲んでください",
        ));
    }
    buffered::rewrite(
        expr,
        &mut callee_result,
        &mut typed_args,
        &mut qualified_call,
        &mut dict_ids,
        &result_type,
        state,
    );
    if !evaluation_order.is_empty() {
        evaluation_order.extend(evaluation_order.len()..typed_args.len());
        if evaluation_order.iter().copied().eq(0..typed_args.len()) {
            evaluation_order.clear();
        }
    }
    if let Some(call) = qualified_call.as_mut() {
        let callee_def_id = match &callee_result.kind {
            TypedExprKindDraft::Identifier { ident } => Some(ident.name.as_str()),
            _ => None,
        };
        attach_resolved_call_identity(
            call,
            resolved_impl.as_deref(),
            resolved_receiver_ty.as_ref(),
            callee_def_id,
            typed_args.len(),
        );
        if let Some(plan) = call.evaluation.as_mut() {
            if dict_dispatch_call && call.witness.is_some() {
                plan.receiver_evaluations = u8::from(!static_dictionary_call);
            }
            if !evaluation_order.is_empty() {
                plan.argument_order = evaluation_order.iter().map(|slot| *slot as u32).collect();
            }
        }
    }
    let std_api_id = callee_result.std_api_id;
    let runtime_call_id = callee_result.runtime_call_id;
    let resolved_function = resolved_function.or_else(|| {
        let TypedExprKindDraft::Identifier { ident } = &callee_result.kind else {
            return None;
        };
        state
            .env
            .lookup_source(&ident.name)
            .or_else(|| {
                let canonical =
                    super::super::normalize_builtin_member_alias(&ident.name, state.env)?;
                state.env.lookup_source(&canonical)
            })
            .and_then(|binding| binding.semantic_definition.clone())
    });
    let mut resolved_result_type = state.solver.substitution().apply(&result_type);
    if extern_binding.is_some()
        && matches!(&callee_result.ty, Type::Arrow { parameters, .. } if parameters.iter().any(|ty|
            reml_mir::c_scalar::CFunctionPointer::from_callback_type_token(&ty.label()).is_some()))
    {
        resolved_result_type = Type::app(
            "Result",
            vec![resolved_result_type, Type::app("FfiError", Vec::new())],
        );
    }
    let invoked_latent_effects = apply_execution_graph_call_contract(
        std_api_id,
        &mut resolved_result_type,
        &typed_args,
        &expanded_args,
        state.env,
        state.solver.substitution(),
        state.violations,
    );
    let piped_operand = piped_slot.map(|slot| {
        let name = format!("__reml_pipe${call_site}");
        bind_operand(&mut typed_args[slot], &name)
    });
    let mut typed_call = make_typed(
        expr,
        TypedExprKindDraft::Call {
            callee: Box::new(callee_result),
            args: typed_args.into_iter().map(|arg| *arg).collect(),
            qualified: qualified_call,
            extern_binding,
            resolved_function,
            invoked_latent_effects,
            invocation_types,
            evaluation_order,
            is_constructor,
        },
        resolved_result_type,
        dict_ids,
    );
    typed_call.std_api_id = std_api_id;
    typed_call.runtime_call_id = runtime_call_id;
    let mut typed_call = super::comparison::assert_equal(typed_call, call_site, state);
    if !factory_type_arguments.is_empty()
        && super::super::factory_generalization::allows(&typed_call, state.env)
    {
        typed_call.factory_layout = Some(super::super::FactoryLayoutDraft::Candidate(
            factory_type_arguments,
        ));
    }
    let call = match default_operands {
        Some(operands) => operands.bind_arguments(typed_call),
        None => typed_call,
    };
    match piped_operand {
        Some(statement) => with_operand_bindings(call, vec![statement]),
        None => call,
    }
}
