//! ロックで確定した依存パッケージの公開項目を名前解決とMIRに結び付ける。

use super::super::source_modules::{
    builtin_definition,
    editor::{EditorImportTarget, EditorValue},
    embedded,
};
use super::super::{
    build_generic_map_from_names, impl_target_to_type_label, model_identity_from_artifact,
    register_module_functions, semantic_definition_identity, stdlib_surface, type_from_annotation, typed,
    ConstrainedFunctionLowering, DefaultArgInfo, PackageCodeKind, PackageCodeReference,
    PackageReexports, ReturnedCallableImports, ReturnedCallableSummary, Scheme, Type, TypeEnv,
    TypeVarGen, TypecheckReport, TypecheckViolation,
};
use super::types::PackageTypes;
use crate::parser::ast::{
    Decl, Expr, Function, FunctionSignature, Ident, Module, TraitDecl, TraitItemKind, TypeAnnot,
};
use crate::parser::path_syntax::{
    dependency_use_declarations, ModulePathAnchorSyntax, PathSyntaxNode,
};
use crate::parser::ParserDriver;
use crate::resolver::module_graph::{
    resolve_import, DefIdentity, ModuleGraph, ModuleIdentity, ModuleResolutionError,
    ModuleResolverContext, ResolvedImportTable, ResolvedImportTarget, StaticItemKind,
};
use crate::semantics::mir::MirExprKind;
use crate::typeck::trait_artifact::{
    artifact_source_paths, imported_trait_declarations_from_exports, package_code_symbol,
    package_trait_symbol, portable_dependency_default, TraitArtifactExportError,
};
use crate::typeck::traits::model::TraitIdentity;
use reml_api_ids::StdApiId;
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;
use reml_contracts::stdlib::{v3 as library_contract, StdlibCategory};
use reml_contracts::trait_environment::{
    package_default_code_name, PackageComptimeValue, PackageDictionaryParameter,
    PackageFunctionExport, PackageIdentity, PackageItemAlias, PackageResolutionLock,
    PackageReturnedCallable, PackageScopedIoFunction, PackageSyncOwnershipFunction,
    PackageTypeDeclaration, PackageValueExport, TraitEnvironmentArtifact, TraitExport,
    TypeSyntaxVersion, BUILTIN_DEFINITION_PACKAGE,
};
use reml_mir::rewrite_type_identifiers;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub(in crate::typeck::driver) struct PackageItemImports {
    items: Vec<ImportedItem>,
    /// 依存パッケージの公開型に固有の項目。値を受け取れば使えるので、`use` の有無によらず登録する。
    methods: Vec<ImportedItem>,
    /// 算出プロパティを持つ型と、その名前。
    props: Vec<(String, String)>,
    namespaces: Vec<ImportedNamespace>,
    violations: Vec<TypecheckViolation>,
    reexports: PackageReexports,
    types: PackageTypes,
}

struct ImportedNamespace {
    name: String,
    symbol: String,
    package: String,
    module: String,
}

#[derive(Clone)]
struct ImportedItem {
    definition: SemanticDefinitionIdentity,
    declaration: ImportedDeclaration,
    effects: Vec<String>,
    unresolved_effects: bool,
    effect_rebuild_required: bool,
    future_effects: Option<reml_analysis_model::effect_row::FutureCallableContract>,
    returned_callable: Option<PackageReturnedCallable>,
    scoped_io: Option<PackageScopedIoFunction>,
    sync_ownership: Option<PackageSyncOwnershipFunction>,
    names: Vec<String>,
    symbol: String,
    defaults: Vec<ImportedDefault>,
    dictionaries: Vec<typed::DictParam>,
    signature_traits: Vec<(String, TraitIdentity, String)>,
    trait_parameter_defaults: Vec<ImportedTraitParameterDefault>,
}

#[derive(Clone)]
struct ImportedTraitParameterDefault {
    method: String,
    slot: usize,
    inputs: Vec<usize>,
    /// 引数ではなく、メソッドの既定の本体。
    is_body: bool,
    function: ImportedItem,
}

#[derive(Clone)]
struct ImportedDefault {
    position: usize,
    symbol: String,
    effects: Vec<String>,
    unresolved_effects: bool,
    effect_rebuild_required: bool,
    inputs: Vec<usize>,
    dictionaries: Vec<typed::DictParam>,
}

#[derive(Clone)]
enum ImportedDeclaration {
    Function(Box<Function>),
    Value {
        annotation: TypeAnnot,
        parameters: Vec<String>,
        comptime: Option<PackageComptimeValue>,
    },
    Type,
    Trait(Box<TraitDecl>, TraitIdentity),
    Surface {
        kind: StaticItemKind,
        api_id: Option<StdApiId>,
    },
}

