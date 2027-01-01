//! Constrains ordinary arguments first and passes the expected signature to lambda arguments.
use reml_contracts::stdlib::{v3::graphics_parameter_ownership, Ownership};

use super::super::super::{
    coerce_array_literal_to_expected_list, coerce_numeric_literal, decode_limits,
    expand_type_aliases, infer_expr_boxed, infer_lambda_with_expected_signature, read_borrowed_string, untuple_arrow_parameters, unify_with_span,
    validate_raw_memory_copy_constraint,
    validate_std_encode_json_number_constraint, validate_std_math_constraint, Constraint,
    stream_borrow, ExpectedLambdaSignature, Expr, ExprKind, InferState, StdApiId, TraitObligation, Type, TypedExprDraft,
    TypedExprKindDraft,
};
pub(super) struct ParameterSignature<'a> {
    pub(super) callee_ty: &'a Type,
    pub(super) param_types: &'a [Type],
    pub(super) result_type: &'a Type,
    pub(super) std_api_id: Option<StdApiId>,
    pub(super) is_extern: bool,
    pub(super) dict_dispatch_call: bool,
    pub(super) skip_signature_unify: bool,
    /// The first argument is the receiver of a resolved inherent or trait method.
    pub(super) self_receiver: bool,
    /// 呼び先の制約。`&write R` の `R` が `Reader` か `Writer` かを調べる。
    pub(super) obligations: &'a [TraitObligation],
    /// Reml で書いた `std.io.binary` の関数。最初の引数の資源を借りる。
    pub(super) binary_io: bool,
}
/// 数値の引数に `float` だけを受け取る標準の数学関数か。
fn accepts_only_float(id: StdApiId) -> bool {
    [
        "std.math.exp",
        "std.math.log",
        "std.math.sin",
        "std.math.sqrt",
        "std.math.tan",
    ]
    .into_iter()
    .any(|path| id == StdApiId::from_canonical_path(path))
}

