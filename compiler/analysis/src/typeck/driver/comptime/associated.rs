//! 型とトレイト実装を確定し、関連値をコンパイル時評価器へ渡す。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::super::{
    collect_trait_impl_index, collect_trait_method_impls, substitute_type_annotation,
    trait_method_identity_and_targets, ConstraintSolver, CurrentPackageContext, Decl, DeclKind,
    FunctionContext, Ident, ImplItem, Module, Pattern, PatternKind, TraitDecl,
    TraitEnvironmentSnapshot, TraitIdentity, TraitImplIndex, TraitItemKind, TraitMethodImplIndex,
    TraitProof, Type, TypeDeclBody, TypeEnv, TypeVarGen, TypecheckMetrics, TypecheckViolation,
    Visibility,
};
use super::named;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::typeck::driver) struct ComptimeImplHead {
    pub(in crate::typeck::driver) span: super::Span,
    pub(in crate::typeck::driver) identity: TraitIdentity,
    pub(in crate::typeck::driver) impl_id: String,
    pub(in crate::typeck::driver) label: String,
    pub(in crate::typeck::driver) target: Option<Type>,
    pub(in crate::typeck::driver) arguments: Vec<Option<Type>>,
    pub(in crate::typeck::driver) requirements: Vec<(TraitIdentity, Type, Vec<Type>)>,
    pub(in crate::typeck::driver) associated_types: BTreeMap<String, Type>,
    pub(in crate::typeck::driver) ready: bool,
    pub(in crate::typeck::driver) reads: BTreeSet<String>,
    pub(in crate::typeck::driver) output_reads: BTreeSet<String>,
}

#[derive(Debug)]
pub(in crate::typeck) struct ComptimeTraitScope {
    names: HashSet<String>,
    implementations: TraitImplIndex,
    methods: TraitMethodImplIndex,
    heads: Vec<ComptimeImplHead>,
}