enum ExportedItem<'a> {
    Function(&'a PackageFunctionExport),
    Value(&'a PackageValueExport),
    Type(&'a PackageTypeDeclaration),
    Trait(&'a TraitExport),
    Provider(&'a library_contract::ProviderMember),
    Builtin {
        alias: &'a PackageItemAlias,
        kind: StaticItemKind,
        api_id: Option<StdApiId>,
    },
}

/// 自パッケージ内の別ファイルから、依存先への再公開を参照するための索引。
#[derive(Default)]
pub(in crate::typeck::driver) struct SourceDependencyReexports {
    aliases: BTreeMap<String, PackageItemAlias>,
    definitions: BTreeMap<String, ImportedItem>,
}

impl SourceDependencyReexports {
    pub(in crate::typeck::driver) fn collect<'a>(
        graph: &mut ModuleGraph,
        imports: impl Iterator<Item = &'a PackageItemImports>,
    ) -> Result<Self, TraitArtifactExportError> {
        let mut result = Self::default();
        for imports in imports {
            let definitions = imports
                .items
                .iter()
                .map(|item| (item.definition.def_id.as_str(), item))
                .collect::<HashMap<_, _>>();
            for alias in imports
                .reexports
                .functions
                .iter()
                .chain(&imports.reexports.values)
                .chain(&imports.reexports.types)
                .chain(&imports.reexports.traits)
            {
                let id = external_alias_identity(alias);
                let definition = definitions[id.as_str()];
                result
                    .definitions
                    .entry(id)
                    .or_insert_with(|| definition.clone());
                result.insert(graph, alias.clone())?;
            }
        }
        Ok(result)
    }

    pub(in crate::typeck::driver) fn project_source_aliases(
        &mut self,
        graph: &mut ModuleGraph,
        aliases: &BTreeMap<String, String>,
    ) -> Result<PackageReexports, TraitArtifactExportError> {
        let projected = aliases
            .iter()
            .filter_map(|(name, origin)| {
                let origin = self.aliases.get(origin)?;
                let (module_path, local_name) = name.rsplit_once('.')?;
                Some(PackageItemAlias {
                    module_path: module_path.to_owned(),
                    name: local_name.to_owned(),
                    ..origin.clone()
                })
            })
            .collect::<Vec<_>>();
        let mut reexports = PackageReexports::default();
        for alias in projected {
            let definition = &self.definitions[&external_alias_identity(&alias)];
            reexport_aliases(&mut reexports, definition.declaration.kind()).push(alias.clone());
            self.insert(graph, alias)?;
        }
        Ok(reexports)
    }

    fn insert(
        &mut self,
        graph: &mut ModuleGraph,
        alias: PackageItemAlias,
    ) -> Result<(), TraitArtifactExportError> {
        let id = external_alias_identity(&alias);
        let kind = self.definitions[&id].declaration.kind();
        insert_public_item(
            graph,
            "workspace",
            &alias.module_path,
            &alias.name,
            &id,
            kind,
        )?;
        self.aliases
            .insert(format!("{}.{}", alias.module_path, alias.name), alias);
        Ok(())
    }

    pub(in crate::typeck::driver) fn import_from_source(
        &self,
        graph: &ModuleGraph,
        module: &Module,
        module_path: &str,
        path_syntax: &[PathSyntaxNode],
        imports: &mut PackageItemImports,
    ) {
        if self.aliases.is_empty() {
            return;
        }
        let context = ModuleResolverContext::new(
            "workspace",
            "builtin",
            ModuleIdentity::new("workspace", module_path.split('.')),
        );
        let mut selected = BTreeMap::<&str, BTreeSet<String>>::new();
        for declaration in &module.uses {
            let Some(path) = path_syntax.iter().find_map(|node| match node {
                PathSyntaxNode::ModulePath(path)
                    if path.span.start >= declaration.span.start
                        && path.span.end <= declaration.span.end
                        && matches!(
                            path.anchor,
                            ModulePathAnchorSyntax::Root
                                | ModulePathAnchorSyntax::Self_
                                | ModulePathAnchorSyntax::Super { .. }
                        ) =>
                {
                    Some(path)
                }
                _ => None,
            }) else {
                continue;
            };
            let mut local = ResolvedImportTable::default();
            // 同じ一括導入の通常のソース項目は、既存のソース結合経路で検査する。
            let _ = resolve_import(graph, &context, &declaration.tree, path, &mut local);
            for (alias, target) in local.bindings {
                match target {
                    ResolvedImportTarget::StaticItem(definition) => {
                        if let Some((id, _)) = self.definitions.get_key_value(&definition.stable_id)
                        {
                            selected.entry(id).or_default().insert(alias);
                        }
                    }
                    ResolvedImportTarget::Module(owner) => {
                        let owner = owner.segments.join(".");
                        let prefix = format!("{owner}.");
                        let mut members = false;
                        for (path, reexport) in self.aliases.range(prefix.clone()..) {
                            let Some(member) = path.strip_prefix(&prefix) else {
                                break;
                            };
                            let (id, _) = self
                                .definitions
                                .get_key_value(&external_alias_identity(reexport))
                                .expect("再公開の定義元を登録済み");
                            let names = selected.entry(id).or_default();
                            names.insert(format!("{alias}.{member}"));
                            names.insert(super::super::source_modules::source_visible_name(
                                path.clone(),
                            ));
                            members = true;
                        }
                        if members {
                            imports.namespaces.push(ImportedNamespace {
                                name: alias,
                                symbol: super::super::source_modules::source_visible_name(
                                    owner.clone(),
                                ),
                                package: "workspace".to_owned(),
                                module: owner,
                            });
                        }
                    }
                }
            }
        }
        for (id, names) in selected {
            let mut item = self.definitions[id].clone();
            item.names = names.into_iter().collect();
            imports.items.push(item);
        }
    }
}

fn external_alias_identity(alias: &PackageItemAlias) -> String {
    semantic_definition_identity(
        alias
            .definition_package_id
            .as_deref()
            .expect("依存先の再公開パッケージを記録済み"),
        &alias.definition_module_path,
        &alias.definition_name,
    )
    .def_id
}

fn provider_kind(category: StdlibCategory) -> StaticItemKind {
    match category {
        StdlibCategory::Type => StaticItemKind::Type,
        StdlibCategory::Value => StaticItemKind::Function,
        StdlibCategory::Constructor => unreachable!("構築子は公開型の導入時に登録する"),
    }
}

impl ImportedDeclaration {
    fn kind(&self) -> StaticItemKind {
        match self {
            Self::Function(_) => StaticItemKind::Function,
            Self::Value { .. } => StaticItemKind::Const,
            Self::Type => StaticItemKind::Type,
            Self::Trait(..) => StaticItemKind::Trait,
            Self::Surface { kind, .. } => *kind,
        }
    }
}

fn reexport_aliases(
    reexports: &mut PackageReexports,
    kind: StaticItemKind,
) -> &mut Vec<PackageItemAlias> {
    match kind {
        StaticItemKind::Function => &mut reexports.functions,
        StaticItemKind::Const => &mut reexports.values,
        StaticItemKind::Type => &mut reexports.types,
        StaticItemKind::Trait => &mut reexports.traits,
        _ => unreachable!("パッケージの公開項目は定義種別を持つ"),
    }
}

fn public_alias_groups(
    artifact: &TraitEnvironmentArtifact,
) -> [(StaticItemKind, &[PackageItemAlias]); 4] {
    [
        (StaticItemKind::Function, &artifact.public_function_aliases),
        (StaticItemKind::Const, &artifact.public_value_aliases),
        (StaticItemKind::Type, &artifact.public_type_aliases),
        (StaticItemKind::Trait, &artifact.public_trait_aliases),
    ]
}

fn validate_builtin_aliases(
    artifacts: &[TraitEnvironmentArtifact],
) -> Result<BTreeMap<&PackageItemAlias, Option<StdApiId>>, TraitArtifactExportError> {
    let mut validated = BTreeMap::new();
    for artifact in artifacts {
        for (kind, aliases) in public_alias_groups(artifact) {
            for alias in aliases.iter().filter(|alias| alias.is_builtin()) {
                let path = alias.definition_path();
                if kind == StaticItemKind::Type && embedded::type_paths().any(|name| name == path) {
                    validated.insert(alias, None);
                    continue;
                }
                let (_, api_id) = builtin_definition(&path)
                    .filter(|(actual, _)| *actual == kind)
                    .ok_or_else(|| {
                        TraitArtifactExportError::InvalidImportedContract(format!(
                            "標準APIの再公開先を解決できません: {path}"
                        ))
                    })?;
                validated.insert(alias, api_id);
            }
        }
    }
    Ok(validated)
}

impl PackageItemImports {
    fn callable_items(&self) -> impl Iterator<Item = &ImportedItem> {
        self.items.iter().chain(&self.methods).flat_map(|item| {
            std::iter::once(item).chain(
                item.trait_parameter_defaults
                    .iter()
                    .map(|default| &default.function),
            )
        })
    }

    pub(in crate::typeck::driver) fn sync_ownership_imports(
        &self,
    ) -> HashMap<String, super::super::cursor_ownership::ImportedFunction> {
        use super::super::cursor_ownership::ImportedFunction;
        self.items
            .iter()
            .chain(&self.methods)
            .filter_map(|item| {
                let ImportedDeclaration::Function(function) = &item.declaration else {
                    return None;
                };
                let (parameter_types, copy_required, verified) =
                    if let Some(contract) = &item.sync_ownership {
                        (
                            contract.parameter_types.clone(),
                            contract.copy_required.iter().cloned().collect(),
                            true,
                        )
                    } else if !function.generics.is_empty() {
                        (
                            function
                                .params
                                .iter()
                                .map(|param| {
                                    param
                                        .type_annotation
                                        .as_ref()
                                        .map(|ty| ty.render())
                                        .unwrap_or_default()
                                })
                                .collect(),
                            function
                                .generics
                                .iter()
                                .map(|parameter| parameter.name.clone())
                                .collect(),
                            false,
                        )
                    } else {
                        return None;
                    };
                Some((
                    item,
                    ImportedFunction {
                        definition: item.definition.clone(),
                        parameter_types,
                        copy_required,
                        verified,
                    },
                ))
            })
            .flat_map(|(item, function)| {
                item.names
                    .iter()
                    .cloned()
                    .chain(std::iter::once(item.symbol.clone()))
                    .map(move |name| (name, function.clone()))
            })
            .collect()
    }

    pub(in crate::typeck::driver) fn scoped_io_imports(
        &self,
    ) -> HashMap<&str, &PackageScopedIoFunction> {
        self.items
            .iter()
            .chain(&self.methods)
            .flat_map(|item| {
                item.scoped_io.iter().flat_map(|contract| {
                    item.names.iter().map(move |name| (name.as_str(), contract))
                })
            })
            .collect()
    }

    /// 依存パッケージの公開面に、内蔵モジュールの型が現れるか。
    pub(in crate::typeck::driver) fn requires_embedded_modules(&self) -> bool {
        self.types.requires_embedded_modules
    }

    pub(in crate::typeck::driver) fn resolve(
        module: Option<&Module>,
        path_syntax: &[PathSyntaxNode],
        lock: &PackageResolutionLock,
        module_path: &str,
        artifacts: &[TraitEnvironmentArtifact],
    ) -> Result<Self, TraitArtifactExportError> {
        let builtins = validate_builtin_aliases(artifacts)?;
        let types = PackageTypes::from_artifacts(artifacts)?;
        let mut result = Self {
            types,
            ..Self::default()
        };
        result.import_methods(artifacts)?;
        let Some(module) = module else {
            return Ok(result);
        };
        let mut dependency_uses = dependency_use_declarations(module, path_syntax).peekable();
        if dependency_uses.peek().is_none() {
            return Ok(result);
        }

        let mut graph = ModuleGraph::new();
        let mut exports = BTreeMap::new();
        let mut packages = BTreeMap::new();
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            packages.insert(package_id.clone(), &artifact.package);
            for export in artifact
                .public_functions
                .iter()
                .filter(|export| export.method.is_none())
            {
                let definition =
                    semantic_definition_identity(&package_id, &export.module_path, &export.name);
                insert_public_item(
                    &mut graph,
                    &package_id,
                    &export.module_path,
                    &export.name,
                    &definition.def_id,
                    StaticItemKind::Function,
                )?;
                exports.insert(
                    definition.def_id,
                    (artifact, ExportedItem::Function(export)),
                );
            }
            for export in &artifact.public_values {
                let definition =
                    semantic_definition_identity(&package_id, &export.module_path, &export.name);
                insert_public_item(
                    &mut graph,
                    &package_id,
                    &export.module_path,
                    &export.name,
                    &definition.def_id,
                    StaticItemKind::Const,
                )?;
                exports.insert(definition.def_id, (artifact, ExportedItem::Value(export)));
            }
            for export in artifact
                .type_declarations
                .iter()
                .filter(|declaration| declaration.is_public)
            {
                let definition =
                    semantic_definition_identity(&package_id, &export.module_path, &export.name);
                insert_public_item(
                    &mut graph,
                    &package_id,
                    &export.module_path,
                    &export.name,
                    &definition.def_id,
                    StaticItemKind::Type,
                )?;
                exports.insert(definition.def_id, (artifact, ExportedItem::Type(export)));
            }
            for (kind, aliases) in public_alias_groups(artifact) {
                for alias in aliases {
                    let definition = semantic_definition_identity(
                        alias
                            .definition_package_id
                            .as_deref()
                            .unwrap_or(&package_id),
                        &alias.definition_module_path,
                        &alias.definition_name,
                    );
                    insert_public_item(
                        &mut graph,
                        &package_id,
                        &alias.module_path,
                        &alias.name,
                        &definition.def_id,
                        kind,
                    )?;
                    if let Some(&api_id) = builtins.get(alias) {
                        exports.insert(
                            definition.def_id,
                            (
                                artifact,
                                ExportedItem::Builtin {
                                    alias,
                                    kind,
                                    api_id,
                                },
                            ),
                        );
                    }
                }
            }
            for export in artifact
                .traits
                .iter()
                .filter(|export| export.visibility == "public")
            {
                let module = &export.identity.module_path;
                let name = &export.identity.declaration_name;
                let definition = semantic_definition_identity(&package_id, module, name);
                insert_public_item(
                    &mut graph,
                    &package_id,
                    module,
                    name,
                    &definition.def_id,
                    StaticItemKind::Trait,
                )?;
                exports.insert(definition.def_id, (artifact, ExportedItem::Trait(export)));
            }
        }
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            for member in library_contract::provider_members(&artifact.package.name) {
                let owner = ModuleIdentity::new(&package_id, member.module_path.split('.'));
                if graph.static_item(&owner, &member.name).is_ok() {
                    continue;
                }
                let definition =
                    semantic_definition_identity(&package_id, &member.module_path, &member.name);
                insert_public_item(
                    &mut graph,
                    &package_id,
                    &member.module_path,
                    &member.name,
                    &definition.def_id,
                    provider_kind(member.category),
                )?;
                exports.insert(
                    definition.def_id,
                    (artifact, ExportedItem::Provider(member)),
                );
            }
        }

        let context =
            ModuleResolverContext::from_package_lock(lock, "builtin", module_path.split('.'))
                .map_err(invalid_module_graph)?;
        let mut bindings = BTreeMap::new();
        let mut public_names = BTreeSet::new();
        for (declaration, path) in dependency_uses {
            let mut declaration_imports = ResolvedImportTable::default();
            let resolved = resolve_import(
                &graph,
                &context,
                &declaration.tree,
                path,
                &mut declaration_imports,
            );
            if let Err(error) = resolved {
                if let Some(package) = path.runtime_profile_package() {
                    if let crate::parser::path_syntax::ModulePathAnchorSyntax::Package {
                        alias,
                        ..
                    } = &path.anchor
                    {
                        let correct_package = lock
                            .direct_dependencies
                            .iter()
                            .find(|edge| edge.import_alias == *alias)
                            .and_then(|edge| packages.get(&edge.package_id))
                            .is_some_and(|identity| identity.name == package);
                        if !correct_package {
                            result
                                .violations
                                .push(TypecheckViolation::profile_artifact_required(
                                    path.span,
                                    &declaration.tree.render(),
                                    package,
                                ));
                            continue;
                        }
                    }
                }
                let name = match error {
                    ModuleResolutionError::DuplicateImportBinding(name) => name,
                    _ => declaration.tree.render(),
                };
                result
                    .violations
                    .push(TypecheckViolation::module_item_unresolved(path.span, &name));
                continue;
            }
            if let Some(name) = declaration_imports
                .bindings
                .keys()
                .find(|name| bindings.contains_key(*name))
            {
                result
                    .violations
                    .push(TypecheckViolation::module_item_unresolved(path.span, name));
                continue;
            }
            if declaration.is_pub {
                public_names.extend(declaration_imports.bindings.keys().cloned());
            }
            bindings.extend(declaration_imports.bindings);
        }

        let mut selected = BTreeMap::<String, BTreeSet<String>>::new();
        for (alias, target) in bindings {
            let public = public_names.contains(&alias);
            match target {
                ResolvedImportTarget::StaticItem(definition) => {
                    if public {
                        let (artifact, item) = &exports[&definition.stable_id];
                        item.record_reexport(
                            &mut result.reexports,
                            &artifact.package,
                            module_path,
                            &alias,
                        );
                    }
                    selected
                        .entry(definition.stable_id)
                        .or_default()
                        .insert(alias);
                }
                ResolvedImportTarget::Module(owner) => {
                    let package = packages[&owner.package_id];
                    let canonical = package_code_symbol(package, &owner.segments.join("."));
                    for definition in graph.static_items().filter(|definition| {
                        definition.module.package_id == owner.package_id
                            && definition.module.segments.starts_with(&owner.segments)
                    }) {
                        let mut member =
                            definition.module.segments[owner.segments.len()..].to_vec();
                        member.push(definition.local_name.clone());
                        let member = member.join(".");
                        let visible = format!("{alias}.{member}");
                        if public {
                            let (origin, item) = &exports[&definition.stable_id];
                            item.record_reexport(
                                &mut result.reexports,
                                &origin.package,
                                module_path,
                                &visible,
                            );
                        }
                        let names = selected.entry(definition.stable_id.clone()).or_default();
                        names.insert(visible);
                        names.insert(format!("{canonical}.{member}"));
                    }
                    result.namespaces.push(ImportedNamespace {
                        name: alias,
                        symbol: canonical,
                        package: owner.package_id,
                        module: owner.segments.join("."),
                    });
                }
            }
        }
        for (id, names) in selected {
            let (artifact, export) = &exports[&id];
            result.items.push(ImportedItem::parse(
                &id,
                export,
                artifact,
                names,
                &result.types,
            )?);
        }
        Ok(result)
    }

    fn import_methods(
        &mut self,
        artifacts: &[TraitEnvironmentArtifact],
    ) -> Result<(), TraitArtifactExportError> {
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            for export in &artifact.public_functions {
                let Some(method) = &export.method else {
                    continue;
                };
                // 同じパッケージの別のモジュールの型と同じく、`module.impl__Type__item` で引く。
                let name = package_code_symbol(
                    &artifact.package,
                    &format!("{}.{}", export.module_path, export.name),
                );
                let definition =
                    semantic_definition_identity(&package_id, &export.module_path, &export.name);
                self.methods.push(ImportedItem::parse(
                    &definition.def_id,
                    &ExportedItem::Function(export),
                    artifact,
                    BTreeSet::from([name]),
                    &self.types,
                )?);
                if method.is_prop {
                    let owner = package_code_symbol(
                        &artifact.package,
                        &format!("{}.{}", export.module_path, method.owner),
                    );
                    self.props.push((
                        super::super::props::imported_key(&owner),
                        method.name.clone(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub(in crate::typeck::driver) fn editor_import(
        &self,
        local_name: &str,
    ) -> Option<EditorImportTarget> {
        if let Some(namespace) = self
            .namespaces
            .iter()
            .find(|namespace| namespace.name == local_name)
        {
            let prefix = format!("{local_name}.");
            let members = || {
                self.items
                    .iter()
                    .filter(|item| item.names.iter().any(|name| name.starts_with(&prefix)))
            };
            return Some(EditorImportTarget {
                package: namespace.package.clone(),
                definition: namespace.module.clone(),
                namespace: true,
                values: members().filter_map(ImportedItem::editor_value).collect(),
                types: members().filter_map(ImportedItem::editor_type).collect(),
            });
        }
        let item = self
            .items
            .iter()
            .find(|item| item.names.iter().any(|name| name == local_name))?;
        let definition = item.editor_definition()?;
        Some(EditorImportTarget {
            package: item.definition.package_id.clone(),
            definition,
            namespace: false,
            values: item.editor_value().into_iter().collect(),
            types: item.editor_type().into_iter().collect(),
        })
    }

    pub(in crate::typeck::driver) fn register_types(&self, env: &mut TypeEnv) {
        let visible = self
            .items
            .iter()
            .filter(|item| matches!(item.declaration, ImportedDeclaration::Type))
            .flat_map(|item| {
                item.names
                    .iter()
                    .map(|name| (name.clone(), item.symbol.clone()))
            })
            .collect();
        self.types.register(env, &visible);
        let provider_aliases = self.surface_type_aliases().collect();
        env.import_type_reexports(&provider_aliases);
        env.import_type_constructor_reexports(&provider_aliases);
    }

    pub(in crate::typeck::driver) fn must_use_functions(
        &self,
    ) -> impl Iterator<Item = (String, String)> + '_ {
        self.items.iter().chain(&self.methods).flat_map(|item| {
            let owner = match &item.declaration {
                ImportedDeclaration::Function(function)
                    if function
                        .attrs
                        .iter()
                        .any(|attribute| attribute.name.name == "must_use") =>
                {
                    Some(format!(
                        "{}.{}",
                        item.definition.module_id, function.name.name
                    ))
                }
                _ => None,
            };
            item.names
                .iter()
                .filter_map(move |name| owner.as_ref().map(|owner| (name.clone(), owner.clone())))
        })
    }

    pub(in crate::typeck::driver) fn surface_type_aliases(
        &self,
    ) -> impl Iterator<Item = (String, String)> + '_ {
        self.items
            .iter()
            .filter(|item| {
                matches!(
                    item.declaration,
                    ImportedDeclaration::Surface {
                        kind: StaticItemKind::Type,
                        ..
                    }
                )
            })
            .flat_map(|item| {
                item.names
                    .iter()
                    .map(|name| (name.clone(), item.symbol.clone()))
            })
    }

    pub(in crate::typeck::driver) fn register_provider_type_declarations(&self, env: &mut TypeEnv) {
        self.types.register_provider_type_declarations(env);
    }

    pub(in crate::typeck::driver) fn extend_traits(
        &self,
        declarations: &mut Vec<TraitDecl>,
        identities: &mut HashMap<String, TraitIdentity>,
    ) {
        for item in &self.items {
            let ImportedDeclaration::Trait(declaration, identity) = &item.declaration else {
                continue;
            };
            for name in &item.names {
                let internal = name.replace('.', "::");
                for name in std::iter::once(name).chain((internal != *name).then_some(&internal)) {
                    let mut declaration = declaration.as_ref().clone();
                    declaration.name.name.clone_from(name);
                    declarations.push(declaration);
                    identities.insert(name.clone(), identity.clone());
                }
            }
        }
    }

    pub(in crate::typeck::driver) fn type_declarations(&self) -> &[Decl] {
        &self.types.declarations
    }

    pub(in crate::typeck::driver) fn register(
        &self,
        env: &mut TypeEnv,
        var_gen: &mut TypeVarGen,
        defaults: &mut HashMap<String, DefaultArgInfo>,
        dictionary_functions: &mut HashMap<String, ConstrainedFunctionLowering>,
        violations: &mut Vec<TypecheckViolation>,
    ) -> (ReturnedCallableImports, Vec<SemanticDefinitionIdentity>) {
        let mut returned = ReturnedCallableImports::new();
        let mut generalizable = Vec::new();
        violations.extend(self.violations.iter().cloned());
        for namespace in &self.namespaces {
            env.mark_imported_namespace_alias(&namespace.name, &namespace.symbol);
        }
        for name in self.methods.iter().flat_map(|item| &item.names) {
            env.insert_inherent_symbol(name.clone());
        }
        for (owner, name) in &self.props {
            env.insert_prop(owner, name);
        }
        let mut value_types = TypeEnv::new();
        stdlib_surface::types::apply_prelude_types(&mut value_types);
        self.types
            .register_provider_type_declarations(&mut value_types);
        if self.types.requires_embedded_modules {
            embedded::register_types(&mut value_types);
        }
        self.types.register(&mut value_types, &HashMap::new());
        for item in &self.items {
            let ImportedDeclaration::Trait(declaration, identity) = &item.declaration else {
                continue;
            };
            for default in item
                .trait_parameter_defaults
                .iter()
                .filter(|default| !default.is_body)
            {
                let signature = trait_method_signature(declaration, &default.method)
                    .expect("既定式の対象メソッドを読み込み時に検証済み");
                let entry = defaults
                    .entry(super::super::package_defaults::trait_method_key(
                        identity,
                        &default.method,
                    ))
                    .or_insert_with(|| {
                        super::super::package_defaults::declared_arguments(&signature.params, false)
                    });
                super::super::package_defaults::set_default_call(
                    entry,
                    default.slot,
                    default.function.symbol.clone(),
                    signature.params[default.slot].span,
                    default.inputs.clone(),
                );
            }
        }
        for item in self.callable_items() {
            let declaration = match &item.declaration {
                ImportedDeclaration::Function(function) => function.as_ref(),
                ImportedDeclaration::Type
                | ImportedDeclaration::Trait(..)
                | ImportedDeclaration::Surface {
                    kind: StaticItemKind::Type,
                    ..
                } => continue,
                ImportedDeclaration::Surface { .. } => {
                    for name in &item.names {
                        env.import_value_alias(&item.symbol, name);
                    }
                    continue;
                }
                ImportedDeclaration::Value {
                    annotation,
                    parameters,
                    comptime,
                } => {
                    let generics = build_generic_map_from_names(parameters, var_gen);
                    if let Some(ty) =
                        type_from_annotation(annotation, Some(&generics), &value_types, violations)
                    {
                        let comptime = match comptime {
                            Some(value) => {
                                match super::super::comptime::decode_package_value(
                                    value,
                                    &ty,
                                    annotation.span,
                                ) {
                                    Some(value) => Some(std::sync::Arc::new(value)),
                                    None => {
                                        violations.push(TypecheckViolation::record_field_error(
                                        annotation.span,
                                        "comptime.artifact_type_mismatch",
                                        format!("依存パッケージの確定値と公開型が一致しません（{}）。", item.symbol),
                                    ));
                                        continue;
                                    }
                                }
                            }
                            None => None,
                        };
                        let unresolved_effects = item.unresolved_effects
                            && matches!(ty, Type::Arrow { .. } | Type::Forall { .. });
                        let mut scheme = Scheme::simple(ty);
                        scheme.set_effects(
                            item.effects.iter().cloned().collect(),
                            unresolved_effects,
                        );
                        scheme.quantifiers = parameters
                            .iter()
                            .map(|parameter| generics[parameter])
                            .collect();
                        for name in &item.names {
                            env.insert_semantic_definition(
                                name,
                                scheme.clone(),
                                item.definition.clone(),
                            );
                            env.mark_module_value(name);
                            if let Some(value) = &comptime {
                                env.set_comptime_value(name, value.clone());
                            }
                            if item.effect_rebuild_required && unresolved_effects {
                                env.mark_effect_rebuild_required(name);
                            }
                        }
                    }
                    continue;
                }
            };
            let mut signature_env = env.enter_scope();
            for (name, identity, canonical) in &item.signature_traits {
                signature_env.insert_trait_identity(name.clone(), identity.clone());
                if let Some(arity) = env.trait_arity(canonical) {
                    signature_env.insert_trait_arity(name.clone(), arity);
                }
            }
            register_module_functions(
                std::slice::from_ref(declaration),
                &mut signature_env,
                var_gen,
                violations,
                None,
            );
            let binding = signature_env
                .lookup(&declaration.name.name)
                .expect("registered function signature");
            let mut scheme = binding.scheme.clone();
            scheme.set_effects(
                item.effects.iter().cloned().collect(),
                item.unresolved_effects,
            );
            if let Some(contract) = &item.future_effects {
                scheme.update_future_contract(contract);
            }
            if let Some(contract) = &item.returned_callable {
                let result = match &scheme.ty {
                    Type::Arrow { result, .. }
                        if matches!(result.as_ref(), Type::Arrow { .. } | Type::Forall { .. }) =>
                    {
                        Some(result)
                    }
                    _ => None,
                };
                let valid_signature = result.is_some_and(|result| {
                    !contract.generalizable
                        || (!declaration.is_async
                            && !declaration.is_unsafe
                            && scheme.constraints.is_empty()
                            && scheme.trait_obligations.is_empty()
                            && scheme
                                .quantifiers
                                .iter()
                                .any(|ty| result.contains_variable(ty)))
                });
                if valid_signature {
                    returned.insert(
                        item.definition.def_id.clone(),
                        (
                            item.definition.clone(),
                            ReturnedCallableSummary::from(contract),
                        ),
                    );
                    if contract.generalizable {
                        generalizable.push(item.definition.clone());
                    }
                } else {
                    violations.push(TypecheckViolation::record_field_error(
                        declaration.span,
                        "language.package.returned_callable_signature",
                        format!(
                            "戻り値の契約が公開署名と一致しません: {}",
                            item.definition.def_id
                        ),
                    ));
                }
            }
            let mut info = DefaultArgInfo {
                names: declaration
                    .params
                    .iter()
                    .map(|param| param.call_name().map(|ident| ident.name.clone()))
                    .collect(),
                defaults: declaration
                    .params
                    .iter()
                    .map(|param| param.default.clone())
                    .collect(),
                default_inputs: BTreeMap::new(),
                label_definitions: BTreeMap::new(),
                label_module: None,
            };
            for default in &item.defaults {
                let parameter = &declaration.params[default.position];
                let mut signature = declaration.clone();
                signature.name.name.clone_from(&default.symbol);
                signature.params = default
                    .inputs
                    .iter()
                    .map(|&position| {
                        let mut input = declaration.params[position].clone();
                        input.default = None;
                        input
                    })
                    .collect();
                signature.ret_type = parameter.type_annotation.clone();
                signature.is_async = false;
                register_module_functions(
                    std::slice::from_ref(&signature),
                    &mut signature_env,
                    var_gen,
                    violations,
                    None,
                );
                let mut scheme = signature_env
                    .lookup(&default.symbol)
                    .expect("既定式の署名を登録済み")
                    .scheme
                    .clone();
                scheme.set_effects(
                    default.effects.iter().cloned().collect(),
                    default.unresolved_effects,
                );
                if let Some(lowering) =
                    imported_lowering(&signature, &scheme, &default.dictionaries)
                {
                    dictionary_functions.insert(default.symbol.clone(), lowering);
                }
                env.insert_semantic_definition(
                    &default.symbol,
                    scheme,
                    semantic_definition_identity(
                        &item.definition.package_id,
                        &item.definition.module_id,
                        &default.symbol,
                    ),
                );
                if default.effect_rebuild_required {
                    env.mark_effect_rebuild_required(&default.symbol);
                }
                let span = parameter.span;
                info.defaults[default.position] = Some(Expr::call(
                    Expr::identifier(Ident {
                        name: default.symbol.clone(),
                        span,
                    }),
                    Vec::new(),
                    span,
                ));
                if !default.inputs.is_empty() {
                    info.default_inputs
                        .insert(default.position, default.inputs.clone());
                }
            }
            let lowering = imported_lowering(declaration, &scheme, &item.dictionaries);
            for name in &item.names {
                env.insert_semantic_definition(name, scheme.clone(), item.definition.clone());
                if item.effect_rebuild_required {
                    env.mark_effect_rebuild_required(name);
                }
                defaults.insert(name.clone(), info.clone());
                if let Some(lowering) = &lowering {
                    dictionary_functions.insert(name.clone(), lowering.clone());
                }
            }
        }
        (returned, generalizable)
    }

    pub(in crate::typeck::driver) fn link(&self, report: &mut TypecheckReport) {
        report.dependency_reexports = self.reexports.clone();
        let symbols = self
            .callable_items()
            .filter(|item| {
                matches!(
                    item.declaration,
                    ImportedDeclaration::Function(_) | ImportedDeclaration::Value { .. }
                )
            })
            .flat_map(|item| {
                let names = item
                    .names
                    .iter()
                    .map(move |name| (name.as_str(), (item, item.symbol.as_str(), true)));
                let defaults = item.defaults.iter().map(move |default| {
                    (
                        default.symbol.as_str(),
                        (item, default.symbol.as_str(), false),
                    )
                });
                names.chain(defaults)
            })
            .collect::<HashMap<_, _>>();
        if symbols.is_empty() {
            return;
        }
        for function in &mut report.mir.functions {
            let locals = report.local_references.get(&function.name);
            let mut changed = false;
            for expression in &mut function.exprs {
                if expression.std_api_id.is_some() {
                    continue;
                }
                if let MirExprKind::Identifier { ident } = &mut expression.kind {
                    let Some(&(import, symbol, may_be_local)) = symbols.get(ident.name.as_str())
                    else {
                        continue;
                    };
                    if may_be_local && locals.is_some_and(|spans| spans.contains(&ident.span)) {
                        continue;
                    }
                    ident.name = symbol.to_owned();
                    report.required_package_code.insert(
                        symbol.to_owned(),
                        PackageCodeReference {
                            package_id: import.definition.package_id.clone(),
                            kind: match import.declaration {
                                ImportedDeclaration::Function(_) => PackageCodeKind::Function,
                                ImportedDeclaration::Value { .. } => PackageCodeKind::ModuleValue,
                                _ => {
                                    unreachable!("依存先の実行コードを必要とする値だけを選択済み")
                                }
                            },
                        },
                    );
                    changed = true;
                }
            }
            if changed {
                function.allocation_body_sha256 =
                    reml_mir::serialized_mir_function_allocation_body_sha256(function).ok();
            }
        }
    }
}

impl ExportedItem<'_> {
    fn record_reexport(
        &self,
        reexports: &mut PackageReexports,
        package: &PackageIdentity,
        module_path: &str,
        visible: &str,
    ) {
        let (target_module, target_name, aliases) = match self {
            Self::Function(item) => (&item.module_path, &item.name, &mut reexports.functions),
            Self::Value(item) => (&item.module_path, &item.name, &mut reexports.values),
            Self::Type(item) => (&item.module_path, &item.name, &mut reexports.types),
            Self::Trait(item) => (
                &item.identity.module_path,
                &item.identity.declaration_name,
                &mut reexports.traits,
            ),
            Self::Provider(item) => (
                &item.module_path,
                &item.name,
                reexport_aliases(reexports, provider_kind(item.category)),
            ),
            Self::Builtin { alias, kind, .. } => (
                &alias.definition_module_path,
                &alias.definition_name,
                reexport_aliases(reexports, *kind),
            ),
        };
        let (module_path, name) = match visible.rsplit_once('.') {
            Some((namespace, name)) => (format!("{module_path}.{namespace}"), name),
            None => (module_path.to_owned(), visible),
        };
        aliases.push(PackageItemAlias {
            module_path,
            name: name.to_owned(),
            definition_module_path: target_module.clone(),
            definition_name: target_name.clone(),
            definition_package_id: Some(if matches!(self, Self::Builtin { .. }) {
                BUILTIN_DEFINITION_PACKAGE.to_owned()
            } else {
                package.canonical_id()
            }),
        });
    }
}

impl ImportedItem {
    fn editor_value(&self) -> Option<EditorValue> {
        match self.declaration {
            ImportedDeclaration::Function(_) | ImportedDeclaration::Value { .. } => {
                Some(EditorValue::Linked(self.symbol.clone()))
            }
            ImportedDeclaration::Surface { api_id, .. } => api_id.map(EditorValue::Api),
            _ => None,
        }
    }

    fn editor_type(&self) -> Option<(String, String)> {
        if !matches!(
            self.declaration,
            ImportedDeclaration::Type
                | ImportedDeclaration::Surface {
                    kind: StaticItemKind::Type,
                    ..
                }
        ) {
            return None;
        }
        Some((self.symbol.clone(), self.editor_definition()?))
    }

    fn editor_definition(&self) -> Option<String> {
        let name = self.definition.def_id.rsplit("::").next()?;
        Some(format!("{}.{}", self.definition.module_id, name))
    }

    fn parse(
        stable_id: &str,
        export: &ExportedItem<'_>,
        artifact: &TraitEnvironmentArtifact,
        names: BTreeSet<String>,
        types: &PackageTypes,
    ) -> Result<Self, TraitArtifactExportError> {
        let public_surface = match export {
            ExportedItem::Provider(member) => Some((
                semantic_definition_identity(
                    &artifact.package.canonical_id(),
                    &member.module_path,
                    &member.name,
                ),
                member.binding_path.clone(),
                provider_kind(member.category),
                (member.category == StdlibCategory::Value)
                    .then(|| StdApiId::from_canonical_path(&member.binding_path)),
            )),
            ExportedItem::Builtin {
                alias,
                kind,
                api_id,
            } => Some((
                semantic_definition_identity(
                    BUILTIN_DEFINITION_PACKAGE,
                    &alias.definition_module_path,
                    &alias.definition_name,
                ),
                alias.definition_path(),
                *kind,
                *api_id,
            )),
            _ => None,
        };
        if let Some((definition, symbol, kind, api_id)) = public_surface {
            return Ok(Self {
                definition,
                declaration: ImportedDeclaration::Surface { kind, api_id },
                effects: Vec::new(),
                unresolved_effects: false,
                effect_rebuild_required: false,
                future_effects: None,
                returned_callable: None,
                scoped_io: None,
                sync_ownership: None,
                names: names.into_iter().collect(),
                symbol,
                defaults: Vec::new(),
                dictionaries: Vec::new(),
                signature_traits: Vec::new(),
                trait_parameter_defaults: Vec::new(),
            });
        }
        let (module_path, name, code_name, mut declaration) = match export {
            ExportedItem::Function(export) => (
                &export.module_path,
                &export.name,
                export.code_name(),
                ImportedDeclaration::Function(Box::new(parse_function_signature(
                    &export.signature,
                    export
                        .method
                        .as_ref()
                        .map_or(&export.name, |method| &method.name),
                    stable_id,
                    export.type_syntax,
                )?)),
            ),
            ExportedItem::Value(export) => (
                &export.module_path,
                &export.name,
                export.code_name(),
                parse_value_declaration(export, stable_id)?,
            ),
            ExportedItem::Type(export) => (
                &export.module_path,
                &export.name,
                export.name.as_str(),
                ImportedDeclaration::Type,
            ),
            ExportedItem::Trait(export) => (
                &export.identity.module_path,
                &export.identity.declaration_name,
                export.identity.declaration_name.as_str(),
                ImportedDeclaration::Trait(
                    Box::new(
                        imported_trait_declarations_from_exports(std::slice::from_ref(*export))?
                            .remove(0),
                    ),
                    model_identity_from_artifact(&export.identity),
                ),
            ),
            ExportedItem::Provider(_) | ExportedItem::Builtin { .. } => {
                unreachable!("提供面の型と値は登録済みの束縛を使う")
            }
        };
        let package = &artifact.package;
        let package_id = package.canonical_id();
        let mut defaults = Vec::new();
        let mut dictionaries = Vec::new();
        let mut signature_traits = Vec::new();
        let mut trait_parameter_defaults = Vec::new();
        let symbol = match &mut declaration {
            ImportedDeclaration::Function(function) => {
                types.qualify_function(&package_id, module_path, function);
                if let ExportedItem::Function(export) = export {
                    for (name, identity) in &export.trait_bindings {
                        let model = model_identity_from_artifact(identity);
                        let symbol = package_trait_symbol(
                            &identity.definition_package,
                            &identity.module_path,
                            &identity.declaration_name,
                        );
                        let source = name.replace("::", ".");
                        if source != *name {
                            signature_traits.push((source, model.clone(), symbol.clone()));
                        }
                        signature_traits.push((name.clone(), model, symbol));
                    }
                    dictionaries = parse_dictionaries(
                        &export.dictionaries,
                        artifact,
                        module_path,
                        function.params.len(),
                        stable_id,
                    )?;
                    for (&position, effects) in &export.default_effects {
                        let inputs = export
                            .default_inputs
                            .get(&position)
                            .cloned()
                            .unwrap_or_default();
                        if !function.params.get(position).is_some_and(|param| {
                            param.default.is_none() && param.type_annotation.is_some()
                        }) || inputs.iter().any(|&input| input >= function.params.len())
                        {
                            return Err(TraitArtifactExportError::InvalidImportedContract(
                                format!(
                                    "公開関数の既定式を割り当てられません: {stable_id} 引数 {}",
                                    position.saturating_add(1),
                                ),
                            ));
                        }
                        let name = package_default_code_name(code_name, position);
                        let default_dictionaries = parse_dictionaries(
                            export
                                .default_dictionaries
                                .get(&position)
                                .map_or(&[], Vec::as_slice),
                            artifact,
                            module_path,
                            inputs.len(),
                            stable_id,
                        )?;
                        defaults.push(ImportedDefault {
                            position,
                            symbol: package_code_symbol(package, &name),
                            effects: effects.clone(),
                            unresolved_effects: export.default_effects_complete.get(&position)
                                != Some(&true),
                            effect_rebuild_required: !export
                                .default_effects_complete
                                .contains_key(&position),
                            inputs,
                            dictionaries: default_dictionaries,
                        });
                    }
                }
                package_code_symbol(package, code_name)
            }
            ImportedDeclaration::Value {
                annotation,
                parameters,
                ..
            } => {
                types.qualify_value(&package_id, module_path, parameters, annotation);
                package_code_symbol(package, code_name)
            }
            ImportedDeclaration::Type => types
                .name(&package_id, module_path, name)
                .expect("型の宣言と名前を登録済み")
                .to_owned(),
            ImportedDeclaration::Trait(trait_decl, _) => {
                if let ExportedItem::Trait(export) = export {
                    trait_parameter_defaults =
                        imported_trait_parameter_defaults(trait_decl, export, artifact, types)?;
                }
                String::new()
            }
            ImportedDeclaration::Surface { .. } => {
                unreachable!("提供面の型と値は登録済みの束縛を使う")
            }
        };
        let scoped_io = match &declaration {
            ImportedDeclaration::Function(function) => artifact
                .scoped_io_borrows
                .as_ref()
                .and_then(|contract| {
                    contract.functions.iter().find(|facts| {
                        facts.module_path == *module_path
                            && facts.name == *name
                            && facts.arity == function.params.len()
                    })
                })
                .cloned(),
            _ => None,
        };
        let sync_ownership = match &declaration {
            ImportedDeclaration::Function(function) => artifact
                .sync_ownership
                .as_ref()
                .and_then(|contract| {
                    contract.functions.iter().find(|facts| {
                        facts.module_path == *module_path
                            && facts.name == *name
                            && facts.parameter_types.len() == function.params.len()
                    })
                })
                .cloned(),
            _ => None,
        };
        let (mut row, mut effect_rebuild_required) = match export {
            ExportedItem::Function(export) => (
                export.resolved_call_effects(),
                export.call_effects.is_none() && export.effects_complete.is_none(),
            ),
            ExportedItem::Value(export) => (
                export.resolved_call_effects(),
                export.call_effects.is_none() && export.effects_complete.is_none(),
            ),
            _ => (
                reml_analysis_model::effect_row::CallableEffectRow::new(Vec::new(), true),
                false,
            ),
        };
        if effect_rebuild_required {
            if let ImportedDeclaration::Function(function) = &declaration {
                if function.effect.is_some() {
                    let declared = super::super::declared_effect_names(&function.effect);
                    let recovered =
                        reml_analysis_model::effect_row::CallableEffectRow::new(declared, true);
                    recovered.validate_projection(
                        (!row.effects.is_empty()).then_some(row.effects.as_slice()), None,
                    ).map_err(|reason| reml_contracts::trait_environment::TraitEnvironmentError::EffectRowMismatch {
                        item: format!("{module_path}.{name}"), reason,
                    })?;
                    row = recovered;
                    effect_rebuild_required = false;
                }
            }
        }
        let future_effects = match (export, &declaration) {
            (ExportedItem::Function(export), ImportedDeclaration::Function(function)) => {
                if let Some(contract) = &export.future_effects {
                    contract.validate(function.params.len()).map_err(|reason| {
                        reml_contracts::trait_environment::TraitEnvironmentError::EffectRowMismatch {
                            item: format!("{module_path}.{name}"), reason,
                        }
                    })?;
                }
                export.future_effects.clone()
            }
            _ => None,
        };
        Ok(Self {
            definition: semantic_definition_identity(&package_id, module_path, name),
            declaration,
            effects: row.effects,
            unresolved_effects: !row.complete,
            effect_rebuild_required,
            future_effects,
            returned_callable: match export {
                ExportedItem::Function(_) => {
                    artifact.returned_callables.as_ref().and_then(|contract| {
                        contract
                            .functions
                            .iter()
                            .find(|facts| facts.module_path == *module_path && facts.name == *name)
                            .cloned()
                    })
                }
                _ => None,
            },
            scoped_io,
            sync_ownership,
            names: names.into_iter().collect(),
            symbol,
            defaults,
            dictionaries,
            signature_traits,
            trait_parameter_defaults,
        })
    }
}

fn trait_method_signature<'a>(
    declaration: &'a TraitDecl,
    name: &str,
) -> Option<&'a FunctionSignature> {
    declaration.items.iter().find_map(|item| match &item.kind {
        TraitItemKind::Function { signature, .. } if signature.name.name == name => {
            Some(signature.as_ref())
        }
        _ => None,
    })
}

fn imported_trait_parameter_defaults(
    declaration: &TraitDecl,
    export: &TraitExport,
    artifact: &TraitEnvironmentArtifact,
    types: &PackageTypes,
) -> Result<Vec<ImportedTraitParameterDefault>, TraitArtifactExportError> {
    let mut defaults = Vec::new();
    for item in export
        .items
        .iter()
        .filter(|item| !item.parameter_defaults.is_empty())
    {
        let invalid_contract = || {
            TraitArtifactExportError::InvalidImportedContract(format!(
                "トレイトの既定式が公開署名と一致しません: {}",
                item.slot_id,
            ))
        };
        let signature =
            trait_method_signature(declaration, &item.name).ok_or_else(invalid_contract)?;
        for (&slot, default) in &item.parameter_defaults {
            // 引数の数と同じ位置は、メソッドの既定の本体を表す。
            let is_body = slot == signature.params.len();
            if !is_body
                && !signature
                    .params
                    .get(slot)
                    .is_some_and(|param| param.default.is_none())
                || default
                    .inputs
                    .iter()
                    .any(|&input| input >= signature.params.len())
            {
                return Err(invalid_contract());
            }
            let trait_name = &export.identity.declaration_name;
            let local_name = if is_body {
                super::super::trait_defaults::method_body_name(trait_name, &item.name)
            } else {
                super::super::trait_defaults::parameter_default_name(trait_name, &item.name, slot)
            };
            let code_name = default.function.code_name();
            let linked_name = format!("root.{}.{local_name}", export.identity.module_path);
            if code_name != local_name && code_name != linked_name {
                return Err(invalid_contract());
            }
            let symbol = package_code_symbol(&artifact.package, code_name);
            let mut function = ImportedItem::parse(
                &item.slot_id,
                &ExportedItem::Function(&default.function),
                artifact,
                BTreeSet::from([symbol.clone()]),
                types,
            )?;
            let ImportedDeclaration::Function(helper) = &mut function.declaration else {
                return Err(invalid_contract());
            };
            // 既定の本体は、引数の後で関連定数の値も受け取る。
            let constants = if is_body {
                export
                    .items
                    .iter()
                    .filter(|item| item.kind == "associated_const")
                    .count()
            } else {
                0
            };
            if helper.params.len() != default.inputs.len() + constants {
                return Err(invalid_contract());
            }
            helper.name.name = symbol;
            function.definition = semantic_definition_identity(
                &artifact.package.canonical_id(),
                &export.identity.module_path,
                code_name,
            );
            defaults.push(ImportedTraitParameterDefault {
                method: item.name.clone(),
                slot,
                inputs: default.inputs.clone(),
                is_body,
                function,
            });
        }
    }
    Ok(defaults)
}

fn parse_dictionaries(
    contracts: &[PackageDictionaryParameter],
    artifact: &TraitEnvironmentArtifact,
    owner: &str,
    arity: usize,
    stable_id: &str,
) -> Result<Vec<typed::DictParam>, TraitArtifactExportError> {
    let mut names = BTreeSet::new();
    let package = artifact.package.canonical_id();
    contracts
        .iter()
        .map(|contract| {
            // 戻り値だけに現れる型の辞書は、引数の次の位置を指す。
            if contract.param_index > arity || !names.insert(&contract.name) {
                return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                    "公開関数の辞書を割り当てられません: {stable_id} {}",
                    contract.name,
                )));
            }
            let impl_candidates = contract
                .implementation_tags
                .iter()
                .map(|(id, tag)| {
                    // 実装の識別子の中の数値型は、作った場所によって `Int` と `Int64` のどちらでも書かれる。
                    let canonical = |identity: &str| {
                        rewrite_type_identifiers(identity, |name| {
                            Some(impl_target_to_type_label(name))
                        })
                    };
                    let expected = canonical(id);
                    let impl_identity = artifact
                        .impls
                        .iter()
                        .find_map(|implementation| {
                            let prefix = format!("{package}::{}::", implementation.module_path);
                            let local = implementation.impl_identity.strip_prefix(&prefix)?;
                            let local = canonical(local);
                            ((implementation.module_path == owner && expected == local)
                                || expected == format!("root.{}::{local}", implementation.module_path))
                                .then(|| implementation.impl_identity.clone())
                        })
                        .unwrap_or_else(|| id.clone());
                    typed::DictImplCandidate {
                        impl_identity,
                        tag: *tag,
                        target_ty: String::new(),
                        explicit_arguments: Vec::new(),
                        methods: Vec::new(),
                        collect_error_audit: false,
                        external: None,
                    }
                })
                .collect();
            Ok(typed::DictParam {
                schema_version: 1,
                trait_package: contract
                    .trait_package
                    .clone()
                    .or_else(|| Some(package.clone())),
                trait_module: contract.trait_module.clone(),
                name: contract.name.clone(),
                trait_name: contract.trait_name.clone(),
                trait_arguments: contract.trait_arguments.clone(),
                target_ty: contract.target_ty.clone(),
                impl_candidates,
                param_index: contract.param_index,
                open: true,
            })
        })
        .collect()
}