pub(super) fn bind(
    expr: &Expr,
    callee_expr: &Expr,
    typed_args: &mut [Box<TypedExprDraft>],
    expanded_args: &[Expr],
    signature: ParameterSignature<'_>,
    state: &mut InferState<'_, '_>,
) {
    let ParameterSignature {
        callee_ty,
        param_types,
        result_type,
        std_api_id,
        is_extern,
        dict_dispatch_call,
        skip_signature_unify,
        self_receiver,
        obligations,
        binary_io,
    } = signature;
    // Unify the callee with an arrow type to require a function.
    let callee_arrow = Type::arrow(param_types.to_vec(), result_type.clone())
        .with_call_safety(callee_ty.requires_unsafe_call());
    if !dict_dispatch_call && !skip_signature_unify {
        state.stats.constraints += 1;
        state.metrics.record_constraint("call.signature");
        state
            .constraints
            .push(Constraint::equal(callee_ty.clone(), callee_arrow.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            callee_arrow.clone(),
            callee_ty.clone(),
            callee_expr.span(),
            state.violations,
        );
    }

    // Bind ordinary arguments first to make the expected type as concrete as possible.
    for (index, (arg_result, param_ty)) in typed_args.iter_mut().zip(param_types.iter()).enumerate()
    {
        let is_lambda = expanded_args
            .get(index)
            .map(|arg| matches!(arg.kind, ExprKind::Lambda { .. }))
            .unwrap_or(false);
        if is_lambda {
            continue;
        }
        let expected = state.solver.substitution().apply(param_ty);
        if arg_result
            .std_api_id
            .is_some_and(reml_contracts::stdlib::v3::is_storage_projection)
            && !matches!(expected, Type::Ref { .. })
        {
            state
                .violations
                .push(super::super::super::TypecheckViolation::unique_ownership(
                    arg_result.span,
                    "ownership.storage.borrow_escape",
                    "格納要素の借用は読み取り借用引数に直接渡してください。",
                    Vec::new(),
                ));
        }
        coerce_array_literal_to_expected_list(arg_result, &expected);
        if matches!(expected, Type::Var(_)) && std_api_id.is_some_and(accepts_only_float) {
            // 型引数を持つが、使える型は `float` だけなので、引数の型は決まっている。
            coerce_numeric_literal(
                arg_result,
                &Type::builtin(crate::typeck::BuiltinType::Float),
            );
        } else {
            coerce_numeric_literal(arg_result, &expected);
            super::super::function_address::coerce(arg_result, &expected, state);
        }
        if !is_extern && matches!(expected, Type::Builtin(crate::typeck::BuiltinType::Str)) {
            read_borrowed_string(arg_result, state.solver);
        }
        if stream_borrow::std_argument(std_api_id, binary_io, index) {
            stream_borrow::read(arg_result, state.env, state.context, state.solver);
        }
        let array_borrow = if is_extern {
            None
        } else {
            coerce_fixed_array_borrow(arg_result, expanded_args.get(index), &expected, state)
        };
        let sharing = index == 0
            && std_api_id.is_some_and(|id| {
                use reml_contracts::stdlib::v3::{
                    BUFFER_SHARE, BUFFER_VIEW, SLOT_SHARE, TABLE_SHARE,
                };
                id == StdApiId::from_canonical_path(BUFFER_SHARE)
                    || id == StdApiId::from_canonical_path(SLOT_SHARE)
                    || id == StdApiId::from_canonical_path(BUFFER_VIEW)
                    || id == StdApiId::from_canonical_path(TABLE_SHARE)
            });
        coerce_storage_borrow(arg_result, &expected, sharing, state);
        if self_receiver && index == 0 {
            read_shared_receiver(arg_result, &expected, state);
        }
        if !is_extern {
            coerce_sum_place(arg_result, &expected, state);
            coerce_record_read(arg_result, &expected, state);
        }
        decode_limits::validate_argument(
            std_api_id,
            index,
            arg_result,
            &expected,
            state.env,
            state.violations,
        );
        let foreign_borrow = is_extern
            .then(|| super::super::super::c_structs::shared_reference_target(&expected, state.env))
            .flatten();
        let borrowed_slice = array_borrow
            .or_else(|| slice_argument_type(&arg_result.ty, &expected, is_extern, state));
        if is_extern && matches!(&expected, Type::Ref { target, mutable: true }
            if matches!(target.as_ref(), Type::Slice { .. }))
        {
            validate_mutable_slice_argument(index, expanded_args, state);
        }
        let param_ty = mutable_local_borrow_target(
            std_api_id,
            index,
            expanded_args.get(index),
            &arg_result.ty,
            &expected,
            state,
        )
        .or_else(|| (!is_extern).then(|| shared_sum_borrow_target(&arg_result.ty, &expected, state)).flatten())
        .or_else(|| shared_ref_borrow_target(std_api_id, index, &arg_result.ty, &expected, state))
        .or_else(|| (!is_extern).then(|| shared_string_borrow_target(&arg_result.ty, &expected, state)).flatten())
        .or_else(|| {
            (self_receiver && index == 0)
                .then(|| shared_receiver_borrow_target(&arg_result.ty, &expected, state))
                .flatten()
        })
        .or_else(|| {
            (!is_extern)
                .then(|| {
                    stream_borrow::parameter_target(
                        &arg_result.ty, &expected, obligations, state.env, state.context, state.solver,
                    )
                })
                .flatten()
        })
        .or(foreign_borrow)
        .or(borrowed_slice.as_ref())
        .unwrap_or(param_ty);
        state.stats.constraints += 1;
        state.metrics.record_constraint("call.param");
        state
            .constraints
            .push(Constraint::equal(arg_result.ty.clone(), param_ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            param_ty.clone(),
            arg_result.ty.clone(),
            arg_result.span,
            state.violations,
        );
        if index == 0 {
            super::super::super::c_structs::bind_pointer_field(
                std_api_id, arg_result, expanded_args.get(1), param_types, result_type, state,
            );
        }
    }

    // After constraining ordinary arguments, infer the lambda argument again using the expected signature.
    for (index, (arg_result, param_ty)) in typed_args.iter_mut().zip(param_types.iter()).enumerate()
    {
        let Some(arg_expr) = expanded_args.get(index) else {
            continue;
        };
        let ExprKind::Lambda {
            params,
            ret_type,
            body,
            arrow,
        } = &arg_expr.kind
        else {
            continue;
        };
        let expected = state.solver.substitution().apply(param_ty);
        let expected_count = match &expected {
            Type::Arrow { parameters, .. } => Some(parameters.len()),
            _ => None,
        };
        let params = &*untuple_arrow_parameters(params, *arrow, expected_count);
        *arg_result = match &expected {
            Type::Arrow {
                parameters, result, ..
            } if params.len() == parameters.len() => {
                Box::new(infer_lambda_with_expected_signature(
                    arg_expr,
                    params,
                    ret_type.as_ref(),
                    body,
                    state,
                    ExpectedLambdaSignature {
                        params: parameters,
                        result,
                    },
                ))
            }
            // A generic slot such as the payload of Ok can receive a function value.
            _ => infer_expr_boxed(arg_expr, state),
        };
        coerce_array_literal_to_expected_list(arg_result, &expected);
        super::super::function_address::coerce(arg_result, &expected, state);
        state.stats.constraints += 1;
        state.metrics.record_constraint("call.param");
        state
            .constraints
            .push(Constraint::equal(arg_result.ty.clone(), param_ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            param_ty.clone(),
            arg_result.ty.clone(),
            arg_result.span,
            state.violations,
        );
    }

    validate_raw_memory_copy_constraint(
        std_api_id,
        typed_args,
        state.solver.substitution(),
        state.context,
        expr.span,
        state.violations,
    );
    super::super::super::c_structs::validate_pointer_access(
        std_api_id,
        expr.span,
        state.context.in_unsafe_block,
        state.violations,
    );
    validate_std_encode_json_number_constraint(
        std_api_id,
        typed_args,
        state.solver.substitution(),
        state.violations,
    );
    validate_std_math_constraint(
        std_api_id,
        typed_args,
        result_type,
        expr.span,
        state,
    );
}

fn coerce_record_read(
    argument: &mut TypedExprDraft,
    expected: &Type,
    state: &mut InferState<'_, '_>,
) {
    let Type::Ref { target, mutable: false } = expected else {
        return;
    };
    // 借用したレコードの子は、`Copy` でも値を取り出さずに借用を渡す。
    let place = match &argument.kind {
        TypedExprKindDraft::Identifier { .. } => true,
        TypedExprKindDraft::FieldAccess { target, .. } => matches!(target.ty, Type::Ref { .. }),
        _ => false,
    };
    if matches!(target.as_ref(), Type::Record { .. }) && place {
        let actual = state.solver.substitution().apply(&argument.ty);
        let actual = expand_type_aliases(&actual, state.env, state.violations);
        if matches!(actual, Type::Record { .. }) {
            argument.ty = Type::reference(actual, false);
        }
    }
}

fn coerce_sum_place(argument: &mut TypedExprDraft, expected: &Type, state: &mut InferState<'_, '_>) {
    use super::super::super::algebraic_place;

    let Type::Ref { target, mutable } = expected else {
        return;
    };
    if !algebraic_place::is_sum(target, state.env) || !algebraic_place::can_borrow(target, state) {
        return;
    }
    let actual = state.solver.substitution().apply(&argument.ty);
    if !mutable && matches!(&actual, Type::Ref { target: referent, mutable: true } if referent == target) {
        use super::super::super::{make_typed, BuiltinType, Literal, LiteralKind};

        let source = Expr::literal(Literal { value: LiteralKind::Unit }, argument.span);
        let unit = make_typed(&source, TypedExprKindDraft::Literal(Literal { value: LiteralKind::Unit }),
            Type::builtin(BuiltinType::Unit), Vec::new());
        argument.kind = TypedExprKindDraft::Binary {
            operator: reml_mir::SUM_PLACE_READ.into(),
            left: Box::new(argument.clone()),
            right: Box::new(unit),
        };
        argument.ty = expected.clone();
    } else if *mutable && actual == **target {
        let writable_local = matches!(&argument.kind, TypedExprKindDraft::Identifier { ident }
            if state.env.lookup_source(&ident.name).is_some_and(|binding|
                binding.mutable && binding.local_var_span.is_some()));
        if writable_local {
            argument.ty = expected.clone();
        } else {
            state.violations.push(super::super::super::TypecheckViolation::mutable_local_borrow_required(argument.span));
        }
    }
}

fn shared_sum_borrow_target<'a>(
    actual: &Type,
    expected: &'a Type,
    state: &InferState<'_, '_>,
) -> Option<&'a Type> {
    use super::super::super::{immutable, TypeDeclKind};

    let Type::Ref { target, mutable: false } = expected else {
        return None;
    };
    let Type::App { constructor, .. } = target.as_ref() else {
        return None;
    };
    if state.solver.substitution().apply(actual) != **target
        || !state.env.lookup_type_decl(constructor).is_some_and(|decl| decl.kind == TypeDeclKind::Sum)
    {
        return None;
    }
    let proof = immutable::requirement_proof(
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
    );
    (proof(&immutable::identity(), target) == Some(true)
        && proof(&immutable::shareable_identity(), target) == Some(true))
        .then_some(target)
}

// A `&self` method borrows its receiver for the duration of the call. As with owned sums,
// only values that are immutable and shareable can be lent without changing representation.
fn shared_receiver_borrow_target<'a>(
    actual: &Type,
    expected: &'a Type,
    state: &InferState<'_, '_>,
) -> Option<&'a Type> {
    let Type::Ref { target, mutable: false } = expected else {
        return None;
    };
    let actual = state.solver.substitution().apply(actual);
    match actual {
        Type::Ref { .. } => return None,
        // A generic receiver is dispatched through its dictionary, whose method takes the value.
        Type::Var(_) => return Some(target),
        // 関数の値は変更できず、借用しても表現が変わらない。
        Type::Arrow { .. } => return Some(target),
        _ => {}
    }
    is_shareable(&actual, state).then_some(target)
}

