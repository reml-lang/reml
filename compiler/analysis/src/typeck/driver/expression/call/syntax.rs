//! Resolves static and receiver call syntax using a read-only type environment.
use super::super::super::{
    is_value_member, lookup_qualified_type_constructor, normalize_builtin_member_alias,
    render_qualified_access, resolve_qualified_call, resolve_static_member_callee,
    static_trait_function_exists, static_traits, trait_method_exists, type_from_annotation, typed,
    BuiltinType, Expr, ExprKind, FunctionContext, Ident, Span, Type, TypeAnnot, TypeEnv, TypeKind,
    TypecheckViolation,
};
use super::super::type_selection;
pub(super) struct CallSyntax {
    pub(super) qualified_call: Option<typed::QualifiedCall>,
    pub(super) desugared_callee: Option<Expr>,
    pub(super) method_call: Option<(Expr, String, Span)>,
    pub(super) receiver_method_call: Option<(Expr, String, Span)>,
}
pub(super) fn resolve(
    callee: &Expr,
    context: FunctionContext<'_>,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) -> Option<CallSyntax> {
    if let ExprKind::TypeSelection { owner, item } = &callee.kind {
        let selection = type_selection::resolve(
            owner,
            item,
            callee.span,
            context.type_generics,
            env,
            violations,
        )?;
        let qualified_call = selection.inherent_owner.map(|owner| typed::QualifiedCall {
            kind: typed::QualifiedCallKind::TypeAssoc,
            impl_id: Some(owner.clone()),
            owner: Some(owner),
            name: Some(item.name.clone()),
            witness: None,
            identity: None,
            evaluation: None,
        });
        return Some(CallSyntax {
            qualified_call,
            desugared_callee: Some(Expr::identifier(selection.ident)),
            method_call: None,
            receiver_method_call: None,
        });
    }
    let mut qualified_call = resolve_qualified_call(callee, context.trait_names, env);
    // Shorten the qualified name only when the declaration identities match.
    // This keeps a standard trait call from resolving to a same-named local or imported trait.
    if let Some(call) = qualified_call.as_mut() {
        if matches!(call.kind, typed::QualifiedCallKind::TraitMethod) {
            if let Some(identity) = call
                .owner
                .as_deref()
                .and_then(|name| env.trait_identity(name))
            {
                if env.trait_identity(&identity.declaration_name) == Some(identity) {
                    call.owner = Some(identity.declaration_name.clone());
                }
            }
        }
    }
    let mut desugared_callee = None;
    let mut method_call = None;
    let mut receiver_method_call = None;
    if let ExprKind::FieldAccess {
        target,
        field,
        static_access,
    } = &callee.kind
    {
        use reml_contracts::stdlib::v3::{BUFFER_GENERATE, BUFFER_NEW};
        if field.name == "generate"
            && matches!(&target.kind, ExprKind::Identifier(ident) if ident.name == "Buffer")
            && env.lookup_source("Buffer").is_some_and(|binding| {
                binding.local_value_span.is_none() && !binding.module_value && !binding.mutable
            })
            && env.lookup_surface_metadata("Buffer")
                .and_then(|metadata| metadata.canonical_name.as_deref()) == Some(BUFFER_NEW)
            && env.lookup(BUFFER_GENERATE).is_some()
        {
            return Some(CallSyntax {
                qualified_call: None,
                desugared_callee: Some(Expr::identifier(Ident { name: BUFFER_GENERATE.into(), span: field.span })),
                method_call: None,
                receiver_method_call: None,
            });
        }
        let value_member = is_value_member(callee, env);
        let qualified_name = if value_member {
            None
        } else {
            render_qualified_access(callee)
        };
        let has_resolved_static_owner = qualified_call.is_some()
            || qualified_name.as_deref().is_some_and(|name| {
                lookup_qualified_type_constructor(env, name, *static_access).is_some()
            });
        if let Some(qualified_name) = qualified_name {
            let resolved_name =
                normalize_builtin_member_alias(&qualified_name, env).unwrap_or(qualified_name);
            if env.lookup(resolved_name.as_str()).is_some() {
                desugared_callee = Some(Expr::identifier(Ident {
                    name: resolved_name,
                    span: callee.span(),
                }));
            }
        }
        let static_callee = if value_member {
            None
        } else {
            resolve_static_member_callee(target, &field.name, env)
        };
        if env.has_editor_type_references()
            && static_callee
                .as_ref()
                .is_some_and(|name| env.is_inherent_item(name))
        {
            if let Some(name) = render_qualified_access(target) {
                if let Some(binding) = env.lookup_type_decl(&name) {
                    let owner = Ident {
                        name,
                        span: target.span(),
                    };
                    env.record_editor_type_reference(&owner, binding);
                }
            }
        }
        if desugared_callee.is_none() {
            if let Some(resolved_name) = static_callee.as_ref() {
                desugared_callee = Some(Expr::identifier(Ident {
                    name: resolved_name.clone(),
                    span: field.span,
                }));
            }
        }
        if desugared_callee.is_none()
            && static_callee.is_none()
            && !has_resolved_static_owner
            && trait_method_exists(context.trait_method_impls, field.name.as_str())
        {
            method_call = Some(((**target).clone(), field.name.clone(), field.span));
        }
        if desugared_callee.is_none() && method_call.is_none() && !has_resolved_static_owner {
            receiver_method_call = Some(((**target).clone(), field.name.clone(), field.span));
        }
    }
    Some(CallSyntax {
        qualified_call,
        desugared_callee,
        method_call,
        receiver_method_call,
    })
}