impl ComptimeTraitScope {
    fn context(&self) -> FunctionContext<'_> {
        FunctionContext::module(&self.names, &self.methods, &self.implementations, None)
    }

    /// 選ばれた実装と、その制約を満たす実装の型を決めた値を記録する。
    pub(in crate::typeck::driver) fn record_proof_reads(&self, env: &TypeEnv, proof: &TraitProof) {
        if !env.tracks_comptime_dependencies() {
            return;
        }
        for head in self
            .heads
            .iter()
            .filter(|head| head.impl_id == proof.impl_id)
        {
            for name in &head.reads {
                env.record_comptime_impl_dependency(name, &head.label, head.span);
            }
        }
        for nested in &proof.nested {
            self.record_proof_reads(env, nested);
        }
    }

    /// 準備中の候補が型を解決するために参照した値を、呼び出し側の依存に加える。
    pub(in crate::typeck::driver) fn record_pending_reads(
        &self,
        env: &TypeEnv,
        trait_name: &str,
        item_name: &str,
        selection: Option<(&Type, &[Type])>,
    ) -> bool {
        if !env.tracks_comptime_dependencies() {
            return false;
        }
        let Some((identity, _)) =
            trait_method_identity_and_targets(&self.methods, trait_name, item_name, env)
        else {
            return false;
        };
        let mut visited = HashSet::new();
        self.record_pending_goal(env, identity, selection, &mut visited, 0)
    }

    fn record_pending_goal(
        &self,
        env: &TypeEnv,
        identity: &TraitIdentity,
        selection: Option<(&Type, &[Type])>,
        visited: &mut HashSet<(TraitIdentity, Vec<String>)>,
        depth: usize,
    ) -> bool {
        let key = selection.map_or_else(Vec::new, |(target, arguments)| {
            std::iter::once(target)
                .chain(arguments)
                .map(Type::label)
                .collect()
        });
        if depth >= 128
            || visited.len() >= super::super::TRAIT_SOLVER_MAX_FUEL
            || !visited.insert((identity.clone(), key))
        {
            return false;
        }
        let mut recorded = false;
        for head in self
            .heads
            .iter()
            .filter(|head| &head.identity == identity && !head.ready)
        {
            if match_head(
                head.target.as_ref(),
                head.arguments.iter().map(Option::as_ref),
                selection,
            )
            .is_some()
            {
                for name in &head.reads {
                    env.record_comptime_impl_dependency(name, &head.label, head.span);
                    recorded = true;
                }
            }
        }
        for entry in self
            .implementations
            .values()
            .flatten()
            .filter(|entry| &entry.trait_identity == identity)
        {
            let Some(solver) = match_head(
                Some(&entry.head_target),
                entry.head_arguments.iter().map(Some),
                selection,
            ) else {
                continue;
            };
            for requirement in &entry.requirements {
                let substitution = solver.substitution();
                let target = substitution.apply(&requirement.target_ty);
                let arguments = requirement
                    .arguments
                    .iter()
                    .map(|argument| substitution.apply(argument))
                    .collect::<Vec<_>>();
                recorded |= self.record_pending_goal(
                    env,
                    &requirement.trait_identity,
                    Some((&target, &arguments)),
                    visited,
                    depth + 1,
                );
            }
        }
        recorded
    }

    pub(super) fn select<'a>(
        &self,
        env: &'a TypeEnv,
        trait_name: &str,
        item_name: &str,
        target: &Type,
        arguments: &[Type],
        span: super::Span,
    ) -> Result<&'a super::TypedExpr, TypecheckViolation> {
        use super::super::{immutable, resolve_typed_requirement_entries, Substitution};
        let fail = |code, message| TypecheckViolation::record_field_error(span, code, message);
        if std::iter::once(target)
            .chain(arguments)
            .any(|ty| !ty.free_type_variables().is_empty())
        {
            return Err(fail(
                "comptime.associated_open_type",
                "型位置の関連値には、確定した自己型とトレイト型引数が必要です。".into(),
            ));
        }
        let Some((identity, items)) =
            trait_method_identity_and_targets(&self.methods, trait_name, item_name, env)
        else {
            return Err(fail(
                "comptime.associated_unresolved",
                format!("トレイト `{trait_name}` の関連値 `{item_name}` を解決できません。"),
            ));
        };
        let substitution = Substitution::default();
        let prove_builtin = immutable::requirement_proof(env, &[], &substitution);
        let outcome = resolve_typed_requirement_entries(
            identity,
            target,
            Some(arguments),
            &self.implementations,
            &prove_builtin,
        );
        let [selected] = outcome.candidates.as_slice() else {
            if outcome.candidates.is_empty() {
                self.record_pending_reads(env, trait_name, item_name, Some((target, arguments)));
            }
            return Err(fail(
                if outcome.candidates.is_empty() {
                    "typeclass.impl.missing"
                } else {
                    "typeclass.impl.ambiguous"
                },
                format!("関連値 `{trait_name}.{item_name}` の実装を一意に選べません。"),
            ));
        };
        let Some(item) = items.values().flatten().find(|item| {
            item.item_kind == "associated_const" && item.impl_id == selected.entry.impl_id
        }) else {
            return Err(fail(
                "comptime.associated_unresolved",
                format!("選択した実装に関連値 `{item_name}` がありません。"),
            ));
        };
        self.record_proof_reads(env, &selected.proof);
        env.record_comptime_length_request(&item.function_name);
        env.lookup(&item.function_name)
            .and_then(|binding| binding.comptime_value.as_deref())
            .ok_or_else(|| fail(
                "comptime.associated_requires_comptime",
                format!("関連値 `{trait_name}.{item_name}` を配列長に使うには `comptime let` が必要です。"),
            ))
    }
}

fn match_head<'a>(
    target: Option<&'a Type>,
    arguments: impl ExactSizeIterator<Item = Option<&'a Type>>,
    selection: Option<(&Type, &[Type])>,
) -> Option<ConstraintSolver> {
    let mut solver = ConstraintSolver::new();
    if let Some((actual_target, actual_arguments)) = selection {
        if arguments.len() != actual_arguments.len() {
            return None;
        }
        for (pattern, actual) in std::iter::once(target)
            .chain(arguments)
            .zip(std::iter::once(actual_target).chain(actual_arguments))
        {
            if let Some(pattern) = pattern {
                solver.unify(pattern.clone(), actual.clone()).ok()?;
            }
        }
    }
    Some(solver)
}