// A `self` method can read a borrowed receiver when copying the reference cannot be observed.
fn read_shared_receiver(
    argument: &mut TypedExprDraft,
    expected: &Type,
    state: &mut InferState<'_, '_>,
) {
    let actual = state.solver.substitution().apply(&argument.ty);
    let Type::Ref {
        target,
        mutable: false,
    } = &actual
    else {
        return;
    };
    if !matches!(expected, Type::Ref { .. } | Type::Var(_)) && is_shareable(target, state) {
        argument.ty = (**target).clone();
    }
}

fn is_shareable(ty: &Type, state: &InferState<'_, '_>) -> bool {
    use super::super::super::immutable;

    let proof = immutable::requirement_proof(
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
    );
    proof(&immutable::identity(), ty) == Some(true)
        && proof(&immutable::shareable_identity(), ty) == Some(true)
}

// A `&string` parameter borrows an owned string for the duration of the call.
// Both have the same runtime representation, so only the expected type changes.
fn shared_string_borrow_target<'a>(
    actual: &Type,
    expected: &'a Type,
    state: &InferState<'_, '_>,
) -> Option<&'a Type> {
    let Type::Ref { target, mutable: false } = expected else {
        return None;
    };
    let string = Type::builtin(crate::typeck::BuiltinType::Str);
    (**target == string && state.solver.substitution().apply(actual) == string).then_some(target)
}

