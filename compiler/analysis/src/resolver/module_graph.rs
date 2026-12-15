//! Module graph and import resolver for RCLP-D013 PMW-2.
//!
//! Uses identities for root domains, module containment, and the static item namespace.
//! The resolver excludes the runtime value namespace and legacy unqualified path lookup.

use std::collections::{btree_map::Entry, BTreeMap};

use serde::Serialize;

use reml_contracts::trait_environment::PackageResolutionLock;

use crate::parser::{
    ast::{Module, UseItem, UseTree},
    path_syntax::{ModulePathAnchorSyntax, ModulePathSyntax, PathSyntaxNode},
};

/// Stable identity of a module within a package.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ModuleIdentity {
    pub package_id: String,
    pub segments: Vec<String>,
}

impl ModuleIdentity {
    pub fn new(
        package_id: impl Into<String>,
        segments: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            package_id: package_id.into(),
            segments: segments.into_iter().map(Into::into).collect(),
        }
    }
}

/// Declaration kind registered in the static namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StaticItemKind {
    Module,
    Type,
    Trait,
    Function,
    Const,
    Effect,
}

/// Stable identity of a static item, independent of whether its spelling is uppercase or lowercase.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct DefIdentity {
    pub module: ModuleIdentity,
    pub local_name: String,
    pub stable_id: String,
    pub kind: StaticItemKind,
}

/// Failure while building the graph or resolving a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleResolutionError {
    DuplicateModule(ModuleIdentity),
    DuplicateStaticItem {
        module: ModuleIdentity,
        name: String,
    },
    DuplicateDependencyAlias(String),
    UnknownDependencyAlias(String),
    UnknownModule(ModuleIdentity),
    UnknownStaticItem {
        module: ModuleIdentity,
        name: String,
    },
    InvalidSuper {
        current: ModuleIdentity,
        depth: u32,
    },
    ImplicitDomainForbidden(Vec<String>),
    DuplicateImportBinding(String),
    MissingUsePathSyntax,
    EmptyStaticImport,
    UnsupportedGroupedStaticItemKind {
        name: String,
        kind: StaticItemKind,
    },
    UnsupportedNestedUse,
}

#[derive(Debug, Clone, Default)]
struct ModuleEntry {
    static_items: BTreeMap<String, DefIdentity>,
}

/// Module graph independent of source order.
#[derive(Debug, Clone, Default)]
pub struct ModuleGraph {
    modules: BTreeMap<ModuleIdentity, ModuleEntry>,
}

impl ModuleGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_module(&mut self, identity: ModuleIdentity) -> Result<(), ModuleResolutionError> {
        if self
            .modules
            .insert(identity.clone(), ModuleEntry::default())
            .is_some()
        {
            return Err(ModuleResolutionError::DuplicateModule(identity));
        }
        Ok(())
    }

    pub fn insert_static_item(
        &mut self,
        definition: DefIdentity,
    ) -> Result<(), ModuleResolutionError> {
        let module = definition.module.clone();
        let Some(entry) = self.modules.get_mut(&module) else {
            return Err(ModuleResolutionError::UnknownModule(module));
        };
        if entry
            .static_items
            .insert(definition.local_name.clone(), definition.clone())
            .is_some()
        {
            return Err(ModuleResolutionError::DuplicateStaticItem {
                module: definition.module,
                name: definition.local_name,
            });
        }
        Ok(())
    }

    pub(crate) fn contains_module(&self, identity: &ModuleIdentity) -> bool {
        self.modules.contains_key(identity)
    }

    pub(crate) fn module_identities(&self) -> impl Iterator<Item = &ModuleIdentity> {
        self.modules.keys()
    }

    pub(crate) fn static_items(&self) -> impl Iterator<Item = &DefIdentity> {
        self.modules
            .values()
            .flat_map(|module| module.static_items.values())
    }

    pub(crate) fn static_item(
        &self,
        module: &ModuleIdentity,
        name: &str,
    ) -> Result<&DefIdentity, ModuleResolutionError> {
        let Some(entry) = self.modules.get(module) else {
            return Err(ModuleResolutionError::UnknownModule(module.clone()));
        };
        entry
            .static_items
            .get(name)
            .ok_or_else(|| ModuleResolutionError::UnknownStaticItem {
                module: module.clone(),
                name: name.to_string(),
            })
    }
}

/// Root identity needed for canonical resolution.
#[derive(Debug, Clone)]
pub struct ModuleResolverContext {
    pub current_package_id: String,
    pub builtin_package_id: String,
    pub current_module: ModuleIdentity,
    dependency_aliases: BTreeMap<String, String>,
}

