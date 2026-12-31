//! ソースパッケージから再公開した名前を、公開定義の元の名前へ対応付ける。

use super::super::{
    is_standard_import_path, normalize_entry_import_path, register_prelude_value_bindings,
    std_api_id_from_lowering_name, PackageReexports,
};
use super::{resolve_source_module_path, source_visible_name, SourceModuleInput};
use crate::parser::ast::{UseItem, UseTree};
use crate::parser::path_syntax::{ModulePathAnchorSyntax, PathSyntaxNode};
use crate::resolver::module_graph::{ModuleGraph, StaticItemKind};
use crate::span::Span;
use crate::typeck::{TypeEnv, TypeVarGen, TypecheckViolation};
use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{PackageItemAlias, BUILTIN_DEFINITION_PACKAGE};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Module,
    Item,
    Function,
    Entry,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Domain {
    Source,
    Builtin,
}

struct Reexport {
    target: String,
    domain: Domain,
    selection: Selection,
    span: Span,
}

enum Resolved {
    Module(String, Domain),
    Item(String, StaticItemKind, Domain),
}

#[derive(Default)]
struct DomainNames {
    modules: BTreeSet<String>,
    items: BTreeMap<String, StaticItemKind>,
    api_ids: BTreeMap<String, StdApiId>,
    canonical_aliases: BTreeMap<String, String>,
}

struct PublicNames {
    source: DomainNames,
    builtin: Option<&'static DomainNames>,
    reexports: BTreeMap<String, Reexport>,
}

static BUILTIN_NAMES: LazyLock<DomainNames> = LazyLock::new(DomainNames::builtins);

pub(in crate::typeck::driver) fn builtin_definition(
    path: &str,
) -> Option<(StaticItemKind, Option<StdApiId>)> {
    Some((
        *BUILTIN_NAMES.items.get(path)?,
        BUILTIN_NAMES.api_ids.get(path).copied(),
    ))
}

#[derive(Default)]
pub(super) struct SourceReexports {
    pub(super) items: BTreeMap<String, String>,
    pub(super) builtin_items: BTreeMap<String, BuiltinReexport>,
    pub(super) types: BTreeMap<String, String>,
    pub(super) violations: Vec<TypecheckViolation>,
}

pub(super) struct BuiltinReexport {
    pub(super) origin: String,
    pub(super) kind: StaticItemKind,
    pub(super) api_id: Option<StdApiId>,
}