fn slice_argument_type(
    argument: &Type,
    expected: &Type,
    is_extern: bool,
    state: &InferState<'_, '_>,
) -> Option<Type> {
    let target = match expected {
        Type::Ref { target, mutable } if !mutable || is_extern => target.as_ref(),
        _ => expected,
    };
    let Type::Slice { element } = target else {
        return None;
    };
    match state.solver.substitution().apply(argument) {
        Type::FixedArray { length, .. } => Some(Type::fixed_array((**element).clone(), length)),
        Type::Slice { .. } => Some(Type::slice((**element).clone())),
        _ => None,
    }
}

fn validate_mutable_slice_argument(index: usize, args: &[Expr], state: &mut InferState<'_, '_>) {
    use super::super::super::TypecheckViolation;

    let argument = &args[index];
    let ExprKind::Identifier(name) = &argument.kind else {
        state.violations.push(TypecheckViolation::mutable_local_borrow_required(argument.span));
        return;
    };
    if !state.env.lookup_source(&name.name)
        .is_some_and(|binding| binding.mutable && binding.local_var_span.is_some())
    {
        state.violations.push(TypecheckViolation::mutable_local_borrow_required(argument.span));
    }
    if args.iter().enumerate().any(|(other_index, other)| other_index != index
        && matches!(&other.kind, ExprKind::Identifier(other) if other.name == name.name))
    {
        state.violations.push(TypecheckViolation::unique_ownership(
            argument.span,
            "ownership.ffi.buffer_borrow_conflict",
            "可変の C 領域を同じ呼び出しの別の引数に渡せません。",
            Vec::new(),
        ));
    }
}

