//! 同じパッケージのトレイト宣言と実装をソースモジュール間で共有する。

use super::super::{
    comptime, mir, package::rewrite_annotation, typed, SurfaceMetadata, SurfaceRole, TraitIdentity,
    TraitImplEntry, TraitImplIndex, TraitMethodImplIndex, TraitObligationKey, TypeEnv,
};
use super::nominal_types::scope_array_length;
use super::{
    embedded, qualify_source_scheme, qualify_source_type, resolve_source_module_path,
    source_callable_import_aliases, source_impl_identity, source_type_decl_name,
    visible_source_names, SourceModuleInput, SourcePackageImports, SourceReexports,
};
use super::super::package_defaults;
use super::super::trait_defaults::{method_body_call, method_body_name, private_names, uses_any};
use crate::parser::ast::{
    DeclKind, Expr, Ident, ImplItem, Module, TraitDecl, TraitItemKind, UseTree, Visibility,
};
use crate::span::Span;
use crate::typeck::trait_artifact::{
    package_symbol, rewrite_trait_array_lengths, trait_bounds_mut,
};
use crate::typeck::traits::solve::impl_head_intersection;
use crate::typeck::Scheme;
use crate::typeck::TypecheckViolation;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use reml_contracts::trait_environment::{package_default_code_name, PackageIdentity};
use std::sync::Arc;

#[derive(Debug, Default)]
pub(in crate::typeck::driver) struct SourceTraitNames {
    pub(in crate::typeck::driver) declarations: Vec<TraitDecl>,
    pub(in crate::typeck::driver) identities: HashMap<String, TraitIdentity>,
    /// 宣言の制約だけに現れるトレイトの、型引数の数。
    pub(in crate::typeck::driver) bound_arities: HashMap<String, usize>,
}

/// 制約に書いた名前が、宣言したモジュールで指すトレイト。
struct BoundTrait {
    name: String,
    identity: TraitIdentity,
    arity: usize,
}