fn imported_lowering(
    function: &Function,
    scheme: &Scheme,
    dict_params: &[typed::DictParam],
) -> Option<ConstrainedFunctionLowering> {
    let Type::Arrow {
        parameters, result, ..
    } = &scheme.ty
    else {
        return None;
    };
    if dict_params.is_empty() {
        return None;
    }
    Some(ConstrainedFunctionLowering {
        dict_params: dict_params.to_vec(),
        source_params: function
            .params
            .iter()
            .zip(parameters)
            .map(|(param, ty)| typed::TypedParam {
                name: param.pattern.render(),
                pattern: None,
                span: param.span,
                ty: ty.label(),
                annotation: param.type_annotation.as_ref().map(TypeAnnot::render),
            })
            .collect(),
        return_type: result.label(),
        forwarded_dict_params: Vec::new(),
        proof_impls: HashMap::new(),
        slots: Default::default(),
        alias_of: None,
        shadowed: false,
        implements: None,
        method: None,
        conditional: Default::default(),
    })
}

fn parse_function_signature(
    signature: &str,
    name: &str,
    stable_id: &str,
    type_syntax: TypeSyntaxVersion,
) -> Result<Function, TraitArtifactExportError> {
    let parsed = ParserDriver::parse_with_type_syntax(
        &artifact_source_paths(format!("{signature} = ()")),
        type_syntax,
    );
    let declaration = parsed
        .value
        .filter(|module| {
            parsed.diagnostics.is_empty()
                && module.header.is_none()
                && module.uses.is_empty()
                && module.decls.is_empty()
                && module.functions.len() == 1
                && module.exprs.is_empty()
                && module.functions[0].name.name == name
                && module.functions[0].qualified_name.is_none()
                && module.functions[0].params.iter().all(|param| {
                    param
                        .default
                        .as_ref()
                        .is_none_or(portable_dependency_default)
                })
        })
        .and_then(|mut module| module.functions.pop())
        .ok_or_else(|| {
            TraitArtifactExportError::InvalidImportedContract(format!(
                "invalid public function signature: {stable_id}"
            ))
        })?;
    Ok(declaration)
}