pub(in crate::typeck::driver) fn resolve_module_declarations(
    module: &Module,
    module_path: &str,
    imported_traits: &[TraitDecl],
    imported_snapshot: Option<&TraitEnvironmentSnapshot>,
    current_package: Option<CurrentPackageContext<'_>>,
    source_implementations: Option<&super::super::source_modules::traits::SourceImplementations>,
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    metrics: &mut TypecheckMetrics,
    violations: &mut Vec<TypecheckViolation>,
) {
    let has_comptime_contract = imported_traits
        .iter()
        .chain(module.decls.iter().filter_map(|decl| match &decl.kind {
            DeclKind::Trait(trait_decl) => Some(trait_decl),
            _ => None,
        }))
        .any(|decl| {
            decl.items.iter().any(|item| {
                matches!(
                    item.kind,
                    TraitItemKind::AssociatedConst { comptime: true, .. }
                )
            })
        });
    let has_staged_impl_item = module.decls.iter().any(|declaration| {
        matches!(&declaration.kind, DeclKind::Impl(implementation) if implementation.items.iter().any(|item| {
            matches!(item, ImplItem::Decl(Decl { kind: DeclKind::Const { comptime: true, .. }, .. }))
        }))
    });
    if !has_comptime_contract && !has_staged_impl_item {
        named::resolve_declarations(module, env, var_gen, metrics, violations);
        return;
    }

    let mut declarations = module
        .decls
        .iter()
        .filter(|decl| matches!(decl.kind, DeclKind::Let { comptime: true, .. }))
        .cloned()
        .collect::<Vec<_>>();

    declarations.extend(public_trait_defaults(module).map(|(owner, item)| {
        let TraitItemKind::AssociatedConst {
            name,
            type_annotation,
            default: Some(default),
            ..
        } = &item.kind
        else {
            unreachable!("公開されたコンパイル時の既定値を抽出済み");
        };
        let symbol = trait_default_symbol(module_path, &owner.name.name, &name.name);
        synthetic_value(
            Ident {
                name: symbol,
                span: name.span,
            },
            (**default).clone(),
            type_annotation.clone(),
            item.span,
        )
    }));
    for decl in &module.decls {
        let DeclKind::Impl(implementation) = &decl.kind else {
            continue;
        };
        let mut substitutions = HashMap::from([("Self".to_owned(), implementation.target.clone())]);
        for item in &implementation.items {
            if let ImplItem::Decl(Decl {
                kind: DeclKind::Type { decl },
                ..
            }) = item
            {
                if let Some(TypeDeclBody::Alias { ty }) = &decl.body {
                    substitutions.insert(decl.name.name.clone(), ty.clone());
                }
            }
        }
        for item in &implementation.items {
            let ImplItem::Decl(item) = item else { continue };
            let DeclKind::Const {
                comptime: true,
                name,
                value,
                type_annotation,
            } = &item.kind
            else {
                continue;
            };
            let mut binding = name.clone();
            binding.name = impl_value_symbol(implementation.span, &name.name);
            let mut annotation = type_annotation.clone();
            substitute_type_annotation(&mut annotation, &substitutions);
            declarations.push(synthetic_value(
                binding,
                value.clone(),
                annotation,
                item.span,
            ));
        }
    }
    let runtime = named::runtime_bindings(module);
    let mut previous = env.fork_comptime_evaluation();
    let mut state = None;
    // 前の評価で確定した値から実装ヘッドを求め、各宣言を新しい環境で検査する。
    // 暫定的な選択で得た値を、次の評価で宣言の既定値として使わない。
    for _ in 0..128 {
        let scope = Rc::new(trait_scope(
            module,
            imported_traits,
            imported_snapshot,
            current_package,
            source_implementations,
            &previous,
        ));
        let mut trial = env.fork_comptime_evaluation();
        trial.set_comptime_trait_scope(Rc::clone(&scope));
        let mut diagnostics = Vec::new();
        named::resolve_in_context(
            &declarations,
            runtime.clone(),
            scope.context(),
            &mut trial,
            var_gen,
            metrics,
            &mut diagnostics,
        );
        let values = declarations
            .iter()
            .filter_map(|declaration| {
                let DeclKind::Let {
                    pattern:
                        Pattern {
                            kind: PatternKind::Var(name),
                            ..
                        },
                    ..
                } = &declaration.kind
                else {
                    return None;
                };
                let binding = trial.lookup(&name.name)?;
                let value = super::encode_package_value(binding.comptime_value.as_deref()?)?;
                Some((name.name.clone(), (binding.scheme.ty.clone(), value)))
            })
            .collect::<BTreeMap<_, _>>();
        let stable = state.as_ref().is_some_and(|previous_values| {
            previous_values == &values
                && previous
                    .comptime_trait_scope()
                    .is_some_and(|old| old.heads == scope.heads)
        });
        if stable
            || scope
                .heads
                .iter()
                .all(|head| head.ready && head.reads.is_empty() && head.output_reads.is_empty())
        {
            *env = trial;
            violations.extend(diagnostics);
            return;
        }
        state = Some(values);
        previous = trial;
    }
    let span = module
        .decls
        .first()
        .map_or(super::Span::new(0, 0), |declaration| declaration.span);
    violations.push(TypecheckViolation::record_field_error(
        span,
        "comptime.resource_limit",
        "実装ヘッドとコンパイル時の値の解決が反復の上限に達しました。".into(),
    ));
}

