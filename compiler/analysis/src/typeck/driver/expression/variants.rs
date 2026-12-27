//! 文脈依存のバリアントと名前付きペイロードを既存のコンストラクタへ展開する。
use super::super::{
    expand_type_aliases, infer_expr_with_expected, lookup_contextual_constructor,
    lookup_imported_type_decl, lookup_qualified_type_constructor, make_typed, BuiltinType, Expr,
    ExprKind, Ident, InferState, Literal, LiteralKind, Type, TypeConstructorBinding, TypeEnv,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use crate::parser::ast::{
    DeclKind, Function, Module, RecordField, TypeDeclBody, TypeDeclVariantPayload, Visibility,
};

fn field_default_name(owner: &str, variant: &str, field: &str) -> String {
    format!("__reml_variant_default${owner}${variant}${field}")
}

pub(super) fn complete_constructor_record(
    binding: &TypeConstructorBinding,
    args: &mut [Expr],
    env: &TypeEnv,
) {
    let Some(TypeDeclVariantPayload::Record {
        fields: declared, ..
    }) = &binding.payload
    else {
        return;
    };
    let [argument] = args else {
        return;
    };
    let ExprKind::Literal(Literal {
        value: LiteralKind::Record {
            type_name: None,
            fields,
        },
    }) = &mut argument.kind
    else {
        return;
    };
    let span = argument.span;
    let variant = binding.name.rsplit("::").next().unwrap_or(&binding.name);
    for field in declared {
        let Some(default) = &field.default_expr else {
            continue;
        };
        if fields
            .iter()
            .any(|provided| provided.key.name == field.label.name)
        {
            continue;
        }
        let name = field_default_name(&binding.parent, variant, &field.label.name);
        let value = if env.lookup(&name).is_some() {
            default_call(name, span)
        } else {
            default.clone()
        };
        fields.push(RecordField {
            quoted: false,
            key: Ident {
                name: field.label.name.clone(),
                span,
            },
            value,
        });
    }
}

fn default_call(name: String, span: crate::span::Span) -> Expr {
    Expr::call(Expr::identifier(Ident { name, span }), Vec::new(), span)
}

/// 別ファイルから見える型には、既定式本体の代わりに定義元の関数を登録する。
pub(in crate::typeck::driver) fn link_default_fields(
    original: &crate::parser::ast::Decl,
    qualified: &mut crate::parser::ast::Decl,
    module_path: &str,
) {
    if original.visibility != Visibility::Public {
        return;
    }
    let (DeclKind::Type { decl: original }, DeclKind::Type { decl: qualified }) =
        (&original.kind, &mut qualified.kind)
    else {
        return;
    };
    let (
        Some(TypeDeclBody::Sum {
            variants: original_variants,
        }),
        Some(TypeDeclBody::Sum {
            variants: qualified_variants,
        }),
    ) = (&original.body, &mut qualified.body)
    else {
        return;
    };
    for (original_variant, qualified_variant) in original_variants.iter().zip(qualified_variants) {
        let (
            Some(TypeDeclVariantPayload::Record {
                fields: original_fields,
                ..
            }),
            Some(TypeDeclVariantPayload::Record {
                fields: qualified_fields,
                ..
            }),
        ) = (&original_variant.payload, &mut qualified_variant.payload)
        else {
            continue;
        };
        for (original_field, qualified_field) in original_fields.iter().zip(qualified_fields) {
            if let Some(default) = &original_field.default_expr {
                let helper = field_default_name(
                    &original.name.name,
                    &original_variant.name.name,
                    &original_field.label.name,
                );
                qualified_field.default_expr = Some(default_call(
                    format!("root.{module_path}.{helper}"),
                    default.span,
                ));
            }
        }
    }
}

/// 既定式を宣言側で型検査し、利用側の局所名から独立した呼び出しへ落とす。
pub(in crate::typeck::driver) fn default_functions(
    module: &Module,
    only_public_types: bool,
) -> Vec<Function> {
    let mut functions = Vec::new();
    for declaration in &module.decls {
        if only_public_types && declaration.visibility != Visibility::Public {
            continue;
        }
        let DeclKind::Type { decl } = &declaration.kind else {
            continue;
        };
        let Some(TypeDeclBody::Sum { variants }) = &decl.body else {
            continue;
        };
        for variant in variants {
            let Some(TypeDeclVariantPayload::Record { fields, .. }) = &variant.payload else {
                continue;
            };
            for field in fields {
                let Some(default) = &field.default_expr else {
                    continue;
                };
                functions.push(Function {
                    name: Ident {
                        name: field_default_name(
                            &decl.name.name,
                            &variant.name.name,
                            &field.label.name,
                        ),
                        span: field.label.span,
                    },
                    qualified_name: None,
                    visibility: Visibility::Private,
                    generics: decl.generics.clone(),
                    params: Vec::new(),
                    body: default.clone(),
                    ret_type: Some(field.ty.clone()),
                    where_clause: Vec::new(),
                    effect: None,
                    is_async: false,
                    is_unsafe: false,
                    is_prop: false,
                    span: default.span,
                    attrs: Vec::new(),
                });
            }
        }
    }
    functions
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let (name, args, fields) = match &expr.kind {
        ExprKind::Identifier(name) if name.name.starts_with('.') => (name, None, None),
        ExprKind::Call { callee, args } => match &callee.kind {
            ExprKind::Identifier(name) if name.name.starts_with('.') => (name, Some(args), None),
            _ => return None,
        },
        ExprKind::Literal(Literal {
            value:
                LiteralKind::Record {
                    type_name: Some(name),
                    fields,
                },
        }) => (name, None, Some(fields)),
        _ => return None,
    };

    let binding = if let Some(variant) = name.name.strip_prefix('.') {
        let target = expected.map(|expected| {
            let resolved = state.solver.substitution().apply(expected);
            let target = match resolved {
                Type::Arrow { result, .. } if args.is_none() && fields.is_none() => *result,
                other => other,
            };
            expand_type_aliases(&target, state.env, state.violations)
        });
        let binding = target
            .as_ref()
            .and_then(|ty| lookup_contextual_constructor(state.env, ty, variant));
        let Some(binding) = binding else {
            let message = match target {
                Some(ty) => format!("型 `{ty}` からバリアント `{}` を選べません。", name.name),
                None => format!(
                    "バリアント `{}` の型を注釈するか、所属型を指定してください。",
                    name.name
                ),
            };
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    name.span,
                    "type.constructor.context_required",
                    message,
                ));
            return Some(make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                Vec::new(),
            ));
        };
        binding
    } else {
        // 名前付きレコードや C 構造体と同名なら従来の型名の解決を優先する。
        if state.env.lookup_type_decl(&name.name).is_some()
            || lookup_imported_type_decl(state.env, &name.name).is_some()
        {
            return None;
        }
        if name.name.contains('.') {
            lookup_qualified_type_constructor(state.env, &name.name, false)?
        } else {
            state.env.lookup_source_type_constructor(&name.name)?
        }
    };

    let variant = binding.name.rsplit("::").next().unwrap_or(&binding.name);
    let args = match fields {
        Some(fields) => {
            let Some(TypeDeclVariantPayload::Record { .. }) = &binding.payload else {
                state
                    .violations
                    .push(TypecheckViolation::record_field_error(
                        name.span,
                        "type.constructor.record_payload_required",
                        format!(
                            "`{}` はレコード引数を取るバリアントではありません。",
                            name.name
                        ),
                    ));
                return Some(make_typed(
                    expr,
                    TypedExprKindDraft::Unknown,
                    Type::builtin(BuiltinType::Unknown),
                    Vec::new(),
                ));
            };
            Some(vec![Expr::literal(
                Literal {
                    value: LiteralKind::Record {
                        type_name: None,
                        fields: fields.clone(),
                    },
                },
                expr.span,
            )])
        }
        None => args.cloned(),
    };

    let callee = Expr {
        span: name.span,
        kind: ExprKind::FieldAccess {
            target: Box::new(Expr::identifier(Ident {
                name: binding.parent.clone(),
                span: name.span,
            })),
            field: Ident {
                name: variant.into(),
                span: name.span,
            },
            static_access: true,
        },
    };
    let expanded = match args {
        Some(args) => Expr::call(callee, args, expr.span),
        None => callee,
    };
    Some(infer_expr_with_expected(&expanded, expected, state))
}