fn coerce_storage_borrow(
    argument: &mut TypedExprDraft,
    expected: &Type,
    sharing: bool,
    state: &mut InferState<'_, '_>,
) {
    let Type::Ref { target, mutable } = expected else {
        return;
    };
    if !matches!(target.as_ref(), Type::App { constructor, arguments }
    if match constructor.as_str() {
        "Slot" | "Buffer" | "Queue" => arguments.len() == 1,
        "TextBuilder" => arguments.is_empty(),
        "ReadView" => !mutable && arguments.len() == 1,
        "Table" => arguments.len() == 2,
        _ => false,
    }) {
        return;
    }

    let actual = state.solver.substitution().apply(&argument.ty);
    let actual = expand_type_aliases(&actual, state.env, state.violations);
    if sharing && matches!(&actual, Type::Ref { .. }) {
        state
            .violations
            .push(super::super::super::TypecheckViolation::unique_ownership(
                argument.span,
                "ownership.storage.share_requires_owner",
                "共有先やライブビューを作るには所有するハンドルを渡してください。",
                Vec::new(),
            ));
    }
    let actual = match actual {
        Type::Ref { mutable: false, .. } if *mutable => return,
        Type::Ref { target, .. } => *target,
        ty => ty,
    };
    argument.ty = Type::reference(actual, *mutable);

    // 格納位置を表す射影では、元の束縛を移動せずに受け手を得る。
    let mut place = argument;
    loop {
        match &mut place.kind {
            TypedExprKindDraft::FieldAccess { target, .. }
            | TypedExprKindDraft::TupleAccess { target, .. }
            | TypedExprKindDraft::Index { target, .. } => place = target,
            TypedExprKindDraft::Identifier { .. } => {
                if !matches!(place.ty, Type::Ref { .. }) {
                    place.ty = Type::reference(place.ty.clone(), *mutable);
                }
                break;
            }
            _ => break,
        }
    }
}

fn coerce_fixed_array_borrow(
    argument: &mut TypedExprDraft,
    source: Option<&Expr>,
    expected: &Type,
    state: &mut InferState<'_, '_>,
) -> Option<Type> {
    let Type::Ref { target, mutable } = expected else {
        return None;
    };
    let slice_element = match target.as_ref() {
        Type::Slice { element } if is_integer(element) => Some(element),
        ty if is_borrowable_fixed_array(ty) => None,
        _ => return None,
    };
    let actual = state.solver.substitution().apply(&argument.ty);
    let actual = expand_type_aliases(&actual, state.env, state.violations);
    let actual = match actual {
        Type::Ref { target, mutable: writable } if !mutable || writable => *target,
        owned if is_borrowable_fixed_array(&owned) => {
            if *mutable {
                let local = matches!(source.map(|expr| &expr.kind), Some(ExprKind::Identifier(ident))
                    if state.env.lookup_source(&ident.name)
                        .is_some_and(|binding| binding.mutable && binding.local_var_span.is_some()));
                if !local {
                    state.violations.push(super::super::super::TypecheckViolation::mutable_local_borrow_required(argument.span));
                    return None;
                }
            }
            owned
        }
        _ => return None,
    };
    if matches!(&actual, Type::Slice { element } if slice_element.is_some() && is_integer(element)) {
        argument.ty = Type::reference(actual, *mutable);
        return Some(expected.clone());
    }
    let Type::FixedArray { element, length } = &actual else {
        return None;
    };
    if slice_element.is_some() && !is_integer(element) {
        return None;
    }
    if !is_borrowable_fixed_array(&actual) {
        return None;
    }
    let expected_array = slice_element.map(|element| {
        Type::reference(Type::fixed_array((**element).clone(), *length), *mutable)
    });
    argument.ty = Type::reference(actual, *mutable);
    expected_array
}

fn is_borrowable_fixed_array(ty: &Type) -> bool {
    matches!(ty, Type::FixedArray { element, .. }
        if is_array_scalar(element)
            || matches!(element.as_ref(), Type::FixedArray { element, .. } if is_array_scalar(element)))
}

fn is_array_scalar(ty: &Type) -> bool {
    is_integer(ty) || is_float64(ty)
}

fn is_float64(ty: &Type) -> bool {
    matches!(ty, Type::Builtin(crate::typeck::BuiltinType::Float))
}

fn is_integer(ty: &Type) -> bool {
    matches!(ty, Type::Builtin(builtin) if builtin.is_integer())
}