fn trait_scope(
    module: &Module,
    imported_traits: &[TraitDecl],
    imported_snapshot: Option<&TraitEnvironmentSnapshot>,
    current_package: Option<CurrentPackageContext<'_>>,
    source_implementations: Option<&super::super::source_modules::traits::SourceImplementations>,
    env: &TypeEnv,
) -> ComptimeTraitScope {
    let mut provisional_diagnostics = Vec::new();
    let mut heads = Vec::new();
    let mut implementations = collect_trait_impl_index(
        module,
        imported_traits,
        imported_snapshot,
        env,
        &mut provisional_diagnostics,
        current_package,
        Some(&mut heads),
    );
    let ready = heads
        .iter()
        .filter(|head| head.ready)
        .map(|head| head.span)
        .collect::<HashSet<_>>();
    let mut methods = collect_trait_method_impls(
        module,
        imported_traits,
        imported_snapshot,
        env,
        &mut provisional_diagnostics,
        current_package.map(|context| context.package_id),
        current_package.map(|context| context.module_path),
        Some(&ready),
    );
    if let Some(source) = source_implementations {
        source.register_candidates(&mut implementations, &mut methods);
    }
    let names = super::super::collect_trait_names(module)
        .into_iter()
        .chain(imported_traits.iter().map(|item| item.name.name.clone()))
        .collect();
    ComptimeTraitScope {
        names,
        methods,
        implementations,
        heads,
    }
}

pub(in crate::typeck::driver) fn impl_value_symbol(span: super::Span, item: &str) -> String {
    format!("$comptime-impl${}${item}", span.start)
}

fn synthetic_value(
    name: Ident,
    value: super::super::Expr,
    annotation: super::super::TypeAnnot,
    span: super::Span,
) -> Decl {
    Decl {
        span,
        attrs: Vec::new(),
        visibility: Visibility::Public,
        kind: DeclKind::Let {
            comptime: true,
            pattern: Pattern {
                span: name.span,
                kind: PatternKind::Var(name),
            },
            value,
            type_annotation: Some(annotation),
        },
    }
}

fn public_trait_defaults(
    module: &Module,
) -> impl Iterator<Item = (&TraitDecl, &crate::parser::ast::TraitItem)> {
    module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(owner) if decl.visibility == Visibility::Public => Some(owner),
            _ => None,
        })
        .flat_map(|owner| {
            owner
                .items
                .iter()
                .filter(|item| {
                    matches!(
                        &item.kind,
                        TraitItemKind::AssociatedConst {
                            comptime: true,
                            default: Some(_),
                            ..
                        }
                    )
                })
                .map(move |item| (owner, item))
        })
}

pub(in crate::typeck::driver) fn resolved_trait_defaults<'a>(
    module: &'a Module,
    module_path: &'a str,
    env: &'a TypeEnv,
) -> impl Iterator<Item = (super::Span, &'a Ident, String, &'a super::super::Binding)> + 'a {
    public_trait_defaults(module).filter_map(move |(owner, item)| {
        let TraitItemKind::AssociatedConst { name, .. } = &item.kind else {
            return None;
        };
        let symbol = trait_default_symbol(module_path, &owner.name.name, &name.name);
        let binding = env.lookup(&symbol)?;
        Some((owner.span, name, symbol, binding))
    })
}

pub(in crate::typeck::driver) fn trait_default_symbol(
    module_path: &str,
    trait_name: &str,
    item: &str,
) -> String {
    let module = module_path.trim_start_matches("::");
    format!("$comptime-default${module}${trait_name}${item}")
}