fn parse_value_declaration(
    export: &PackageValueExport,
    stable_id: &str,
) -> Result<ImportedDeclaration, TraitArtifactExportError> {
    let parameters = if export.type_parameters.is_empty() {
        String::new()
    } else {
        format!("<{}>", export.type_parameters.join(", "))
    };
    let signature = format!(
        "fn dependency_public_value{parameters}() -> {}",
        export.type_annotation
    );
    let function = parse_function_signature(
        &signature,
        "dependency_public_value",
        stable_id,
        export.type_syntax,
    )?;
    let annotation = function
        .ret_type
        .filter(|_| {
            function.params.is_empty()
                && function.where_clause.is_empty()
                && function
                    .generics
                    .iter()
                    .map(|param| &param.name)
                    .eq(&export.type_parameters)
        })
        .ok_or_else(|| {
            TraitArtifactExportError::InvalidImportedContract(format!(
                "invalid public value type: {stable_id}"
            ))
        })?;
    Ok(ImportedDeclaration::Value {
        annotation,
        parameters: export.type_parameters.clone(),
        comptime: export.comptime_value.clone(),
    })
}

fn insert_public_item(
    graph: &mut ModuleGraph,
    package_id: &str,
    module_path: &str,
    name: &str,
    definition_id: &str,
    kind: StaticItemKind,
) -> Result<(), TraitArtifactExportError> {
    let module = ModuleIdentity::new(package_id, module_path.split('.'));
    for len in 1..=module.segments.len() {
        let owner = ModuleIdentity::new(package_id, module.segments[..len].iter().cloned());
        if !graph.contains_module(&owner) {
            graph.insert_module(owner).map_err(invalid_module_graph)?;
        }
    }
    graph
        .insert_static_item(DefIdentity {
            module,
            local_name: name.to_owned(),
            stable_id: definition_id.to_owned(),
            kind,
        })
        .map_err(invalid_module_graph)
}

fn invalid_module_graph(error: ModuleResolutionError) -> TraitArtifactExportError {
    TraitArtifactExportError::InvalidImportedContract(format!("dependency module graph: {error:?}"))
}