impl SourceReexports {
    pub(super) fn collect(
        modules: &[SourceModuleInput<'_>],
        graph: &ModuleGraph,
        path_syntax: &[&[PathSyntaxNode]],
    ) -> Self {
        let source = DomainNames {
            modules: graph
                .module_identities()
                .map(|module| module.segments.join("."))
                .collect(),
            items: graph
                .static_items()
                .map(|item| {
                    (
                        format!("{}.{}", item.module.segments.join("."), item.local_name),
                        item.kind,
                    )
                })
                .collect(),
            ..DomainNames::default()
        };
        let mut names = PublicNames {
            source,
            builtin: None,
            reexports: BTreeMap::new(),
        };
        for (index, source) in modules.iter().enumerate() {
            names.collect_declarations(source, path_syntax.get(index).copied().unwrap_or_default());
        }

        let mut result = Self {
            types: names
                .source
                .items
                .iter()
                .filter(|(_, kind)| **kind == StaticItemKind::Type)
                .map(|(name, _)| (name.clone(), source_visible_name(name.clone())))
                .collect(),
            ..Self::default()
        };
        let mut resolved = BTreeMap::new();
        for (public, declaration) in &names.reexports {
            let mut active = BTreeSet::from([public.clone()]);
            if let Some(target) = names.resolve(
                &declaration.target,
                declaration.domain,
                declaration.selection,
                &mut active,
            ) {
                resolved.insert(public.clone(), target);
            } else {
                result
                    .violations
                    .push(TypecheckViolation::module_item_unresolved(
                        declaration.span,
                        &declaration.target,
                    ));
            }
        }
        for (public, target) in &resolved {
            match target {
                Resolved::Item(item, kind, domain) => {
                    names.add_item(&mut result, *domain, public.clone(), item.clone(), *kind);
                }
                Resolved::Module(module, domain) => {
                    names.project_members(
                        module,
                        *domain,
                        public,
                        &resolved,
                        &mut BTreeSet::new(),
                        &mut result,
                    );
                }
            }
        }
        let type_aliases = result
            .items
            .iter()
            .filter_map(|(alias, origin)| Some((alias.clone(), result.types.get(origin)?.clone())))
            .collect::<Vec<_>>();
        result.types.extend(type_aliases);
        result
    }

    pub(super) fn add_aliases<T: Clone>(&self, values: &mut HashMap<String, T>) {
        for (alias, origin) in &self.items {
            if let Some(value) = values.get(origin).cloned() {
                values.insert(alias.clone(), value);
            }
        }
    }

    pub(super) fn builtin_values(&self) -> impl Iterator<Item = (&String, &String)> {
        self.builtin_items.iter().filter_map(|(public, target)| {
            (target.kind != StaticItemKind::Type).then_some((public, &target.origin))
        })
    }

    pub(super) fn append_builtin_exports(&self, exports: &mut PackageReexports) {
        for (public, target) in &self.builtin_items {
            let Some((module_path, name)) = public.rsplit_once('.') else {
                continue;
            };
            let origin = BUILTIN_NAMES
                .canonical_aliases
                .get(&target.origin)
                .filter(|canonical| {
                    BUILTIN_NAMES.items.get(*canonical) == Some(&target.kind)
                        && BUILTIN_NAMES.api_ids.get(*canonical) == target.api_id.as_ref()
                })
                .unwrap_or(&target.origin);
            let Some((origin_module, origin_name)) = origin.rsplit_once('.') else {
                continue;
            };
            let aliases = match target.kind {
                StaticItemKind::Function => &mut exports.functions,
                StaticItemKind::Const => &mut exports.values,
                StaticItemKind::Type => &mut exports.types,
                _ => unreachable!("標準の公開値と型だけを再公開する"),
            };
            aliases.push(PackageItemAlias {
                module_path: module_path.to_owned(),
                name: name.to_owned(),
                definition_module_path: origin_module.to_owned(),
                definition_name: origin_name.to_owned(),
                definition_package_id: Some(BUILTIN_DEFINITION_PACKAGE.to_owned()),
            });
        }
    }
}

impl DomainNames {
    fn builtins() -> Self {
        let mut env = TypeEnv::new();
        super::super::stdlib_surface::types::apply_prelude_types(&mut env);
        register_prelude_value_bindings(&mut env, &mut TypeVarGen::default());
        let mut names = Self::default();
        for (name, callable) in env.public_builtin_values() {
            names.items.insert(
                name.to_owned(),
                if callable {
                    StaticItemKind::Function
                } else {
                    StaticItemKind::Const
                },
            );
            if let Some(metadata) = env.lookup_surface_metadata(name) {
                let canonical = metadata.canonical_name.as_deref();
                if let Some(id) = metadata
                    .api_identity_path
                    .as_deref()
                    .or(canonical)
                    .and_then(std_api_id_from_lowering_name)
                {
                    names.api_ids.insert(name.to_owned(), id);
                }
                if let Some(canonical) = canonical.filter(|canonical| {
                    *canonical != name && same_builtin_scheme(&env, name, canonical)
                }) {
                    names
                        .canonical_aliases
                        .insert(name.to_owned(), canonical.to_owned());
                }
            }
        }
        for name in env.public_builtin_types() {
            names
                .items
                .entry(name.to_owned())
                .or_insert(StaticItemKind::Type);
        }
        for name in names.items.keys() {
            let mut path = name.as_str();
            while let Some((owner, _)) = path.rsplit_once('.') {
                if !names.modules.insert(owner.to_owned()) {
                    break;
                }
                path = owner;
            }
        }
        names
    }
}

fn same_builtin_scheme(env: &TypeEnv, alias: &str, canonical: &str) -> bool {
    let Some((alias, canonical)) = env.lookup_source(alias).zip(env.lookup_source(canonical))
    else {
        return false;
    };
    matches!(
        (serde_json::to_value(&alias.scheme), serde_json::to_value(&canonical.scheme)),
        (Ok(left), Ok(right)) if left == right
    )
}

impl PublicNames {
    fn add_item(
        &self,
        out: &mut SourceReexports,
        domain: Domain,
        public: String,
        origin: String,
        kind: StaticItemKind,
    ) {
        match domain {
            Domain::Source => {
                out.items.insert(public, origin);
            }
            Domain::Builtin => {
                if kind == StaticItemKind::Type {
                    out.types.insert(public.clone(), origin.clone());
                }
                let api_id = self
                    .builtin
                    .and_then(|builtin| builtin.api_ids.get(&origin))
                    .copied();
                out.builtin_items.insert(
                    public,
                    BuiltinReexport {
                        origin,
                        kind,
                        api_id,
                    },
                );
            }
        }
    }

