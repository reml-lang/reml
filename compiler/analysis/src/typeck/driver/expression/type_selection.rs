//! `type(T).item` の `T` を型名前空間で解決する。

use super::super::{
    canonical_impl_type_label, is_memory_layout_query, make_typed, type_from_annotation,
    type_from_annotation_kind_with_generics, BuiltinType, Expr, ExprKind, HashMap, Ident,
    InferState, Literal, LiteralKind, Span, Type, TypeAliasResolver, TypeAnnot, TypeEnv, TypeKind,
    TypeVariable, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(super) struct ResolvedSelection {
    pub(super) ident: Ident,
    pub(super) inherent_owner: Option<String>,
}

pub(super) fn resolve(
    owner: &TypeAnnot,
    item: &Ident,
    span: Span,
    generics: Option<&HashMap<String, TypeVariable>>,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) -> Option<ResolvedSelection> {
    if let Some(argument) = memory_layout_argument(owner, env) {
        // バックエンドが読み取るMIRのレイアウト問い合わせを引き継ぐ。
        let argument = memory_layout_token(argument, generics, env);
        let name = format!("type(MemoryLayout<{argument}>)::{}", item.name);
        if is_memory_layout_query(&name) {
            return Some(ResolvedSelection {
                ident: Ident { name, span },
                inherent_owner: None,
            });
        }
    } else {
        let violation_start = violations.len();
        let mut resolver = TypeAliasResolver::new(env, violations);
        resolver.require_declared_path = true;
        let ty = type_from_annotation_kind_with_generics(
            &owner.kind,
            owner.span,
            None,
            None,
            &mut resolver,
        )?;
        if violations[violation_start..]
            .iter()
            .any(|violation| !violation.is_warning())
        {
            return None;
        }
        let target = canonical_impl_type_label(&ty);
        let name = format!("impl__{target}__{}", item.name);
        if env.is_inherent_item(&name) {
            return Some(ResolvedSelection {
                ident: Ident {
                    name,
                    span: item.span,
                },
                inherent_owner: Some(target),
            });
        }
        match super::call::inherent_receiver_symbol(env, &ty, &item.name) {
            Ok(Some(name)) if env.is_inherent_item(&name) => {
                let suffix = format!("__{}", item.name);
                // 別のモジュールの型は `module.impl__Type__item` と登録される。
                let owner = name
                    .split_once("impl__")?
                    .1
                    .strip_suffix(&suffix)?
                    .to_owned();
                return Some(ResolvedSelection {
                    ident: Ident { name, span: item.span },
                    inherent_owner: Some(owner),
                });
            }
            Err(matches) => {
                violations.push(TypecheckViolation::inherent_method_ambiguous(
                    item.span, &item.name, &target, matches,
                ));
                return None;
            }
            Ok(_) => {}
        }
    }
    violations.push(TypecheckViolation::value_unresolved_ident(
        item.span,
        &format!("type({}).{}", owner.render(), item.name),
    ));
    None
}

/// 問い合わせる型を、式の型と同じ表記にする。型引数は型変数で表し、同名の宣言と区別する。
fn memory_layout_token(
    argument: &TypeAnnot,
    generics: Option<&HashMap<String, TypeVariable>>,
    env: &TypeEnv,
) -> String {
    let mut unresolved = Vec::new();
    let Some(ty) = type_from_annotation(argument, generics, env, &mut unresolved) else {
        return argument.render();
    };
    if let Some(binding) = super::super::c_struct_binding(&ty, env) {
        return binding.name.clone();
    }
    if unresolved.is_empty() && ty != Type::builtin(BuiltinType::Unknown) {
        ty.label()
    } else {
        argument.render()
    }
}

fn memory_layout_argument<'a>(owner: &'a TypeAnnot, env: &TypeEnv) -> Option<&'a TypeAnnot> {
    let TypeKind::App { callee, args } = &owner.kind else {
        return None;
    };
    let [argument] = args.as_slice() else {
        return None;
    };
    (callee.name == "MemoryLayout" && env.lookup_type_decl(&callee.name).is_none())
        .then_some(argument)
}