impl ModuleResolverContext {
    pub fn new(
        current_package_id: impl Into<String>,
        builtin_package_id: impl Into<String>,
        current_module: ModuleIdentity,
    ) -> Self {
        Self {
            current_package_id: current_package_id.into(),
            builtin_package_id: builtin_package_id.into(),
            current_module,
            dependency_aliases: BTreeMap::new(),
        }
    }

    /// Builds current and dependency root identities from a versioned package lock.
    pub fn from_package_lock(
        lock: &PackageResolutionLock,
        builtin_package_id: impl Into<String>,
        current_module_segments: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, ModuleResolutionError> {
        let current_package_id = lock.root.canonical_id();
        let current_module =
            ModuleIdentity::new(current_package_id.clone(), current_module_segments);
        let mut context = Self::new(current_package_id, builtin_package_id, current_module);
        for dependency in &lock.direct_dependencies {
            context.add_locked_dependency(
                dependency.import_alias.clone(),
                dependency.package_id.clone(),
            )?;
        }
        Ok(context)
    }

    pub fn add_locked_dependency(
        &mut self,
        alias: impl Into<String>,
        package_id: impl Into<String>,
    ) -> Result<(), ModuleResolutionError> {
        let alias = alias.into();
        if self
            .dependency_aliases
            .insert(alias.clone(), package_id.into())
            .is_some()
        {
            return Err(ModuleResolutionError::DuplicateDependencyAlias(alias));
        }
        Ok(())
    }
}

/// Resolves a canonical path within a single root domain.
pub fn resolve_module_path(
    graph: &ModuleGraph,
    context: &ModuleResolverContext,
    path: &ModulePathSyntax,
) -> Result<ModuleIdentity, ModuleResolutionError> {
    let (package_id, mut segments) = match &path.anchor {
        ModulePathAnchorSyntax::Root => (context.current_package_id.clone(), Vec::new()),
        ModulePathAnchorSyntax::Builtin => (context.builtin_package_id.clone(), Vec::new()),
        ModulePathAnchorSyntax::Package { alias, .. } => (
            context
                .dependency_aliases
                .get(alias)
                .cloned()
                .ok_or_else(|| ModuleResolutionError::UnknownDependencyAlias(alias.clone()))?,
            Vec::new(),
        ),
        ModulePathAnchorSyntax::Self_ => (
            context.current_module.package_id.clone(),
            context.current_module.segments.clone(),
        ),
        ModulePathAnchorSyntax::Super { depth } => {
            let requested_depth = *depth;
            let depth = requested_depth as usize;
            if depth >= context.current_module.segments.len() {
                return Err(ModuleResolutionError::InvalidSuper {
                    current: context.current_module.clone(),
                    depth: requested_depth,
                });
            }
            let keep = context.current_module.segments.len() - depth;
            (
                context.current_module.package_id.clone(),
                context.current_module.segments[..keep].to_vec(),
            )
        }
        ModulePathAnchorSyntax::Implicit => {
            return Err(ModuleResolutionError::ImplicitDomainForbidden(
                path.segments
                    .iter()
                    .map(|segment| segment.name.clone())
                    .collect(),
            ));
        }
    };
    segments.extend(path.segments.iter().map(|segment| segment.name.clone()));
    let identity = ModuleIdentity {
        package_id,
        segments,
    };
    if graph.contains_module(&identity) {
        Ok(identity)
    } else {
        Err(ModuleResolutionError::UnknownModule(identity))
    }
}

/// Static identity referenced by an import alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "identity", rename_all = "snake_case")]
pub enum ResolvedImportTarget {
    Module(ModuleIdentity),
    StaticItem(DefIdentity),
}

/// Import alias table in a namespace separate from the runtime value scope.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResolvedImportTable {
    pub bindings: BTreeMap<String, ResolvedImportTarget>,
}

/// Binds use declarations to identities using the parser's lossless path index.
pub fn resolve_imports(
    graph: &ModuleGraph,
    context: &ModuleResolverContext,
    module: &Module,
    path_syntax: &[PathSyntaxNode],
) -> Result<ResolvedImportTable, ModuleResolutionError> {
    let mut table = ResolvedImportTable::default();
    for use_decl in &module.uses {
        let path = path_syntax.iter().find_map(|node| match node {
            PathSyntaxNode::ModulePath(path)
                if path.span.start >= use_decl.span.start && path.span.end <= use_decl.span.end =>
            {
                Some(path)
            }
            _ => None,
        });
        let path = path.ok_or(ModuleResolutionError::MissingUsePathSyntax)?;
        resolve_import(graph, context, &use_decl.tree, path, &mut table)?;
    }
    Ok(table)
}