    fn collect_declarations(
        &mut self,
        source: &SourceModuleInput<'_>,
        path_syntax: &[PathSyntaxNode],
    ) {
        for declaration in source
            .module
            .uses
            .iter()
            .filter(|declaration| declaration.is_pub)
        {
            let path = match &declaration.tree {
                UseTree::Path { path, .. }
                | UseTree::Item { path, .. }
                | UseTree::Brace { path, .. }
                | UseTree::StaticItems { path, .. } => path,
            };
            let anchor = path_syntax.iter().find_map(|node| match node {
                PathSyntaxNode::ModulePath(path)
                    if path.span.start >= declaration.span.start
                        && path.span.end <= declaration.span.end =>
                {
                    Some(&path.anchor)
                }
                _ => None,
            });
            if matches!(anchor, Some(ModulePathAnchorSyntax::Package { .. })) {
                continue;
            }
            let rendered = normalize_entry_import_path(&path.render());
            // 内蔵モジュールは原文では標準の経路だが、集合に加えたソースとして解決する。
            let embedded = rendered
                .strip_prefix("package.")
                .is_some_and(super::embedded::owns);
            let domain = if !embedded && matches!(anchor, Some(ModulePathAnchorSyntax::Builtin))
                || (matches!(anchor, None | Some(ModulePathAnchorSyntax::Implicit))
                    && is_standard_import_path(path))
            {
                Domain::Builtin
            } else {
                Domain::Source
            };
            let owner = if domain == Domain::Builtin {
                self.builtin = Some(&BUILTIN_NAMES);
                rendered
            } else {
                let Some(owner) = resolve_source_module_path(source.module_path, path) else {
                    continue;
                };
                owner
            };
            match &declaration.tree {
                UseTree::Path { alias, .. } => {
                    let local = alias
                        .as_ref()
                        .map(|alias| alias.name.as_str())
                        .unwrap_or_else(|| owner.rsplit('.').next().unwrap_or(&owner));
                    self.reexports.insert(
                        format!("{}.{local}", source.module_path),
                        Reexport {
                            target: owner,
                            domain,
                            selection: Selection::Entry,
                            span: declaration.span,
                        },
                    );
                }
                UseTree::Item { item, alias, .. } => {
                    self.reexports.insert(
                        format!(
                            "{}.{}",
                            source.module_path,
                            alias.as_ref().unwrap_or(item).name
                        ),
                        Reexport {
                            target: format!("{owner}.{}", item.name),
                            domain,
                            selection: Selection::Item,
                            span: item.span,
                        },
                    );
                }
                UseTree::StaticItems { items, .. } => {
                    self.collect_members(
                        source.module_path,
                        &owner,
                        domain,
                        items,
                        Selection::Function,
                    );
                }
                UseTree::Brace { items, .. } => {
                    self.collect_members(
                        source.module_path,
                        &owner,
                        domain,
                        items,
                        Selection::Entry,
                    );
                }
            }
        }
    }