pub(super) fn infer_offset_call(
    expr: &Expr,
    callee: &Expr,
    args: &[Expr],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let ExprKind::TypeSelection { owner, item } = &callee.kind else {
        return None;
    };
    let argument = memory_layout_argument(owner, state.env)?;
    if item.name != "offset_of" {
        return None;
    }
    let error = |message: String, span, state: &mut InferState<'_, '_>| {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                span,
                "type.struct.offset_of_invalid",
                message,
            ));
        make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            Type::builtin(BuiltinType::MemoryOffset),
            Vec::new(),
        )
    };
    let [Expr {
        kind:
            ExprKind::Literal(Literal {
                value: LiteralKind::String { value, .. },
                ..
            }),
        span,
        ..
    }] = args
    else {
        return Some(error(
            "`offset_of` の引数にはフィールド名の文字列リテラルを一つ指定します".into(),
            expr.span,
            state,
        ));
    };
    let binding = type_from_annotation(argument, state.context.type_generics, state.env, state.violations)
        .and_then(|ty| super::super::c_struct_binding(&ty, state.env));
    let Some(binding) = binding else {
        return Some(error(
            "`offset_of` の対象には C 互換の構造体を指定します".into(),
            argument.span,
            state,
        ));
    };
    if !binding
        .record_fields
        .iter()
        .any(|field| &field.label.name == value)
    {
        return Some(error(
            format!(
                "構造体 `{}` にフィールド `{value}` はありません",
                binding.name
            ),
            *span,
            state,
        ));
    }
    let ident = Ident {
        name: format!("type(MemoryLayout<{}>)::offset_of({value})", binding.name),
        span: expr.span,
    };
    Some(make_typed(
        expr,
        TypedExprKindDraft::Identifier { ident },
        Type::builtin(BuiltinType::MemoryOffset),
        Vec::new(),
    ))
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    owner: &TypeAnnot,
    item: &Ident,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    match resolve(
        owner,
        item,
        expr.span,
        state.context.type_generics,
        state.env,
        state.violations,
    ) {
        Some(selection) => super::identifier::infer(
            &Expr::identifier(selection.ident),
            &mut super::NameLookupState::borrow(state),
        ),
        None => make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            state.var_gen.fresh_type(),
            Vec::new(),
        ),
    }
}

pub(super) fn infer_c_layout_call(
    expr: &Expr,
    callee: &Expr,
    args: &[Expr],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    use super::super::{infer_expr_with_state, render_qualified_access, unify_with_span};
    use super::operand_bindings::{bind_operand, with_operand_bindings};
    use reml_contracts::target_layout::c_struct::{description_name, VALIDATE_C_STRUCT_LAYOUT};

    let callee_name = render_qualified_access(callee)?;
    let validate = match callee_name.as_str() {
        "std.interop.c.struct.repr_c" => false,
        "std.interop.c.struct.validate_layout" => true,
        _ => return None,
    };
    let str_type = Type::builtin(BuiltinType::Str);
    let field_type = Type::record([
        ("name".into(), str_type.clone()),
        ("offset".into(), Type::builtin(BuiltinType::MemoryOffset)),
        ("ty".into(), str_type.clone()),
    ]);
    let layout_type = Type::record([
        ("align".into(), Type::builtin(BuiltinType::MemorySize)),
        ("fields".into(), Type::app("List", vec![field_type])),
        ("name".into(), str_type.clone()),
        ("size".into(), Type::builtin(BuiltinType::MemorySize)),
    ]);
    let return_type = if validate {
        Type::app("Result", vec![Type::builtin(BuiltinType::Unit), str_type])
    } else {
        layout_type.clone()
    };
    let error = |argument_span, message: &str, state: &mut InferState<'_, '_>| {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                argument_span,
                "type.struct.layout_argument",
                message.into(),
            ));
        make_typed(
            expr,
            TypedExprKindDraft::Unknown,
            return_type.clone(),
            Vec::new(),
        )
    };
    if args.len() != 1 + usize::from(validate) {
        return Some(error(
            expr.span,
            "C 構造体の配置操作の引数の個数が一致しません",
            state,
        ));
    }
    let mut input = infer_expr_with_state(&args[0], state);
    let resolved = state.solver.substitution().apply(&input.ty);
    let Some(binding) = super::super::c_struct_binding(&resolved, state.env) else {
        return Some(error(
            args[0].span,
            "第1引数に C 互換構造体を指定してください",
            state,
        ));
    };
    let ident = Ident {
        name: description_name(&binding.name),
        span: expr.span,
    };
    let layout = make_typed(
        expr,
        TypedExprKindDraft::Identifier { ident },
        layout_type.clone(),
        Vec::new(),
    );
    let input_name = format!("__reml_layout${}", state.metrics.typed_exprs);
    let input_binding = bind_operand(&mut input, &input_name);
    let result = if validate {
        let observation = infer_expr_with_state(&args[1], state);
        unify_with_span(
            state.env,
            state.solver,
            layout_type,
            observation.ty.clone(),
            observation.span,
            state.violations,
        );
        let ident = Ident {
            name: VALIDATE_C_STRUCT_LAYOUT.into(),
            span: callee.span,
        };
        let callee = make_typed(
            callee,
            TypedExprKindDraft::Identifier { ident },
            Type::builtin(BuiltinType::Unknown),
            Vec::new(),
        );
        make_typed(
            expr,
            TypedExprKindDraft::Call {
                callee: Box::new(callee),
                args: vec![layout, observation],
                qualified: None,
                extern_binding: None,
                resolved_function: None,
                invoked_latent_effects: Vec::new(),
                invocation_types: Vec::new(),
                evaluation_order: vec![0, 1],
                is_constructor: false,
            },
            return_type,
            Vec::new(),
        )
    } else {
        layout
    };
    Some(with_operand_bindings(result, vec![input_binding]))
}