pub(crate) fn resolve_import(
    graph: &ModuleGraph,
    context: &ModuleResolverContext,
    tree: &UseTree,
    path: &ModulePathSyntax,
    table: &mut ResolvedImportTable,
) -> Result<(), ModuleResolutionError> {
    if let UseTree::Path { alias, .. } = tree {
        let leaf = path
            .segments
            .last()
            .ok_or(ModuleResolutionError::MissingUsePathSyntax)?;
        let target = match resolve_module_path(graph, context, path) {
            Ok(module) => ResolvedImportTarget::Module(module),
            Err(error @ ModuleResolutionError::UnknownModule(_)) if path.segments.len() > 1 => {
                let mut parent = path.clone();
                parent.segments.pop();
                let parent = resolve_module_path(graph, context, &parent).map_err(|_| error)?;
                ResolvedImportTarget::StaticItem(graph.static_item(&parent, &leaf.name)?.clone())
            }
            Err(error) => return Err(error),
        };
        let local = alias.as_ref().map_or(&leaf.name, |alias| &alias.name);
        return insert_import(table, local.clone(), target);
    }
    let owner = resolve_module_path(graph, context, path)?;
    match tree {
        UseTree::Path { .. } => unreachable!(),
        UseTree::Item { item, alias, .. } => {
            let definition = graph.static_item(&owner, &item.name)?.clone();
            insert_import(
                table,
                alias.as_ref().unwrap_or(item).name.clone(),
                ResolvedImportTarget::StaticItem(definition),
            )?;
        }
        UseTree::Brace { items, .. } => {
            for item in items {
                resolve_use_item(graph, &owner, item, table)?;
            }
        }
        UseTree::StaticItems { items, .. } => {
            if items.is_empty() {
                return Err(ModuleResolutionError::EmptyStaticImport);
            }
            for item in items {
                resolve_static_use_item(graph, &owner, item, table)?;
            }
        }
    }
    Ok(())
}

fn resolve_static_use_item(
    graph: &ModuleGraph,
    owner: &ModuleIdentity,
    item: &UseItem,
    table: &mut ResolvedImportTable,
) -> Result<(), ModuleResolutionError> {
    // The initial contract permits only explicit leaf imports. Nested and glob imports must
    // be rejected without falling back to the existing module entry expansion.
    let name = item
        .static_leaf_name()
        .ok_or(ModuleResolutionError::UnsupportedNestedUse)?;
    let definition = graph.static_item(owner, &name.name)?.clone();
    if definition.kind != StaticItemKind::Function {
        return Err(ModuleResolutionError::UnsupportedGroupedStaticItemKind {
            name: name.name.clone(),
            kind: definition.kind,
        });
    }
    insert_import(
        table,
        item.alias.as_ref().unwrap_or(name).name.clone(),
        ResolvedImportTarget::StaticItem(definition),
    )
}

fn resolve_use_item(
    graph: &ModuleGraph,
    owner: &ModuleIdentity,
    item: &UseItem,
    table: &mut ResolvedImportTable,
) -> Result<(), ModuleResolutionError> {
    if item.glob {
        return Err(ModuleResolutionError::UnsupportedNestedUse);
    }
    let name = item
        .name
        .as_ref()
        .ok_or(ModuleResolutionError::UnsupportedNestedUse)?;
    let mut child = owner.clone();
    child.segments.push(name.name.clone());
    let target = if graph.contains_module(&child) {
        if !item.nested.is_empty() {
            for nested in &item.nested {
                resolve_use_item(graph, &child, nested, table)?;
            }
            return Ok(());
        }
        ResolvedImportTarget::Module(child)
    } else {
        if !item.nested.is_empty() {
            return Err(ModuleResolutionError::UnknownModule(child));
        }
        ResolvedImportTarget::StaticItem(graph.static_item(owner, &name.name)?.clone())
    };
    insert_import(
        table,
        item.alias.as_ref().unwrap_or(name).name.clone(),
        target,
    )
}

fn insert_import(
    table: &mut ResolvedImportTable,
    local_name: String,
    target: ResolvedImportTarget,
) -> Result<(), ModuleResolutionError> {
    match table.bindings.entry(local_name) {
        Entry::Vacant(binding) => {
            binding.insert(target);
            Ok(())
        }
        Entry::Occupied(binding) => Err(ModuleResolutionError::DuplicateImportBinding(
            binding.key().clone(),
        )),
    }
}
