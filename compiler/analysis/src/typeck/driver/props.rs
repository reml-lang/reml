//! 算出プロパティ `prop` の宣言の収集と、参照先の判定。

use super::*;

/// `trait` と `impl` の `prop` を型環境に記録する。
pub(super) fn register(decls: &[Decl], env: &mut TypeEnv) {
    for decl in decls {
        match &decl.kind {
            DeclKind::Trait(declaration) => register_trait(declaration, env),
            DeclKind::Impl(implementation) if implementation.trait_ref.is_none() => {
                let owner = implementation.target.render();
                for item in &implementation.items {
                    if let ImplItem::Function(function) = item {
                        if function.is_prop {
                            env.insert_prop(&owner, &function.name.name);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn register_trait(declaration: &TraitDecl, env: &mut TypeEnv) {
    for item in &declaration.items {
        if let TraitItemKind::Function { signature, .. } = &item.kind {
            if signature.is_prop {
                env.insert_prop(&declaration.name.name, &signature.name.name);
            }
        }
    }
}

/// 別のモジュールの型の `prop` を記録する鍵。型名の修飾を落とす処理にかからない形にし、
/// 同じ名前の型を持つモジュール同士を区別する。
pub(super) fn imported_key(owner: &str) -> String {
    owner.split('<').next().unwrap_or(owner).replace('.', "/")
}

/// 固有の型の `prop` かを調べる。`module.Type` は取り込んだ宣言を見る。
pub(super) fn is_inherent_prop(env: &TypeEnv, owner: &str, name: &str) -> bool {
    let base = owner.split('<').next().unwrap_or(owner);
    if base.contains('.') {
        env.is_prop(&imported_key(base), name)
    } else {
        env.is_prop(owner, name)
    }
}

/// フィールドでない `value.name` が、受け手の型の `prop` を指すか調べる。
pub(super) fn is_receiver_prop(
    receiver: &Type,
    name: &str,
    state: &mut InferState<'_, '_>,
) -> bool {
    let receiver = pattern_referent(receiver);
    if matches!(receiver, Type::Var(_)) {
        return state.context.where_trait_obligations.iter().any(|bound| {
            state.solver.substitution().apply(&bound.target_ty) == *receiver
                && state
                    .env
                    .trait_declaration(&bound.trait_identity)
                    .is_some_and(|declaration| state.env.is_prop(&declaration.name.name, name))
        });
    }
    let Some(label) = impl_target_label_from_type(receiver) else {
        return false;
    };
    if matches!(
        expression::call::inherent_receiver_symbol(state.env, receiver, name),
        Ok(Some(_))
    ) {
        return is_inherent_prop(state.env, &label, name);
    }
    let (candidates, _, _) = resolve_trait_method_by_name(
        state.context.trait_method_impls,
        name,
        receiver,
        state.context,
        state.env,
        state.solver.substitution(),
    );
    candidates
        .iter()
        .any(|(trait_name, _)| state.env.is_prop(trait_name, name))
}

/// 宣言だけで分かる `prop` の名前の衝突と、`trait` との種類の違いを検出する。
pub(super) fn validate(module: &Module, imported_traits: &[TraitDecl]) -> Vec<TypecheckViolation> {
    let mut violations = Vec::new();
    let traits = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(declaration) => Some(declaration),
            _ => None,
        })
        .chain(imported_traits);
    let mut kinds = HashMap::new();
    for declaration in traits {
        for item in &declaration.items {
            if let TraitItemKind::Function { signature, .. } = &item.kind {
                let key = (declaration.name.name.clone(), signature.name.name.clone());
                if let Some(previous) = kinds.insert(key, signature.is_prop) {
                    if previous || signature.is_prop {
                        violations.push(conflict(
                            signature.name.span,
                            format!(
                                "トレイト `{}` の `{}` が重複しています。",
                                declaration.name.name, signature.name.name
                            ),
                        ));
                    }
                }
            }
        }
    }

    let mut fields = HashSet::new();
    for decl in &module.decls {
        let (owner, declared) = match &decl.kind {
            DeclKind::Struct(declaration) => (&declaration.name.name, &declaration.fields),
            DeclKind::Type { decl } => match &decl.body {
                Some(TypeDeclBody::Newtype { ty }) => match &ty.kind {
                    TypeKind::Record { fields } => (&decl.name.name, fields),
                    _ => continue,
                },
                _ => continue,
            },
            _ => continue,
        };
        fields.extend(
            declared
                .iter()
                .map(|field| (owner.clone(), field.label.name.clone())),
        );
    }

    let mut props = HashSet::new();
    let mut methods = HashSet::new();
    for decl in &module.decls {
        let DeclKind::Impl(implementation) = &decl.kind else {
            continue;
        };
        let Some(owner) = impl_target_root_name(&implementation.target) else {
            continue;
        };
        let trait_name = implementation
            .trait_ref
            .as_ref()
            .map(|reference| reference.name.name.clone());
        for item in &implementation.items {
            let ImplItem::Function(function) = item else {
                continue;
            };
            let name = function.name.name.clone();
            let span = function.name.span;
            if let Some(trait_name) = &trait_name {
                if let Some(&required) = kinds.get(&(trait_name.clone(), name.clone())) {
                    if required != function.is_prop {
                        let expected = if required { "prop" } else { "fn" };
                        violations.push(TypecheckViolation::property(
                            span,
                            "language.prop.kind_mismatch",
                            format!(
                                "`{trait_name}` の `{name}` は `{expected}` で実装してください。"
                            ),
                        ));
                    }
                }
            }
            let key = (owner.clone(), name.clone());
            if function.is_prop {
                if fields.contains(&key) {
                    violations.push(conflict(
                        span,
                        format!(
                            "型 `{owner}` のフィールドと算出プロパティが同じ名前 `{name}` です。"
                        ),
                    ));
                }
                if methods.contains(&key) {
                    violations.push(conflict(
                        span,
                        format!(
                            "型 `{owner}` のメソッドと算出プロパティが同じ名前 `{name}` です。"
                        ),
                    ));
                }
                // 別々のトレイトが同じ名前を持つ場合は、メソッドと同じく呼び出し側で解決する。
                if !props.insert((owner.clone(), name.clone(), trait_name.clone())) {
                    violations.push(conflict(
                        span,
                        format!("型 `{owner}` の算出プロパティ `{name}` が重複しています。"),
                    ));
                }
            } else {
                if props
                    .iter()
                    .any(|(prop_owner, prop, _)| *prop_owner == owner && *prop == name)
                {
                    violations.push(conflict(
                        span,
                        format!(
                            "型 `{owner}` のメソッドと算出プロパティが同じ名前 `{name}` です。"
                        ),
                    ));
                }
                methods.insert(key);
            }
        }
    }
    violations
}

fn conflict(span: Span, message: String) -> TypecheckViolation {
    TypecheckViolation::property(span, "language.prop.name_conflict", message)
}