pub(super) fn explicit_witness(
    callee: &Expr,
    context: FunctionContext<'_>,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) -> (Option<Type>, Vec<Type>) {
    if let ExprKind::WitnessSelection {
        trait_ref,
        self_type,
        ..
    } = &callee.kind
    {
        let target = type_from_annotation(self_type, context.type_generics, env, violations);
        let arguments = match &trait_ref.kind {
            TypeKind::App { args, .. } => args
                .iter()
                .filter_map(|argument| {
                    type_from_annotation(argument, context.type_generics, env, violations)
                })
                .collect(),
            _ => Vec::new(),
        };
        (target, arguments)
    } else {
        (None, Vec::new())
    }
}

/// `T.decode(value)` のように型から選んだトレイトの関数を、`via(Trait for T)::decode` と同じ形にする。
///
/// 型そのものが持つ項目を先に使い、レシーバーを取るメソッドは対象にしない。
pub(super) fn static_trait_selection(
    callee: &Expr,
    context: FunctionContext<'_>,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) -> Option<Expr> {
    let (owner, item) = match &callee.kind {
        ExprKind::TypeSelection { owner, item } => ((**owner).clone(), item),
        ExprKind::FieldAccess { target, field, .. } if !is_value_member(callee, env) => {
            let name = render_qualified_access(target)?;
            let owner = TypeAnnot {
                kind: TypeKind::Ident {
                    name: Ident {
                        name,
                        span: target.span(),
                    },
                },
                annotation_kind: None,
                span: target.span(),
            };
            (owner, field)
        }
        _ => return None,
    };
    let bounded = |name: &str| {
        context
            .type_generics
            .is_some_and(|generics| generics.contains_key(name))
    };
    if let (ExprKind::FieldAccess { target, .. }, TypeKind::Ident { name }) =
        (&callee.kind, &owner.kind)
    {
        let names_type = bounded(&name.name)
            || env.lookup_type_decl(&name.name).is_some()
            || matches!(type_from_annotation(&owner, None, env, &mut Vec::new()),
                Some(Type::Builtin(builtin)) if builtin != BuiltinType::Unknown);
        if !names_type
            || env.trait_identity(&name.name).is_some()
            || resolve_static_member_callee(target, &item.name, env).is_some()
            || render_qualified_access(callee).is_some_and(|name| env.lookup(&name).is_some())
        {
            return None;
        }
    }
    if !static_trait_function_exists(context, &item.name, env) {
        return None;
    }
    let mut ignored = Vec::new();
    if matches!(callee.kind, ExprKind::TypeSelection { .. })
        && type_selection::resolve(
            &owner,
            item,
            callee.span,
            context.type_generics,
            env,
            &mut ignored,
        )
        .is_some()
    {
        return None;
    }
    let ty = type_from_annotation(&owner, context.type_generics, env, &mut ignored)?;
    let mut traits = static_traits(&ty, &item.name, context, env);
    traits.sort();
    traits.dedup();
    if traits.len() > 1 {
        violations.push(TypecheckViolation::trait_method_ambiguous(
            item.span,
            &item.name,
            &ty.label(),
            traits.clone(),
        ));
    }
    let name = traits.into_iter().next()?;
    Some(Expr {
        kind: ExprKind::WitnessSelection {
            trait_ref: Box::new(TypeAnnot {
                kind: TypeKind::Ident {
                    name: Ident {
                        name,
                        span: item.span,
                    },
                },
                annotation_kind: None,
                span: item.span,
            }),
            self_type: Box::new(owner),
            item: item.clone(),
        },
        span: callee.span,
    })
}