    fn collect_members(
        &mut self,
        module: &str,
        owner: &str,
        domain: Domain,
        items: &[UseItem],
        selection: Selection,
    ) {
        for item in items {
            let Some(name) = item.name.as_ref().filter(|_| !item.glob) else {
                continue;
            };
            let target = format!("{owner}.{}", name.name);
            if item.nested.is_empty() {
                let local = item.alias.as_ref().unwrap_or(name);
                self.reexports.insert(
                    format!("{module}.{}", local.name),
                    Reexport {
                        target,
                        domain,
                        selection,
                        span: name.span,
                    },
                );
            } else if selection == Selection::Entry {
                self.collect_members(module, &target, domain, &item.nested, selection);
            }
        }
    }

    fn resolve(
        &self,
        path: &str,
        domain: Domain,
        selection: Selection,
        active: &mut BTreeSet<String>,
    ) -> Option<Resolved> {
        let names = self.names(domain)?;
        if matches!(selection, Selection::Module | Selection::Entry) && names.modules.contains(path)
        {
            return Some(Resolved::Module(path.to_owned(), domain));
        }
        if selection != Selection::Module {
            if let Some(&kind) = names.items.get(path) {
                return (selection != Selection::Function || kind == StaticItemKind::Function)
                    .then(|| Resolved::Item(path.to_owned(), kind, domain));
            }
        }
        if domain == Domain::Builtin {
            return None;
        }
        if let Some(declaration) = self.reexports.get(path) {
            if !active.insert(path.to_owned()) {
                return None;
            }
            let target = self.resolve(
                &declaration.target,
                declaration.domain,
                declaration.selection,
                active,
            );
            active.remove(path);
            return target.filter(|resolved| match resolved {
                Resolved::Module(..) => matches!(selection, Selection::Module | Selection::Entry),
                Resolved::Item(_, kind, _) => {
                    matches!(selection, Selection::Item | Selection::Entry)
                        || (selection == Selection::Function && *kind == StaticItemKind::Function)
                }
            });
        }
        let (owner, member) = path.rsplit_once('.')?;
        let Resolved::Module(target, target_domain) =
            self.resolve(owner, domain, Selection::Module, active)?
        else {
            return None;
        };
        if target == owner && domain == target_domain {
            return None;
        }
        self.resolve(
            &format!("{target}.{member}"),
            target_domain,
            selection,
            active,
        )
    }

    fn names(&self, domain: Domain) -> Option<&DomainNames> {
        match domain {
            Domain::Source => Some(&self.source),
            Domain::Builtin => self.builtin,
        }
    }

    fn project_members(
        &self,
        module: &str,
        domain: Domain,
        prefix: &str,
        resolved: &BTreeMap<String, Resolved>,
        active: &mut BTreeSet<(Domain, String)>,
        out: &mut SourceReexports,
    ) {
        let Some(names) = self.names(domain) else {
            return;
        };
        let identity = (domain, module.to_owned());
        if !active.insert(identity.clone()) {
            return;
        }
        let child = |path: &str| {
            path.strip_prefix(module)
                .and_then(|rest| rest.strip_prefix('.'))
                .filter(|member| !member.contains('.'))
                .map(str::to_owned)
        };
        for (item, kind, name) in names
            .items
            .iter()
            .filter_map(|(item, kind)| child(item).map(|name| (item, *kind, name)))
        {
            self.add_item(out, domain, format!("{prefix}.{name}"), item.clone(), kind);
        }
        for (path, name) in names
            .modules
            .iter()
            .filter_map(|path| child(path).map(|name| (path, name)))
        {
            self.project_members(
                path,
                domain,
                &format!("{prefix}.{name}"),
                resolved,
                active,
                out,
            );
        }
        for (target, name) in resolved
            .iter()
            .filter(|_| domain == Domain::Source)
            .filter_map(|(path, target)| child(path).map(|name| (target, name)))
        {
            let public = format!("{prefix}.{name}");
            match target {
                Resolved::Item(item, kind, domain) => {
                    self.add_item(out, *domain, public, item.clone(), *kind);
                }
                Resolved::Module(target, domain) => {
                    self.project_members(target, *domain, &public, resolved, active, out)
                }
            }
        }
        active.remove(&identity);
    }
}