pub(super) fn scopes(
    modules: &[SourceModuleInput<'_>],
    reexports: &SourceReexports,
    package_id: Option<&str>,
    definition_types: &[HashMap<String, String>],
    package_imports: &[SourcePackageImports<'_>],
) -> Vec<SourceTraitNames> {
    let mut public = HashMap::new();
    for (source, types) in modules.iter().zip(definition_types) {
        let private = private_names(source.module);
        for decl in &source.module.decls {
            let DeclKind::Trait(trait_decl) = &decl.kind else {
                continue;
            };
            if decl.visibility != Visibility::Public {
                continue;
            }
            let name = &trait_decl.name.name;
            let identity = local_identity(package_id, source.module_path, name);
            let mut declaration = trait_decl.clone();
            rewrite_trait_array_lengths(&mut declaration, &mut |length| {
                scope_array_length(source.module_path, length);
            });
            // 依存パッケージの実装と、ほかのモジュールの実装は、この宣言から型を読む。
            embedded::qualify_trait_types(&mut declaration, |name| {
                types.get(name).filter(|path| embedded::owns(path)).cloned()
            });
            for item in &mut declaration.items {
                let annotation = match &mut item.kind {
                    TraitItemKind::AssociatedType { default, .. } => default.as_mut(),
                    TraitItemKind::AssociatedConst {
                        name,
                        comptime: true,
                        default,
                        type_annotation,
                    } => {
                        if let Some(expression) = default {
                            let symbol = comptime::trait_default_symbol(
                                source.module_path,
                                &trait_decl.name.name,
                                &name.name,
                            );
                            **expression = Expr::identifier(Ident {
                                name: symbol,
                                span: expression.span,
                            });
                        }
                        Some(type_annotation)
                    }
                    TraitItemKind::Function {
                        signature,
                        default_body: Some(body),
                    } if uses_any(body, &private) => {
                        // 写した本体からは見えない名前を使うので、定義元の関数を呼ぶ。
                        let method = method_body_name(&trait_decl.name.name, &signature.name.name);
                        **body = method_body_call(
                            format!("root.{}.{method}", source.module_path),
                            trait_decl,
                            signature,
                            body.span,
                        );
                        None
                    }
                    _ => None,
                };
                if let Some(value) = annotation {
                    rewrite_annotation(value, &mut |identifier| {
                        if !trait_decl
                            .generics
                            .iter()
                            .any(|generic| generic.name == identifier.name)
                        {
                            let canonical = types.get(&identifier.name).or_else(|| {
                                identifier
                                    .name
                                    .contains("::")
                                    .then(|| types.get(&identifier.name.replace("::", ".")))
                                    .flatten()
                            });
                            if let Some(canonical) = canonical {
                                identifier.name.clone_from(canonical);
                            }
                        }
                    });
                }
            }
            public.insert(
                format!("{}.{name}", source.module_path),
                (declaration, identity),
            );
        }
    }
    reexports.add_aliases(&mut public);
    let visible = modules
        .iter()
        .map(|source| {
            let mut visible = visible_source_names(source, public.iter());
            let aliases = source_callable_import_aliases(source.module, &visible);
            visible.extend(aliases);
            for usage in &source.module.uses {
                let UseTree::Path { path, alias } = &usage.tree else {
                    continue;
                };
                let Some(owner) = resolve_source_module_path(source.module_path, path) else {
                    continue;
                };
                let prefix = format!("{owner}.");
                let local = alias
                    .as_ref()
                    .map(|alias| alias.name.as_str())
                    .unwrap_or_else(|| owner.rsplit('.').next().unwrap_or(&owner));
                for (name, declaration) in &public {
                    if let Some(name) = name.strip_prefix(&prefix) {
                        visible.insert(format!("{local}.{name}"), declaration.clone());
                    }
                }
            }
            let mut visible = visible.into_iter().collect::<Vec<_>>();
            visible.sort_by(|(left, _), (right, _)| left.cmp(right));
            visible
        })
        .collect::<Vec<_>>();
    let bounds = modules
        .iter()
        .zip(&visible)
        .enumerate()
        .map(|(index, (source, visible))| {
            let names = bound_traits(source, visible, package_id, package_imports.get(index));
            (source.module_path, names)
        })
        .collect::<HashMap<_, _>>();
    visible
        .into_iter()
        .map(|visible| {
            let mut scope = SourceTraitNames::default();
            for (name, (mut declaration, identity)) in visible {
                let owner = bounds.get(identity.module_path.as_str());
                for bound in trait_bounds_mut(&mut declaration) {
                    let Some(target) = owner.and_then(|names| names.get(&bound.name.name)) else {
                        continue;
                    };
                    bound.name.name.clone_from(&target.name);
                    scope
                        .identities
                        .insert(target.name.clone(), target.identity.clone());
                    scope
                        .bound_arities
                        .insert(target.name.clone(), target.arity);
                }
                if name.contains('.') {
                    // 型注釈と静的メンバー解決が使う内部パスも、同じ宣言に結び付ける。
                    let internal = name.replace('.', "::");
                    declaration.name.name = internal.clone();
                    scope.identities.insert(internal, identity.clone());
                    scope.declarations.push(declaration.clone());
                }
                declaration.name.name = name.clone();
                scope.identities.insert(name, identity);
                scope.declarations.push(declaration);
            }
            scope
        })
        .collect()
}

/// `source` の宣言が制約に書ける、このパッケージと依存パッケージのトレイト。
/// ほかのモジュールは、同じ名前で別のトレイトを指すことがあるので、`use` では作れない名前を付ける。
fn bound_traits(
    source: &SourceModuleInput<'_>,
    visible: &[(String, (TraitDecl, TraitIdentity))],
    package_id: Option<&str>,
    imports: Option<&SourcePackageImports<'_>>,
) -> HashMap<String, BoundTrait> {
    let mut names = HashMap::new();
    if let Some(imports) = imports {
        let mut declarations = imports.environment.traits.to_vec();
        let mut identities = imports.environment.identities.clone();
        imports
            .items
            .extend_traits(&mut declarations, &mut identities);
        for declaration in declarations {
            let name = declaration.name.name;
            let Some(identity) = identities.get(&name) else {
                continue;
            };
            let path = format!("{}.{}", identity.module_path, identity.declaration_name);
            let bound = BoundTrait {
                name: package_symbol(&identity.definition_package, &path),
                identity: identity.clone(),
                arity: declaration.generics.len(),
            };
            names.insert(name, bound);
        }
    }
    let local = source.module.decls.iter().filter_map(|decl| {
        let DeclKind::Trait(declaration) = &decl.kind else {
            return None;
        };
        let name = &declaration.name.name;
        let identity = local_identity(package_id, source.module_path, name);
        Some((name, declaration, identity))
    });
    let visible = visible
        .iter()
        .map(|(name, (declaration, identity))| (name, declaration, identity.clone()));
    for (name, declaration, identity) in visible.chain(local) {
        let owner = identity.module_path.replace('.', "::");
        let bound = BoundTrait {
            name: format!("package::{owner}::{}", identity.declaration_name),
            arity: declaration.generics.len(),
            identity,
        };
        if name.contains('.') {
            names.insert(name.replace('.', "::"), bound);
        } else {
            names.insert(name.clone(), bound);
        }
    }
    names
}

/// 診断に書くトレイトの名前。制約のために付けた名前は、宣言の名前へ戻す。
pub(in crate::typeck) fn display_bound_name(name: &str) -> &str {
    if name.starts_with("package::") || name.starts_with("pkg__") {
        name.rsplit([':', '.']).next().unwrap_or(name)
    } else {
        name
    }
}

pub(in crate::typeck::driver) fn local_identity(
    package_id: Option<&str>,
    module: &str,
    name: &str,
) -> TraitIdentity {
    if embedded::owns(module) {
        // 内蔵モジュールのトレイトは、どのパッケージで検査しても標準ライブラリの同じ定義になる。
        return TraitIdentity::resolved_local(
            PackageIdentity::language().canonical_id(),
            module,
            name,
        );
    }
    package_id.map_or_else(
        || TraitIdentity::local(module, name),
        |package| TraitIdentity::resolved_local(package, module, name),
    )
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::typeck::driver) struct SourceImplementations {
    pub(in crate::typeck::driver) aliases: HashMap<String, String>,
    pub(in crate::typeck::driver) specs: BTreeMap<String, mir::MirImplSpec>,
    pub(in crate::typeck::driver) entries: Vec<(TraitObligationKey, TraitImplEntry)>,
    #[serde(with = "method_entries")]
    pub(in crate::typeck::driver) methods: TraitMethodImplIndex,
    pub(in crate::typeck::driver) bindings: HashMap<String, Scheme>,
    pub(in crate::typeck::driver) comptime_bindings: HashMap<String, Arc<typed::TypedExpr>>,
    default_bindings: BTreeSet<String>,
    locations: HashMap<String, Span>,
}

/// メソッドの索引を、文字列でないキーのまま保存する。
mod method_entries {
    use super::{TraitMethodImplIndex, TraitObligationKey};
    use crate::typeck::{driver::{TraitMethodImpl, TraitMethodKey}, map_entries};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::HashMap;

    #[derive(Serialize, Deserialize)]
    struct Heads(#[serde(with = "map_entries")] HashMap<TraitObligationKey, Vec<TraitMethodImpl>>);

    pub(super) fn serialize<S: Serializer>(
        index: &TraitMethodImplIndex,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let entries = index
            .iter()
            .map(|(key, heads)| (key, Heads(heads.clone())))
            .collect();
        map_entries::serialize(&entries, serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<TraitMethodImplIndex, D::Error> {
        let entries: HashMap<TraitMethodKey, Heads> = map_entries::deserialize(deserializer)?;
        Ok(entries
            .into_iter()
            .map(|(key, heads)| (key, heads.0))
            .collect())
    }
}

/// 公開した固有の関数のうち、値だけで決まらない既定式を持つ引数。
fn inherent_defaults(module: &Module) -> impl Iterator<Item = (String, usize)> + '_ {
    module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Impl(implementation) if implementation.trait_ref.is_none() => {
                Some(implementation)
            }
            _ => None,
        })
        .flat_map(|implementation| {
            let target = super::super::normalize_impl_target_for_match(
                &super::super::canonicalize_impl_generic_label(
                    &implementation.target.render(),
                    &implementation.generics,
                ),
            );
            implementation.items.iter().flat_map(move |item| {
                let function = match item {
                    ImplItem::Function(function) if function.visibility == Visibility::Public => {
                        Some(function)
                    }
                    _ => None,
                };
                let target = target.clone();
                function.into_iter().flat_map(move |function| {
                    let name = format!("impl__{target}__{}", function.name.name);
                    package_defaults::inherent_defaults(function)
                        .map(move |(slot, ..)| (name.clone(), slot))
                })
            })
        })
}

impl SourceImplementations {
    pub(in crate::typeck::driver) fn collect(
        source: &SourceModuleInput<'_>,
        package_id: Option<&str>,
        env: &TypeEnv,
        local_specs: &BTreeMap<String, mir::MirImplSpec>,
        index: &TraitImplIndex,
        methods: &TraitMethodImplIndex,
    ) -> Self {
        let mut result = Self::default();
        let module = source.module_path;
        // 非公開の型も含める。名前だけで渡すと、他のモジュールの同じ名前の型と重なる。
        let own_types = source
            .module
            .decls
            .iter()
            .filter_map(source_type_decl_name)
            .filter(|name| !name.contains('.'))
            .map(str::to_owned)
            .collect::<HashSet<_>>();
        let qualify = |value: &mut super::Type| qualify_source_type(value, module, &own_types);
        for (_, _, symbol, binding) in comptime::resolved_trait_defaults(source.module, module, env)
        {
            if let Some(value) = &binding.comptime_value {
                let mut scheme = binding.scheme.clone();
                qualify_source_scheme(&mut scheme, module, &own_types);
                result.bindings.insert(symbol.clone(), scheme);
                result.default_bindings.insert(symbol.clone());
                result.comptime_bindings.insert(symbol, value.clone());
            }
        }
        // 固有の関数の既定式も、定義元で検査した関数を呼ぶ。
        for (name, slot) in inherent_defaults(source.module) {
            let symbol = package_default_code_name(&name, slot);
            if let Some(binding) = env.lookup(&symbol) {
                let mut scheme = binding.scheme.clone();
                qualify_source_scheme(&mut scheme, module, &own_types);
                let symbol = format!("root.{module}.{symbol}");
                result.default_bindings.insert(symbol.clone());
                result.bindings.insert(symbol, scheme);
            }
        }
        for (id, spec) in local_specs {
            if spec.span.is_none() || spec.trait_name.is_none() {
                continue;
            }
            let linked = source_impl_identity(module, id);
            if let Some(span) = spec.span {
                result.locations.insert(linked.clone(), span);
            }
            result.aliases.insert(id.clone(), linked.clone());
            if let Some(package) = package_id {
                result
                    .aliases
                    .insert(format!("{package}::{module}::{id}"), linked.clone());
            }
            let mut spec = spec.clone();
            spec.span = None;
            for item in &mut spec.associated_consts {
                item.binding = format!("root.{module}.{}", item.binding);
            }
            result.specs.insert(linked, spec);
        }
        for (key, entries) in index.iter() {
            for entry in entries {
                let Some(linked) = result.aliases.get(&entry.impl_id) else {
                    continue;
                };
                let mut entry = entry.clone();
                entry.impl_id = linked.clone();
                qualify(&mut entry.head_target);
                entry.head_arguments.iter_mut().for_each(&qualify);
                entry.associated_types.values_mut().for_each(&qualify);
                for requirement in &mut entry.requirements {
                    qualify(&mut requirement.target_ty);
                    requirement.arguments.iter_mut().for_each(&qualify);
                }
                result.entries.push((key.clone(), entry));
            }
        }
        // 索引の順序は実行するたびに変わる。取り込む側の入力になるので、ここで決めておく。
        result
            .entries
            .sort_by(|(left, a), (right, b)| (left, &a.impl_id).cmp(&(right, &b.impl_id)));
        for (key, heads) in methods {
            for (head, methods) in heads {
                for method in methods {
                    let Some(linked) = result.aliases.get(&method.impl_id) else {
                        continue;
                    };
                    let mut method = method.clone();
                    if let Some(binding) = env.lookup(&method.function_name) {
                        let symbol = format!("root.{module}.{}", method.function_name);
                        let mut scheme = binding.scheme.clone();
                        qualify_source_scheme(&mut scheme, module, &own_types);
                        result.bindings.insert(symbol.clone(), scheme);
                        if let Some(value) = &binding.comptime_value {
                            result.comptime_bindings.insert(symbol, value.clone());
                        }
                    }
                    method.impl_id = linked.clone();
                    method.function_name = format!("root.{module}.{}", method.function_name);
                    qualify(&mut method.head_target);
                    method.head_arguments.iter_mut().for_each(&qualify);
                    for requirement in &mut method.requirements {
                        qualify(&mut requirement.target_ty);
                        requirement.arguments.iter_mut().for_each(&qualify);
                    }
                    result
                        .methods
                        .entry(key.clone())
                        .or_default()
                        .entry(head.clone())
                        .or_default()
                        .push(method);
                }
            }
        }
        result
    }

    /// 既定値の展開だけが呼ぶ、このモジュールの関数か。
    pub(super) fn is_default(&self, symbol: &str) -> bool {
        self.default_bindings.contains(symbol)
    }

    pub(in crate::typeck::driver) fn register_bindings(&self, env: &mut TypeEnv) {
        for (symbol, scheme) in &self.bindings {
            if self.default_bindings.contains(symbol) {
                // 既定値の展開時にだけ生成される識別子を式として解決する。
                env.insert(symbol.clone(), scheme.clone());
            } else {
                env.insert_with_surface(
                    symbol.clone(),
                    scheme.clone(),
                    SurfaceMetadata::stdlib(
                        "package",
                        SurfaceRole::InternalHelper,
                        crate::typeck::env::SurfaceVisibility::Internal,
                        None::<String>,
                    ),
                );
            }
            if let Some(value) = self.comptime_bindings.get(symbol) {
                env.set_comptime_value(symbol, value.clone());
            }
        }
    }

    pub(in crate::typeck::driver) fn register_candidates(
        &self,
        implementations: &mut TraitImplIndex,
        methods: &mut TraitMethodImplIndex,
    ) {
        for (key, entry) in &self.entries {
            implementations
                .entry(key.clone())
                .or_default()
                .push(entry.clone());
        }
        for (key, heads) in &self.methods {
            let methods = methods.entry(key.clone()).or_default();
            for (head, entries) in heads {
                methods
                    .entry(head.clone())
                    .or_default()
                    .extend(entries.iter().cloned());
            }
        }
    }

    pub(super) fn for_other_modules(owned: &[Self]) -> Vec<Self> {
        (0..owned.len())
            .map(|index| {
                Self::merged(
                    owned
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| index != *other)
                        .map(|(_, implementations)| implementations),
                )
            })
            .collect()
    }

    /// 複数のモジュールの実装を、それらを使うモジュールへ渡す形にまとめる。
    pub(super) fn merged<'a>(modules: impl Iterator<Item = &'a Self>) -> Self {
        let mut result = Self::default();
        for implementations in modules {
            result.specs.extend(implementations.specs.clone());
            result.entries.extend(implementations.entries.clone());
            result.bindings.extend(implementations.bindings.clone());
            result
                .comptime_bindings
                .extend(implementations.comptime_bindings.clone());
            result
                .default_bindings
                .extend(implementations.default_bindings.clone());
            for (key, heads) in &implementations.methods {
                let methods = result.methods.entry(key.clone()).or_default();
                for (head, entries) in heads {
                    methods
                        .entry(head.clone())
                        .or_default()
                        .extend(entries.iter().cloned());
                }
            }
        }
        result
    }
}

pub(super) fn conflicts(
    paths: &[SourceModuleInput<'_>],
    modules: &[SourceImplementations],
) -> Vec<(usize, TypecheckViolation)> {
    let mut order = (0..modules.len()).collect::<Vec<_>>();
    order.sort_by_key(|&index| paths[index].module_path);
    let mut problems = Vec::new();
    for (position, &right) in order.iter().enumerate() {
        let mut entries = modules[right]
            .entries
            .iter()
            .map(|(_, entry)| entry)
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.impl_id.as_str());
        for entry in entries {
            for &left in &order[..position] {
                let intersection = modules[left]
                    .entries
                    .iter()
                    .filter_map(|(_, other)| {
                        impl_head_intersection(other, entry).map(|head| (other, head))
                    })
                    .min_by_key(|(other, _)| other.impl_id.as_str());
                if let Some((other, (target, arguments))) = intersection {
                    problems.push((
                        right,
                        TypecheckViolation::impl_overlap(
                            modules[right].locations[&entry.impl_id],
                            &entry.trait_identity.declaration_name,
                            &target,
                            &arguments,
                            &other.impl_id,
                            &entry.impl_id,
                        ),
                    ));
                }
            }
        }
    }
    problems
}