fn shared_ref_borrow_target<'a>(
    id: Option<StdApiId>,
    index: usize,
    argument: &'a Type,
    expected: &'a Type,
    state: &mut InferState<'_, '_>,
) -> Option<&'a Type> {
    let Type::Ref {
        target,
        mutable: false,
    } = expected
    else {
        return None;
    };
    let shared_socket = index == 0
        && id.is_some_and(|id| {
            id == StdApiId::from_canonical_path("profile.net.tcp.close")
                || id == StdApiId::from_canonical_path("profile.net.udp.close")
                || id == StdApiId::from_canonical_path("profile.net.tcp.local_address")
                || id == StdApiId::from_canonical_path("profile.net.udp.local_address")
        });
    let graphics_borrow =
        id.and_then(|id| graphics_parameter_ownership(id, index)) == Some(Ownership::Borrowed)
            || (id.is_none() && graphics_handle(target, state));
    if !(shared_socket
        || graphics_borrow
        || matches!(target.as_ref(), Type::App { constructor, .. } if constructor == "Ref"))
    {
        return None;
    }
    // 共有借用と可変借用は、この呼び出しでは同じハンドルを読み取り用に渡す。
    match state.solver.substitution().apply(argument) {
        Type::Ref {
            target: referent,
            mutable: true,
        } if graphics_borrow && referent == *target => Some(argument),
        Type::Ref { .. } => None,
        _ => Some(target),
    }
}

// 利用者の関数も、解決済みのプロファイルが導入した所有型だけを一時的に借りる。
fn graphics_handle(target: &Type, state: &InferState<'_, '_>) -> bool {
    matches!(target, Type::App { .. })
        && super::super::super::cursor_ownership::is_graphics_owner(&target.label(), &|name| {
            state.env.lookup_type_decl(name)
        })
}

fn mutable_local_borrow_target<'a>(
    id: Option<StdApiId>,
    index: usize,
    argument: Option<&Expr>,
    argument_type: &Type,
    expected: &'a Type,
    state: &mut InferState<'_, '_>,
) -> Option<&'a Type> {
    const MUTABLE_RECEIVER_APIS: &[StdApiId] = &[
        StdApiId::from_canonical_path("profile.host.event.post"),
        StdApiId::from_canonical_path("profile.host.event.receive"),
        StdApiId::from_canonical_path("profile.host.event.suspend"),
        StdApiId::from_canonical_path("profile.host.event.resume"),
        StdApiId::from_canonical_path("official.archive.entries"),
        StdApiId::from_canonical_path("official.archive.extract"),
        StdApiId::from_canonical_path("profile.net.tcp.accept"),
        StdApiId::from_canonical_path("profile.net.tcp.read"),
        StdApiId::from_canonical_path("profile.net.tcp.shutdown"),
        StdApiId::from_canonical_path("profile.net.tcp.write"),
        StdApiId::from_canonical_path("profile.net.udp.receive_from"),
        StdApiId::from_canonical_path("profile.net.udp.send_to"),
    ];
    let Type::Ref {
        target,
        mutable: true,
    } = expected
    else {
        return None;
    };
    let graphics_borrow =
        id.and_then(|id| graphics_parameter_ownership(id, index)) == Some(Ownership::BorrowedMut)
            || (id.is_none() && graphics_handle(target, state));
    let mutable_receiver = index == 0 && id.is_some_and(|id| MUTABLE_RECEIVER_APIS.contains(&id));
    const DATABASE_RECEIVER_APIS: &[StdApiId] = &[
        StdApiId::from_canonical_path("official.db.query.prepare"),
        StdApiId::from_canonical_path("official.db.query.execute"),
        StdApiId::from_canonical_path("official.db.query.execute_with_args"),
        StdApiId::from_canonical_path("official.db.query.query"),
        StdApiId::from_canonical_path("official.db.query.query_with_args"),
        StdApiId::from_canonical_path("official.db.query.next"),
        StdApiId::from_canonical_path("official.db.transaction.begin"),
    ];
    let database_receiver = index == 0 && id.is_some_and(|id| DATABASE_RECEIVER_APIS.contains(&id));
    let actual = state.solver.substitution().apply(argument_type);
    let database_session = database_receiver
        && matches!(target.as_ref(), Type::Var(_))
        && matches!(&actual, Type::App { constructor, .. } if matches!(constructor.as_str(), "Connection" | "PooledConnection" | "Transaction"));
    if !(graphics_borrow || mutable_receiver || database_receiver)
        || (actual != **target && !database_session)
    {
        return None;
    }
    let argument = argument?;
    let mutable_local = matches!(&argument.kind, ExprKind::Identifier(ident)
        if state.env.lookup_source(&ident.name)
            .is_some_and(|binding| binding.mutable && binding.local_var_span.is_some()));
    if !mutable_local {
        state.violations.push(
            super::super::super::TypecheckViolation::mutable_local_borrow_required(argument.span),
        );
    }
    // 参照はこの呼び出しでだけ使い、実行時はABIの可変借用引数に同じ値を渡す。
    Some(target)
}
