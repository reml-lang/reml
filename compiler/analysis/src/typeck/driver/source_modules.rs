//! Collects source module declarations, validates imports, and links MIR.
//!
//! Each stage passes its artifacts to the next without retaining mutable inference state.
use super::newtype_layouts::NewtypeLayouts;
use reml_contracts::trait_environment::package_default_code_name;
use super::package::{
    imported_traits_from_lock, resolved_package_context, PackageItemImports,
    SourceDependencyReexports,
};
use super::{
    collector_candidate_matches, normalize_entry_import_path, package_defaults,
    pattern_binding_name, register_associated_type_projections, register_builtin_marker_traits,
    register_function_decls, register_local_trait_declarations, register_module_functions,
    register_type_decls, register_use_imported_bindings, render_qualified_access,
    semantic_definition_identity, stdlib_surface, type_from_annotation,
    visit_expr, ConstrainedFunctionLowering, CurrentPackageContext, DefaultArgInfo,
    ImportedAllocationBinding, ReturnedCallableImports, ReturnedCallableSummary,
    SourceCallableContracts, SourceCollectorLinkage, SourceModuleInput, SourceModuleTypecheckError,
    SourcePackageContext, SourcePackageExports, SourceTypeImports, TypecheckDriver,
    TypecheckReport, TypecheckStatus,
};
use crate::parser::ast::{
    Decl, DeclKind, Ident, ImplItem, Module, ModulePath, RelativeHead, TypeDecl, TypeDeclBody, UseDecl,
    UseItem, UseTree, Visibility,
};
use crate::parser::path_syntax::PathSyntaxNode;
use crate::resolver::module_graph::{DefIdentity, ModuleGraph, ModuleIdentity, StaticItemKind};
use crate::semantics::{mir, typed};
use crate::typeck::env::{EditorTypeReference, EditorTypeReferences, SurfaceMetadata};
use crate::typeck::trait_artifact::{package_type_declarations, public_function_exports};
use crate::typeck::{
    Scheme, Type, TypeEnv, TypeVarGen, TypeVariable, TypecheckConfig, TypecheckViolation,
};
use reml_contracts::trait_environment::{
    merge_trait_environments, resolve_trait_artifact_graph, PackageItemAlias,
    PackageResolutionLock, PackageReturnedCallable, PackageTypeDeclaration, PackageValueExport,
    TraitEnvironmentArtifact, TypeSyntaxVersion, BUILTIN_DEFINITION_PACKAGE,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(in crate::typeck) mod editor;
pub(in crate::typeck) mod embedded;
pub(in crate::typeck) mod incremental_cache;
pub(in crate::typeck) mod nominal_types;
mod reexports;
use editor::{EditorImportQuery, EditorImportTarget, EditorLocalSymbols, LocalSymbolQuery};
use nominal_types::SourceTypeDeclarations;
pub(super) use reexports::builtin_definition;
use reexports::SourceReexports;
pub(in crate::typeck) mod traits;

#[derive(Clone, Copy)]
enum EditorSymbols<'a> {
    Local(&'a LocalSymbolQuery),
    Types(&'a [EditorTypeReferences]),
    WorkspaceLabels(&'a [LocalSymbolQuery]),
}

impl TypecheckDriver {
    pub fn inspect_local_symbols(
        module: &Module,
        spelling: &str,
        allow_type_errors: bool,
    ) -> Option<EditorLocalSymbols> {
        let query = LocalSymbolQuery::new(spelling);
        let report = Self::infer_module_with_source_imports(
            Some(module),
            &TypecheckConfig::default(),
            &[],
            SourceTypeImports {
                editor_type_references: Some(&query.types),
                editor_local_references: Some(&query.values),
                ..SourceTypeImports::default()
            },
        )
        .ok()?;
        (allow_type_errors || report.is_success()).then(|| query.symbols())
    }

    pub fn inspect_source_symbols(
        modules: &[SourceModuleInput<'_>],
        path_syntax: &[&[PathSyntaxNode]],
        dependency: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
        spelling: &str,
        allow_type_errors: bool,
    ) -> Option<EditorLocalSymbols> {
        let query = LocalSymbolQuery::new(spelling);
        Self::check_editor_source_symbols(
            modules,
            0,
            path_syntax,
            dependency,
            EditorSymbols::Local(&query),
            allow_type_errors,
        )
        .then(|| query.symbols())
    }

    pub fn inspect_source_type_references(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        path_syntax: &[&[PathSyntaxNode]],
        dependency: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
    ) -> Option<Vec<HashSet<EditorTypeReference>>> {
        let queries = (0..modules.len())
            .map(|_| EditorTypeReferences::default())
            .collect::<Vec<_>>();
        Self::check_editor_source_symbols(
            modules,
            entry_index,
            path_syntax,
            dependency,
            EditorSymbols::Types(&queries),
            false,
        )
        .then(|| {
            queries
                .into_iter()
                .map(|references| references.named.take())
                .collect()
        })
    }

    pub fn inspect_source_argument_labels(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        path_syntax: &[&[PathSyntaxNode]],
        dependency: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
        spelling: &str,
    ) -> Option<Vec<HashSet<super::super::env::EditorArgumentLabelReference>>> {
        let queries = (0..modules.len())
            .map(|_| LocalSymbolQuery::new(spelling))
            .collect::<Vec<_>>();
        Self::check_editor_source_symbols(
            modules,
            entry_index,
            path_syntax,
            dependency,
            EditorSymbols::WorkspaceLabels(&queries),
            false,
        )
        .then(|| {
            queries
                .into_iter()
                .map(|query| query.symbols().argument_labels)
                .collect()
        })
    }

    fn check_editor_source_symbols(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        path_syntax: &[&[PathSyntaxNode]],
        dependency: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
        symbols: EditorSymbols<'_>,
        allow_type_errors: bool,
    ) -> bool {
        let config = TypecheckConfig::default();
        if let Some((lock, artifacts)) = dependency {
            Self::infer_source_modules_with_lock_and_editor(
                modules,
                entry_index,
                &config,
                path_syntax,
                lock,
                artifacts,
                Vec::new(),
                Some(symbols),
            )
            .is_ok_and(|(report, _)| allow_type_errors || report.is_success())
        } else {
            Self::infer_source_modules_with_dependencies(
                modules,
                entry_index,
                &config,
                path_syntax,
                &mut [],
                Vec::new(),
                Some(symbols),
            )
            .is_ok_and(|(report, _)| allow_type_errors || report.is_success())
        }
    }

    pub fn inspect_standard_import(
        module: Option<&Module>,
        local_name: &str,
        query: EditorImportQuery<'_>,
    ) -> Option<editor::EditorImport> {
        let EditorImportQuery::Standard {
            definition,
            namespace,
            api_ids,
            type_names,
        } = query
        else {
            return None;
        };
        let type_references = super::super::env::EditorTypeReferences::default();
        let report = Self::infer_module_with_source_imports(
            module,
            &TypecheckConfig::default(),
            &[],
            SourceTypeImports {
                editor_type_references: Some(&type_references),
                ..SourceTypeImports::default()
            },
        )
        .ok()?;
        let target = EditorImportTarget::standard(definition, namespace, api_ids, type_names);
        let references = type_references.named.borrow();
        Some(target.inspect(&report, local_name, &references))
    }

    /// Collects declarations across a package's source modules, type checks them, and links them into one MIR module.
    ///
    /// The first pass collects only public signatures and verifiable function envelopes. The second pass
    /// checks bodies with all public declarations in view, independently of source file and reference order.
    pub fn infer_source_modules(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        config: &TypecheckConfig,
    ) -> Result<TypecheckReport, SourceModuleTypecheckError> {
        Self::infer_source_modules_with_path_syntax(modules, entry_index, config, &[])
    }

    /// 構文上のパス起点を保持して、ソースパッケージの公開名を解決する。
    pub fn infer_source_modules_with_path_syntax(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        config: &TypecheckConfig,
        path_syntax: &[&[PathSyntaxNode]],
    ) -> Result<TypecheckReport, SourceModuleTypecheckError> {
        Self::infer_source_modules_with_dependencies(
            modules,
            entry_index,
            config,
            path_syntax,
            &mut [],
            Vec::new(),
            None,
        )
        .map(|(report, _)| report)
    }

    /// Checks the current package's source set against the same verified lock in every module.
    pub fn infer_source_modules_with_lock(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        config: &TypecheckConfig,
        path_syntax: &[&[PathSyntaxNode]],
        lock: &PackageResolutionLock,
        available_artifacts: &[TraitEnvironmentArtifact],
    ) -> Result<TypecheckReport, Box<dyn std::error::Error>> {
        Self::infer_source_modules_with_lock_and_editor(
            modules,
            entry_index,
            config,
            path_syntax,
            lock,
            available_artifacts,
            Vec::new(),
            None,
        )
        .map(|(report, _)| report)
    }

    /// LSPの選択位置に対応する導入を、通常のソースセット検査で解決する。
    pub fn inspect_source_imports(
        modules: &[SourceModuleInput<'_>],
        path_syntax: &[&[PathSyntaxNode]],
        dependency: Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
        queries: Vec<(&str, EditorImportQuery<'_>)>,
    ) -> Result<BTreeMap<String, editor::EditorImport>, Box<dyn std::error::Error>> {
        let config = TypecheckConfig::default();
        let (_, selected) = if let Some((lock, artifacts)) = dependency {
            Self::infer_source_modules_with_lock_and_editor(
                modules,
                0,
                &config,
                path_syntax,
                lock,
                artifacts,
                queries,
                None,
            )?
        } else {
            Self::infer_source_modules_with_dependencies(
                modules,
                0,
                &config,
                path_syntax,
                &mut [],
                queries,
                None,
            )?
        };
        Ok(selected)
    }

    fn infer_source_modules_with_lock_and_editor(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        config: &TypecheckConfig,
        path_syntax: &[&[PathSyntaxNode]],
        lock: &PackageResolutionLock,
        available_artifacts: &[TraitEnvironmentArtifact],
        editor_queries: Vec<(&str, EditorImportQuery<'_>)>,
        editor_symbols: Option<EditorSymbols<'_>>,
    ) -> Result<(TypecheckReport, BTreeMap<String, editor::EditorImport>), Box<dyn std::error::Error>>
    {
        let dependencies = resolve_trait_artifact_graph(lock, available_artifacts)?;
        let snapshot = merge_trait_environments(&dependencies)?;
        let (traits, identities) = imported_traits_from_lock(lock, &dependencies)?;
        let package_id = lock.root.canonical_id();
        let mut package_imports = modules
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let items = PackageItemImports::resolve(
                    Some(source.module),
                    path_syntax.get(index).copied().unwrap_or_default(),
                    lock,
                    source.module_path,
                    &dependencies,
                )?;
                Ok::<_, crate::typeck::TraitArtifactExportError>(SourcePackageImports {
                    items,
                    environment: SourcePackageContext {
                        current: CurrentPackageContext {
                            package_id: &package_id,
                            module_path: source.module_path,
                            diagnose_dependency_overlaps: true,
                        },
                        snapshot: &snapshot,
                        traits: &traits,
                        identities: &identities,
                    },
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (mut report, selected) = Self::infer_source_modules_with_dependencies(
            modules,
            entry_index,
            config,
            path_syntax,
            &mut package_imports,
            editor_queries,
            editor_symbols,
        )?;
        report.resolved_package = Some(Box::new(resolved_package_context(
            lock,
            &snapshot,
            &dependencies,
        )));
        Ok((report, selected))
    }

    fn infer_source_modules_with_dependencies(
        modules: &[SourceModuleInput<'_>],
        entry_index: usize,
        config: &TypecheckConfig,
        path_syntax: &[&[PathSyntaxNode]],
        package_imports: &mut [SourcePackageImports<'_>],
        editor_queries: Vec<(&str, EditorImportQuery<'_>)>,
        editor_symbols: Option<EditorSymbols<'_>>,
    ) -> Result<(TypecheckReport, BTreeMap<String, editor::EditorImport>), SourceModuleTypecheckError>
    {
        if let Some(expanded) = embedded::ExpandedSources::new(
            modules,
            package_imports
                .iter()
                .any(|imports| imports.items.requires_embedded_modules()),
            package_imports
                .iter()
                .flat_map(|imports| imports.items.type_declarations()),
        ) {
            let mut result = Self::infer_source_modules_with_dependencies(
                &expanded.inputs(),
                entry_index,
                config,
                path_syntax,
                package_imports,
                editor_queries,
                editor_symbols,
            )?;
            embedded::derive_attribute::restore_spans(&mut result.0, &expanded.origins);
            return Ok(result);
        }
        let mut module_graph = validate_source_set(modules, entry_index)?;
        let original_entry = modules[entry_index];
        let mut foreign = SourceDependencyReexports::collect(
            &mut module_graph,
            package_imports.iter().map(|imports| &imports.items),
        )
        .map_err(|error| SourceModuleTypecheckError::DuplicateDefinition(error.to_string()))?;
        let reexports = SourceReexports::collect(modules, &module_graph, path_syntax);
        let projected = foreign
            .project_source_aliases(&mut module_graph, &reexports.items)
            .map_err(|error| SourceModuleTypecheckError::DuplicateDefinition(error.to_string()))?;
        for (index, (source, imported)) in
            modules.iter().zip(package_imports.iter_mut()).enumerate()
        {
            foreign.import_from_source(
                &module_graph,
                source.module,
                source.module_path,
                path_syntax.get(index).copied().unwrap_or_default(),
                &mut imported.items,
            );
        }
        let resolved = resolve_source_item_imports(modules, &module_graph, &reexports, path_syntax);
        let modules = modules
            .iter()
            .zip(&resolved)
            .map(|(source, (module, _))| SourceModuleInput {
                module_path: source.module_path,
                module: module.as_ref().unwrap_or(source.module),
                source: source.source,
            })
            .collect::<Vec<_>>();
        let modules = modules.as_slice();
        let initialization_order = source_initialization_order(modules, &reexports);
        let package = package_imports
            .first()
            .map(|imports| imports.environment.current.package_id);
        let types = SourceTypeDeclarations::collect(modules, &reexports, package_imports);
        let trait_names = traits::scopes(
            modules,
            &reexports,
            package,
            &types.definition_names,
            package_imports,
        );
        let schemes = collect_declaration_schemes(modules, &types, &trait_names, package_imports);
        let mut imports = collect_public_imports(
            modules,
            config,
            &schemes,
            &initialization_order,
            &reexports,
            &types,
            &trait_names,
            package_imports,
        )?;
        let editor_types =
            (!editor_queries.is_empty()).then(super::super::env::EditorTypeReferences::default);
        let mut checked = check_source_bodies(
            modules,
            config,
            &mut imports,
            &reexports,
            &types,
            &trait_names,
            package_imports,
            (entry_index, editor_types.as_ref(), editor_symbols),
        )?;
        for (report, (_, violations)) in checked.iter_mut().zip(&resolved) {
            report.violations.extend(violations.iter().cloned());
        }
        for (report, imports) in checked.iter_mut().zip(package_imports.iter()) {
            imports.items.link(report);
        }
        let implementations = checked
            .iter()
            .map(|report| report.source_implementations.clone())
            .collect::<Vec<_>>();
        for (index, violation) in traits::conflicts(modules, &implementations) {
            checked[index].violations.push(violation);
        }
        checked[entry_index]
            .violations
            .extend(reexports.violations.iter().cloned());
        let names = SourceLinkNames::collect(modules, &checked, entry_index, &reexports);
        let mut functions = modules
            .iter()
            .zip(&checked)
            .zip(&names.local_names)
            .flat_map(|((source, report), linked)| {
                report
                    .package_function_exports(source.module, source.module_path, source.source)
                    .into_iter()
                    .map(|mut function| {
                        function.linked_name = linked.get(&function.name).cloned();
                        function
                    })
            })
            .collect::<Vec<_>>();
        let returned_callables = modules
            .iter()
            .zip(&checked)
            .flat_map(|(source, report)| report.package_returned_callables(source.module_path))
            .collect();
        let function_aliases = public_item_aliases(
            &reexports,
            functions
                .iter()
                .map(|function| (function.module_path.as_str(), function.name.as_str())),
        );
        let mut values = modules
            .iter()
            .zip(&checked)
            .zip(&names.local_names)
            .flat_map(|((source, report), linked)| {
                report
                    .public_value_exports(source.module, source.module_path)
                    .into_iter()
                    .map(|mut value| {
                        value.linked_name = linked.get(&value.name).cloned();
                        value
                    })
            })
            .collect::<Vec<_>>();
        let value_aliases = public_item_aliases(
            &reexports,
            values
                .iter()
                .map(|value| (value.module_path.as_str(), value.name.as_str())),
        );
        let mut type_declarations = modules
            .iter()
            .zip(&checked)
            .flat_map(|(source, report)| {
                report.package_type_declarations(source.module, source.module_path)
            })
            .collect::<Vec<_>>();
        let mut type_aliases = public_item_aliases(
            &reexports,
            type_declarations
                .iter()
                .filter(|decl| decl.is_public)
                .map(|decl| (decl.module_path.as_str(), decl.name.as_str())),
        );
        // 内蔵モジュールの型は標準の型なので、組み込みの型と同じ形で再公開する。
        for alias in &mut type_aliases {
            if embedded::owns(&alias.definition_module_path) {
                alias.definition_package_id = Some(BUILTIN_DEFINITION_PACKAGE.to_owned());
            }
        }
        // 内蔵モジュールは、このパッケージの公開面に含めない。再公開した関数と値の写しだけを残す。
        let published = |aliases: &[PackageItemAlias], module: &str, name: &str| {
            !embedded::owns(module)
                || aliases.iter().any(|alias| {
                    alias.definition_module_path == module && alias.definition_name == name
                })
        };
        functions.retain(|item| published(&function_aliases, &item.module_path, &item.name));
        values.retain(|item| published(&value_aliases, &item.module_path, &item.name));
        type_declarations.retain(|item| !embedded::owns(&item.module_path));
        let trait_aliases = public_item_aliases(
            &reexports,
            modules.iter().flat_map(|source| {
                source
                    .module
                    .decls
                    .iter()
                    .filter_map(|decl| match &decl.kind {
                        DeclKind::Trait(trait_decl) if decl.visibility == Visibility::Public => {
                            Some((source.module_path, trait_decl.name.name.as_str()))
                        }
                        _ => None,
                    })
            }),
        );
        let trait_modules = modules
            .iter()
            .zip(&checked)
            .map(|(source, report)| trait_artifact_module(source, report))
            .collect();
        let linked = modules
            .iter()
            .zip(&names.local_names)
            .map(|(source, locals)| {
                let visible = visible_linked_names(source, &names);
                let aliases = source_callable_import_aliases(source.module, &visible);
                visible
                    .into_iter()
                    .chain(aliases)
                    .chain(locals.clone())
                    .collect()
            })
            .collect::<Vec<_>>();
        let (borrowed_io, scoped_io_borrows) = {
            let typed = checked
                .iter()
                .map(|report| &report.typed_module)
                .collect::<Vec<_>>();
            let imports = package_imports
                .iter()
                .map(|imports| imports.items.scoped_io_imports())
                .collect::<Vec<_>>();
            let paths = config.publishes_package.then(|| {
                modules
                    .iter()
                    .map(|source| source.module_path)
                    .collect::<Vec<_>>()
            });
            super::scoped_io::check(&typed, &linked, &imports, paths.as_deref())
        };
        for (module, diagnostic) in borrowed_io {
            checked[module].violations.push(diagnostic);
        }
        let (ownership, sync_ownership) = {
            let paths = config.publishes_package.then(|| {
                modules
                    .iter()
                    .map(|source| source.module_path)
                    .collect::<Vec<_>>()
            });
            let modules = checked
                .iter()
                .enumerate()
                .filter_map(|(index, report)| {
                    Some((
                        index,
                        &report.typed_module,
                        report.source_ownership.as_ref()?,
                    ))
                })
                .collect::<Vec<_>>();
            super::cursor_ownership::check_modules(&modules, &linked, paths.as_deref())
        };
        for (module, diagnostic) in ownership {
            checked[module].violations.push(diagnostic);
        }
        for report in &mut checked {
            report.source_ownership = None;
        }
        let newtype_layouts = link_source_reports(modules, &mut checked, &names);
        let selected = editor_queries
            .into_iter()
            .filter_map(|(local_name, query)| {
                let target = match query {
                    EditorImportQuery::LocalName(name) => package_imports
                        .get(entry_index)
                        .and_then(|imports| imports.items.editor_import(name))
                        .or_else(|| {
                            editor::resolve_source_editor_import(
                                original_entry.module,
                                original_entry.module_path,
                                path_syntax.get(entry_index).copied().unwrap_or_default(),
                                &module_graph,
                                &reexports,
                                &names,
                                package,
                                name,
                            )
                        })?,
                    EditorImportQuery::Standard {
                        definition,
                        namespace,
                        api_ids,
                        type_names,
                    } => EditorImportTarget::standard(definition, namespace, api_ids, type_names),
                };
                let references = editor_types.as_ref()?.named.borrow();
                Some((
                    local_name.to_owned(),
                    target.inspect(&checked[entry_index], local_name, &references),
                ))
            })
            .collect();
        let mut report = merge_source_reports(modules, checked, entry_index, &initialization_order);
        report.sync_ownership = sync_ownership;
        if !newtype_layouts.is_empty() {
            super::apply_newtype_map_to_mir(&mut report.mir, &newtype_layouts);
            report.mir.refresh_allocation_artifact_contracts();
            report.qualified_call_table = report.mir.qualified_calls.clone();
        }
        report
            .dependency_reexports
            .functions
            .extend(projected.functions);
        report.dependency_reexports.values.extend(projected.values);
        report.dependency_reexports.types.extend(projected.types);
        report.dependency_reexports.traits.extend(projected.traits);
        reexports.append_builtin_exports(&mut report.dependency_reexports);
        report.source_set_exports = Some(SourcePackageExports {
            functions,
            returned_callables,
            scoped_io_borrows,
            function_aliases,
            values,
            value_aliases,
            type_declarations,
            type_aliases,
            trait_aliases,
            trait_modules,
        });
        super::module_initialization::reject_cycles(
            &mut report,
            Some(&format!("root.{}", modules[entry_index].module_path)),
        );
        Ok((report, selected))
    }
}

pub(in crate::typeck) fn single_source_builtin_reexports(
    module: &Module,
    module_path: &str,
) -> super::PackageReexports {
    let sources = [SourceModuleInput {
        module_path,
        module,
        source: None,
    }];
    let mut result = super::PackageReexports::default();
    SourceReexports::collect(&sources, &ModuleGraph::new(), &[])
        .append_builtin_exports(&mut result);
    result
}

fn trait_artifact_module(
    source: &SourceModuleInput<'_>,
    report: &TypecheckReport,
) -> crate::typeck::trait_artifact::TraitArtifactModule {
    let implementations = &report.source_implementations;
    let symbols = implementations
        .methods
        .values()
        .flat_map(|heads| heads.values().flatten())
        .map(|method| {
            (
                (method.impl_id.clone(), method.method_name.clone()),
                method.function_name.clone(),
            )
        })
        .collect();
    crate::typeck::trait_artifact::TraitArtifactModule::new(
        source.module_path,
        source.module,
        &report.typed_module,
        report.trait_export_names.clone(),
        report.type_export_names.clone(),
        implementations.aliases.clone(),
        symbols,
        &report.package_array_lengths(),
        &report.shadowed_primitive_types,
    )
    .with_source(source.source)
}

fn public_item_aliases<'a>(
    reexports: &SourceReexports,
    definitions: impl Iterator<Item = (&'a str, &'a str)>,
) -> Vec<PackageItemAlias> {
    let definitions = definitions
        .map(|(module, name)| (format!("{module}.{name}"), (module, name)))
        .collect::<HashMap<_, _>>();
    reexports
        .items
        .iter()
        .filter_map(|(alias, definition)| {
            let &(target_module, target_name) = definitions.get(definition)?;
            let (module_path, name) = alias.rsplit_once('.')?;
            Some(PackageItemAlias {
                module_path: module_path.to_owned(),
                name: name.to_owned(),
                definition_module_path: target_module.to_owned(),
                definition_name: target_name.to_owned(),
                definition_package_id: None,
            })
        })
        .collect()
}

impl TypecheckReport {
    pub(in crate::typeck) fn package_scoped_io_borrows(
        &self,
        module_path: &str,
    ) -> Vec<reml_contracts::trait_environment::PackageScopedIoFunction> {
        self.scoped_io_borrows
            .iter()
            .cloned()
            .map(|mut function| {
                function.module_path = module_path.trim_start_matches("::").to_owned();
                function
            })
            .collect()
    }

    pub(in crate::typeck) fn package_returned_callables(
        &self,
        module_path: &str,
    ) -> Vec<PackageReturnedCallable> {
        self.typed_module
            .functions
            .iter()
            .filter_map(|function| {
                if !function.is_public || function.name == "main" {
                    return None;
                }
                let summary = self
                    .returned_callable_summaries
                    .get(&function.definition.def_id)?;
                Some(PackageReturnedCallable {
                    module_path: module_path.trim_start_matches("::").to_owned(),
                    name: function.name.clone(),
                    effects: summary.effects.clone(),
                    effects_complete: !summary.unresolved,
                    allocation: summary.allocation,
                    expect_callees: summary.expect_callees.clone(),
                    latent_run_effects: summary.latent_run_effects.clone(),
                    generalizable: self.generalizable_results.contains(&function.definition),
                })
            })
            .collect()
    }

    /// 定義元の型を使って、発行する関数の署名を生成する。
    pub fn package_function_exports(
        &self,
        module: &Module,
        module_path: &str,
        source: Option<&str>,
    ) -> Vec<super::PackageFunctionExport> {
        public_function_exports(
            module,
            &self.typed_module,
            module_path,
            source,
            &self.type_export_names,
            &self.package_array_lengths(),
        )
    }

    /// 型宣言を、検査時に解決した型名で発行する。
    pub fn package_type_declarations(
        &self,
        module: &Module,
        module_path: &str,
    ) -> Vec<PackageTypeDeclaration> {
        package_type_declarations(
            module,
            module_path,
            &self.type_export_names,
            &self.package_array_lengths(),
        )
    }

    pub(in crate::typeck) fn package_array_lengths(&self) -> HashMap<String, i64> {
        self.source_comptime_values
            .iter()
            .filter_map(|(name, value)| Some((name.clone(), super::evaluated_length(value)?)))
            .chain(
                self.typed_module
                    .comptime_projection_lengths
                    .iter()
                    .map(|(key, length)| (key.clone(), *length)),
            )
            .collect()
    }

    /// 初期化式をコピーせず、検査済みの公開値の型と実行時の名前を返す。
    pub fn public_value_exports(
        &self,
        module: &Module,
        module_path: &str,
    ) -> Vec<PackageValueExport> {
        let source = SourceModuleInput {
            module,
            module_path,
            source: None,
        };
        let declared_types = module
            .decls
            .iter()
            .filter_map(source_type_decl_name)
            .map(str::to_owned)
            .collect();
        public_value_declarations(&source)
            .filter_map(|(name, _)| {
                let mut scheme = self.source_value_schemes.get(&name)?.clone();
                qualify_source_scheme(&mut scheme, module_path, &declared_types);
                let type_parameters = (0..scheme.quantifiers.len())
                    .map(|index| format!("__ValueType{index}"))
                    .collect::<Vec<_>>();
                let variables = scheme
                    .quantifiers
                    .iter()
                    .copied()
                    .zip(type_parameters.iter().map(String::as_str))
                    .collect();
                let effects_complete =
                    matches!(scheme.ty, Type::Arrow { .. } | Type::Forall { .. })
                        .then_some(!scheme.unresolved_effects);
                let call_effects = effects_complete.map(|complete| {
                    reml_analysis_model::effect_row::CallableEffectRow::new(
                        scheme.call_effects().cloned().collect(),
                        complete,
                    )
                });
                Some(PackageValueExport {
                    module_path: module_path.to_owned(),
                    comptime_value: self
                        .source_comptime_values
                        .get(&name)
                        .and_then(|value| super::comptime::encode_package_value(value)),
                    name,
                    type_annotation: package_value_type_annotation(&scheme.ty, &variables),
                    type_syntax: TypeSyntaxVersion::Grouped,
                    type_parameters,
                    linked_name: None,
                    effects: scheme.effects.into_iter().collect(),
                    effects_complete,
                    call_effects,
                })
            })
            .collect()
    }
}

fn package_value_type_annotation(ty: &Type, variables: &HashMap<TypeVariable, &str>) -> String {
    package_value_type_annotation_in(ty, variables, 0)
}

fn package_value_type_annotation_in(
    ty: &Type,
    variables: &HashMap<TypeVariable, &str>,
    nesting: usize,
) -> String {
    let annotate = |ty: &Type| package_value_type_annotation_in(ty, variables, nesting);
    let list = |types: &[Type]| types.iter().map(annotate).collect::<Vec<_>>().join(", ");
    match ty {
        Type::Var(variable) => variables
            .get(variable)
            .map_or_else(|| variable.to_string(), |name| (*name).to_owned()),
        Type::Builtin(builtin) => builtin.to_string(),
        Type::Bound { depth, index } => format!("T_quant_{}_{index}", nesting - depth - 1),
        Type::Forall { arity, body } => {
            let Type::Arrow {
                parameters, result, requires_unsafe, ..
            } = body.as_ref()
            else {
                unreachable!("量化は関数型を囲む");
            };
            let generics = (0..*arity)
                .map(|index| format!("T_quant_{nesting}_{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            let inner = |ty: &Type| package_value_type_annotation_in(ty, variables, nesting + 1);
            let parameters = parameters.iter().map(inner).collect::<Vec<_>>().join(", ");
            let safety = if *requires_unsafe { "unsafe " } else { "" };
            format!("{safety}fn<{generics}>({parameters}) -> {}", inner(result))
        }
        Type::Arrow {
            parameters, result, requires_unsafe, ..
        } => {
            let safety = if *requires_unsafe { "unsafe fn" } else { "" };
            format!("{safety}({}) -> {}", list(parameters), annotate(result))
        }
        Type::App {
            constructor,
            arguments,
        } if constructor == "Tuple" => {
            let suffix = if arguments.len() == 1 { "," } else { "" };
            format!("({}{suffix})", list(arguments))
        }
        Type::App {
            constructor,
            arguments,
        } if arguments.is_empty() => constructor.to_string(),
        Type::App {
            constructor,
            arguments,
        } => format!("{constructor}<{}>", list(arguments)),
        Type::ExecutionGraph(graph) => format!(
            "ExecutionGraph<{}, {}>",
            annotate(&graph.input),
            annotate(&graph.output)
        ),
        Type::Future { output, .. } => format!("Future<{}>", annotate(output)),
        Type::PlanBuilder(builder) => format!("PlanBuilder<{}>", annotate(&builder.input)),
        Type::Record { fields } => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(name, ty)| format!("{name}: {}", annotate(ty)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Type::FixedArray { element, length } => format!("[{}; {length}]", annotate(element)),
        Type::Slice { element } => format!("[{}]", annotate(element)),
        Type::Ref { target, mutable } => {
            let qualifier = if *mutable { "write " } else { "" };
            format!("&{qualifier}{}", annotate(target))
        }
    }
}

struct SourcePackageImports<'a> {
    environment: SourcePackageContext<'a>,
    items: PackageItemImports,
}

fn resolve_source_item_imports(
    modules: &[SourceModuleInput<'_>],
    graph: &ModuleGraph,
    reexports: &SourceReexports,
    path_syntax: &[&[PathSyntaxNode]],
) -> Vec<(Option<Module>, Vec<TypecheckViolation>)> {
    let source_paths = modules
        .iter()
        .map(|source| source.module_path)
        .collect::<HashSet<_>>();
    let public_items = graph
        .static_items()
        .map(|item| format!("{}.{}", item.module.segments.join("."), item.local_name))
        .collect::<HashSet<_>>();
    let excluded = source_cfg_exclusions(modules);
    modules
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let dependency_imports = crate::parser::path_syntax::dependency_use_declarations(
                source.module,
                path_syntax.get(index).copied().unwrap_or_default(),
            )
            .map(|(declaration, _)| declaration.span.start)
            .collect::<HashSet<_>>();
            let mut uses = Vec::new();
            let mut violations = Vec::new();
            let mut changed = false;
            for declaration in &source.module.uses {
                if dependency_imports.contains(&declaration.span.start) {
                    uses.push(declaration.clone());
                    continue;
                }
                let mut group = Vec::new();
                let grouped_source_items = match &declaration.tree {
                    UseTree::Brace { path, items } => {
                        resolve_source_module_path(source.module_path, path).is_some()
                            && expand_source_use_group(declaration, path, items, &mut group)
                            && !group.is_empty()
                    }
                    _ => false,
                };
                if grouped_source_items {
                    changed = true;
                } else {
                    group.clear();
                    group.push(declaration.clone());
                }
                for mut declaration in group {
                    if let UseTree::Path { path, alias } = &declaration.tree {
                        if let Some(tree) = resolve_source_item_path(
                            source.module_path,
                            path,
                            alias,
                            &source_paths,
                            &public_items,
                            reexports,
                        ) {
                            changed = true;
                            declaration.tree = tree;
                        } else if let Some(target) =
                            resolve_source_module_path(source.module_path, path)
                        {
                            let is_namespace = source_paths.iter().any(|path| {
                                path.strip_prefix(&target).is_some_and(|suffix| {
                                    suffix.is_empty() || suffix.starts_with('.')
                                })
                            });
                            if !is_namespace {
                                let candidates = excluded.iter().filter(|item| {
                                    item.qualified_name.as_deref() == Some(target.as_str())
                                });
                                if let Some(violation) = TypecheckViolation::cfg_excluded_reference(
                                    declaration.span,
                                    &target,
                                    candidates,
                                ) {
                                    violations.push(violation);
                                    changed = true;
                                    continue;
                                }
                                if grouped_source_items {
                                    violations.push(TypecheckViolation::module_item_unresolved(
                                        declaration.span,
                                        &target,
                                    ));
                                }
                            }
                        }
                    }
                    uses.push(declaration);
                }
            }
            let module = changed.then(|| Module {
                uses,
                ..source.module.clone()
            });
            (module, violations)
        })
        .collect()
}

fn resolve_source_item_path(
    current: &str,
    path: &ModulePath,
    alias: &Option<Ident>,
    source_paths: &HashSet<&str>,
    public_items: &HashSet<String>,
    reexports: &SourceReexports,
) -> Option<UseTree> {
    let qualified = resolve_source_module_path(current, path)?;
    if source_paths.contains(qualified.as_str())
        || !(public_items.contains(&qualified)
            || reexports.items.contains_key(&qualified)
            || reexports.builtin_items.contains_key(&qualified))
    {
        return None;
    }
    let mut parent = path.clone();
    let segments = match &mut parent {
        ModulePath::Root { segments } | ModulePath::Relative { segments, .. } => segments,
    };
    let item = segments.pop()?;
    Some(UseTree::Item {
        path: parent,
        item,
        alias: alias.clone(),
    })
}

fn expand_source_use_group(
    declaration: &UseDecl,
    parent: &ModulePath,
    items: &[UseItem],
    output: &mut Vec<UseDecl>,
) -> bool {
    for item in items {
        let Some(name) = item.name.as_ref().filter(|_| !item.glob) else {
            return false;
        };
        let mut path = parent.clone();
        match &mut path {
            ModulePath::Root { segments } | ModulePath::Relative { segments, .. } => {
                segments.push(name.clone());
            }
        }
        if item.nested.is_empty() {
            output.push(UseDecl {
                is_pub: declaration.is_pub,
                span: item.span,
                tree: UseTree::Path {
                    path,
                    alias: item.alias.clone(),
                },
            });
        } else if !expand_source_use_group(declaration, &path, &item.nested, output) {
            return false;
        }
    }
    true
}

fn validate_source_set(
    modules: &[SourceModuleInput<'_>],
    entry_index: usize,
) -> Result<ModuleGraph, SourceModuleTypecheckError> {
    if modules.is_empty() {
        return Err(SourceModuleTypecheckError::Empty);
    }
    if entry_index >= modules.len() {
        return Err(SourceModuleTypecheckError::EntryOutOfBounds);
    }

    let mut module_ids = BTreeSet::new();
    let mut module_graph = ModuleGraph::new();
    for source in modules {
        if !module_ids.insert(source.module_path.to_string()) {
            return Err(SourceModuleTypecheckError::DuplicateModule(
                source.module_path.to_string(),
            ));
        }
        let identity = ModuleIdentity::new(
            "workspace",
            source
                .module_path
                .split('.')
                .filter(|segment| !segment.is_empty()),
        );
        module_graph
            .insert_module(identity)
            .map_err(|_| SourceModuleTypecheckError::DuplicateModule(source.module_path.into()))?;
    }
    for source in modules {
        let identity = ModuleIdentity::new(
            "workspace",
            source
                .module_path
                .split('.')
                .filter(|segment| !segment.is_empty()),
        );
        for function in source
            .module
            .functions
            .iter()
            .filter(|function| function.visibility == Visibility::Public)
        {
            let stable_id = format!("workspace::{}::{}", source.module_path, function.name.name);
            module_graph
                .insert_static_item(DefIdentity {
                    module: identity.clone(),
                    local_name: function.name.name.clone(),
                    stable_id,
                    kind: StaticItemKind::Function,
                })
                .map_err(|_| {
                    SourceModuleTypecheckError::DuplicateDefinition(format!(
                        "{}.{}",
                        source.module_path, function.name.name
                    ))
                })?;
        }
        for item in source.module.decls.iter().flat_map(public_extern_items) {
            let name = &item.signature.name.name;
            module_graph
                .insert_static_item(DefIdentity {
                    module: identity.clone(),
                    local_name: name.clone(),
                    stable_id: format!("workspace::{}::{name}", source.module_path),
                    kind: StaticItemKind::Function,
                })
                .map_err(|_| {
                    SourceModuleTypecheckError::DuplicateDefinition(format!(
                        "{}.{name}",
                        source.module_path
                    ))
                })?;
        }
        for decl in source
            .module
            .decls
            .iter()
            .filter(|decl| decl.visibility == Visibility::Public)
        {
            let item = match &decl.kind {
                DeclKind::Type { decl } => Some((&decl.name.name, StaticItemKind::Type)),
                DeclKind::Struct(decl) => Some((&decl.name.name, StaticItemKind::Type)),
                DeclKind::Enum(decl) => Some((&decl.name.name, StaticItemKind::Type)),
                DeclKind::Trait(decl) => Some((&decl.name.name, StaticItemKind::Trait)),
                DeclKind::Const { name, .. } => Some((&name.name, StaticItemKind::Const)),
                DeclKind::Let { pattern, .. } => match &pattern.kind {
                    crate::parser::ast::PatternKind::Var(name) => {
                        Some((&name.name, StaticItemKind::Const))
                    }
                    _ => None,
                },
                DeclKind::Effect(decl) => Some((&decl.name.name, StaticItemKind::Effect)),
                _ => None,
            };
            let Some((name, kind)) = item else {
                continue;
            };
            module_graph
                .insert_static_item(DefIdentity {
                    module: identity.clone(),
                    local_name: name.clone(),
                    stable_id: format!("workspace::{}::{name}", source.module_path),
                    kind,
                })
                .map_err(|_| {
                    SourceModuleTypecheckError::DuplicateDefinition(format!(
                        "{}.{}",
                        source.module_path, name
                    ))
                })?;
        }
    }
    Ok(module_graph)
}

fn public_extern_items(decl: &Decl) -> impl Iterator<Item = &crate::parser::ast::ExternItem> {
    let items = match &decl.kind {
        DeclKind::Extern { functions, .. } => functions.as_slice(),
        _ => &[],
    };
    items.iter().filter(|item| {
        item.visibility == Visibility::Public || decl.visibility == Visibility::Public
    })
}

#[derive(Default)]
struct SourceDeclarationSchemes {
    functions: Vec<HashMap<String, Scheme>>,
    externs: HashMap<String, (Scheme, SurfaceMetadata)>,
}

fn collect_declaration_schemes(
    modules: &[SourceModuleInput<'_>],
    types: &SourceTypeDeclarations,
    trait_names: &[traits::SourceTraitNames],
    package_imports: &[SourcePackageImports<'_>],
) -> SourceDeclarationSchemes {
    let stdlib_traits = stdlib_surface::types::stdlib_trait_declarations_ref();
    let mut externs = HashMap::new();
    let functions = modules
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let mut env = stdlib_surface::types::prelude_type_env();
            types.register(&mut env, None);
            register_type_decls(&source.module.decls, &mut env);
            env.import_type_reexports(&types.visible[index]);
            if let Some(imports) = package_imports.get(index) {
                imports.items.register_provider_type_declarations(&mut env);
                imports.items.register_types(&mut env);
            }
            let package = package_imports
                .get(index)
                .map(|imports| imports.environment);
            let source_traits = &trait_names[index];
            let mut package_traits = stdlib_traits
                .iter()
                .chain(package.into_iter().flat_map(|package| package.traits))
                .chain(&source_traits.declarations)
                .cloned()
                .collect::<Vec<_>>();
            let mut dependency_traits = HashMap::new();
            if let Some(imports) = package_imports.get(index) {
                imports
                    .items
                    .extend_traits(&mut package_traits, &mut dependency_traits);
            }
            for declaration in &package_traits {
                env.insert_trait_arity(declaration.name.name.clone(), declaration.generics.len());
            }
            for (name, identity) in package
                .into_iter()
                .flat_map(|package| package.identities)
                .chain(&dependency_traits)
                .chain(&source_traits.identities)
            {
                env.insert_trait_identity(name.clone(), identity.clone());
            }
            for (name, arity) in &source_traits.bound_arities {
                env.insert_trait_arity(name.clone(), *arity);
            }
            register_local_trait_declarations(
                source.module,
                &mut env,
                package.map(|package| package.current.package_id),
                source.module_path,
            );
            register_associated_type_projections(
                &source.module.decls,
                &package_traits,
                package.map(|package| package.snapshot),
                &mut env,
            );
            register_builtin_marker_traits(&mut env);
            let mut var_gen = TypeVarGen::default();
            let mut declaration_violations = Vec::new();
            register_module_functions(
                &source.module.functions,
                &mut env,
                &mut var_gen,
                &mut declaration_violations,
                Some(("workspace", source.module_path)),
            );
            let defaults = source
                .module
                .functions
                .iter()
                .flat_map(package_defaults::signatures)
                .chain(super::trait_defaults::parameter_default_functions(
                    source.module,
                    false,
                ))
                .chain(super::trait_defaults::private_body_functions(source.module))
                .chain(super::expression::variants::default_functions(source.module, true))
                .collect::<Vec<_>>();
            register_module_functions(
                &defaults,
                &mut env,
                &mut var_gen,
                &mut declaration_violations,
                Some(("workspace", source.module_path)),
            );
            let type_names = source_signature_type_names(source);
            let schemes = source
                .module
                .functions
                .iter()
                .chain(&defaults)
                .filter_map(|function| {
                    env.lookup(&function.binding_key())
                        .or_else(|| env.lookup(&function.name.name))
                        .map(|binding| {
                            let mut scheme = binding.scheme.clone();
                            qualify_source_scheme(&mut scheme, source.module_path, &type_names);
                            (function.name.name.clone(), scheme)
                        })
                })
                .collect::<HashMap<_, _>>();
            register_use_imported_bindings(source.module, &mut env, &mut declaration_violations);
            for declaration in &source.module.decls {
                let mut items = public_extern_items(declaration).peekable();
                if items.peek().is_none() {
                    continue;
                }
                register_function_decls(
                    std::slice::from_ref(declaration),
                    &mut env,
                    &mut var_gen,
                    &mut declaration_violations,
                );
                for item in items {
                    let name = item.signature.binding_key();
                    let Some((binding, surface)) =
                        env.lookup(&name).zip(env.lookup_surface_metadata(&name))
                    else {
                        continue;
                    };
                    let mut scheme = binding.scheme.clone();
                    qualify_source_scheme(&mut scheme, source.module_path, &type_names);
                    let qualified = format!("{}.{name}", source.module_path);
                    let mut surface = surface.clone();
                    surface.canonical_name = Some(qualified.clone());
                    externs.insert(qualified, (scheme, surface));
                }
            }
            schemes
        })
        .collect();
    SourceDeclarationSchemes { functions, externs }
}

fn public_value_declarations<'a>(
    source: &SourceModuleInput<'a>,
) -> impl Iterator<Item = (String, Option<&'a crate::parser::ast::TypeAnnot>)> + 'a {
    source
        .module
        .decls
        .iter()
        .filter(|decl| decl.visibility == Visibility::Public)
        .filter_map(|decl| match &decl.kind {
            DeclKind::Let {
                pattern,
                type_annotation,
                ..
            } => pattern_binding_name(pattern).map(|name| (name, type_annotation.as_ref())),
            DeclKind::Const {
                name,
                type_annotation,
                ..
            } => Some((name.name.clone(), Some(type_annotation))),
            _ => None,
        })
}

fn qualified_value_scheme(source: &SourceModuleInput<'_>, scheme: &mut Scheme) {
    qualify_source_scheme(
        scheme,
        source.module_path,
        &source_signature_type_names(source),
    );
}

fn source_signature_type_names(source: &SourceModuleInput<'_>) -> HashSet<String> {
    source
        .module
        .decls
        .iter()
        .filter(|decl| {
            // 公開エイリアスを展開しても、非公開の列挙型の同一性を維持する。
            decl.visibility == Visibility::Public
                || matches!(
                    &decl.kind,
                    DeclKind::Enum(_)
                        | DeclKind::Type {
                            decl: TypeDecl {
                                body: Some(TypeDeclBody::Sum { .. }),
                                ..
                            },
                        }
                )
        })
        .filter_map(source_type_decl_name)
        .map(str::to_owned)
        .collect()
}

struct SourceProjectImports {
    allocation: Vec<ImportedAllocationBinding>,
    extern_signatures: HashMap<String, (Scheme, SurfaceMetadata)>,
    values: HashMap<String, Scheme>,
    comptime_values: HashMap<String, std::sync::Arc<typed::TypedExpr>>,
    pattern_constants: HashMap<String, std::sync::Arc<typed::TypedExpr>>,
    array_lengths: HashMap<String, i64>,
    function_defaults: HashMap<String, DefaultArgInfo>,
    default_signatures: HashMap<String, Scheme>,
    trait_implementations: Vec<traits::SourceImplementations>,
    collector_candidates: Vec<typed::DictImplCandidate>,
    collector_functions: HashMap<String, ConstrainedFunctionLowering>,
    callables: SourceCallableFacts,
    /// Reports already decoded from the incremental cache during `collect_public_imports`,
    /// keyed by `body_key` to avoid double disk reads and JSON deserialization.
    cached_reports: HashMap<String, (String, TypecheckReport)>,
    /// 内蔵モジュールの検査結果。
    embedded_reports: HashMap<usize, TypecheckReport>,
}

#[derive(Default)]
struct SourceCallableFacts {
    definitions: HashMap<String, reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
    returned: ReturnedCallableImports,
    generalizable_results: Vec<reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
    must_use: HashMap<String, String>,
}

impl SourceCallableFacts {
    fn visible_must_use(&self, source: &SourceModuleInput<'_>) -> HashMap<String, String> {
        let mut names = visible_source_names(source, self.must_use.iter());
        names.extend(source_callable_import_aliases(source.module, &names));
        names
    }
}

fn collect_public_imports(
    modules: &[SourceModuleInput<'_>],
    config: &TypecheckConfig,
    declaration_schemes: &SourceDeclarationSchemes,
    initialization_order: &[usize],
    reexports: &SourceReexports,
    types: &SourceTypeDeclarations,
    trait_names: &[traits::SourceTraitNames],
    package_imports: &[SourcePackageImports<'_>],
) -> Result<SourceProjectImports, SourceModuleTypecheckError> {
    let mut signatures = HashMap::new();
    let mut values = HashMap::new();
    let mut comptime_values = HashMap::new();
    let mut pattern_constants = HashMap::new();
    let mut array_lengths = HashMap::new();
    let mut function_defaults = HashMap::new();
    let mut default_signatures = HashMap::new();
    let mut callables = SourceCallableFacts::default();
    for (index, (source, schemes)) in modules.iter().zip(&declaration_schemes.functions).enumerate() {
        for helper in super::trait_defaults::parameter_default_functions(source.module, true)
            .into_iter()
            .chain(super::trait_defaults::private_body_functions(source.module))
            .chain(super::expression::variants::default_functions(source.module, true))
        {
            if let Some(scheme) = schemes.get(&helper.name.name) {
                default_signatures.insert(
                    format!("root.{}.{}", source.module_path, helper.name.name),
                    scheme.clone(),
                );
            }
        }
        for function in source
            .module
            .functions
            .iter()
            .filter(|function| function.visibility == Visibility::Public)
        {
            let owner = source.module_path;
            let name = format!("{owner}.{}", function.name.name);
            if super::has_attribute(&function.attrs, "must_use") {
                callables.must_use.insert(name.clone(), name.clone());
            }
            if schemes.get(&function.name.name).is_some_and(|scheme| {
                matches!(&scheme.ty, Type::Arrow { result, .. } if matches!(
                    result.as_ref(), Type::Arrow { .. } | Type::Forall { .. }
                ))
            }) {
                let package = package_imports.get(index).map_or("workspace", |imports| {
                    imports.environment.current.package_id
                });
                let definition = semantic_definition_identity(package, owner, &function.name.name);
                callables
                    .definitions
                    .insert(name.clone(), definition.clone());
                callables.returned.insert(
                    definition.def_id.clone(),
                    (definition, ReturnedCallableSummary::initial()),
                );
            }
            function_defaults.insert(name, package_defaults::arguments(function, Some(owner)));
            for helper in package_defaults::signatures(function) {
                if let Some(scheme) = schemes.get(&helper.name.name) {
                    default_signatures
                        .insert(format!("root.{owner}.{}", helper.name.name), scheme.clone());
                }
            }
        }
        for (name, info) in inherent_arguments(source) {
            function_defaults.insert(name, info);
        }
        signatures.extend(
            source
                .module
                .functions
                .iter()
                .filter(|f| f.visibility == Visibility::Public)
                .filter_map(|f| {
                    schemes.get(&f.name.name).map(|scheme| {
                        (
                            format!("{}.{}", source.module_path, f.name.name),
                            scheme.clone(),
                        )
                    })
                }),
        );
        let mut env = stdlib_surface::types::prelude_type_env();
        types.register(&mut env, None);
        register_type_decls(&source.module.decls, &mut env);
        env.import_type_reexports(&types.visible[index]);
        if let Some(imports) = package_imports.get(index) {
            imports.items.register_provider_type_declarations(&mut env);
            imports.items.register_types(&mut env);
        }
        for (name, annotation) in public_value_declarations(source) {
            if let Some(ty) = annotation
                .and_then(|annot| type_from_annotation(annot, None, &env, &mut Vec::new()))
            {
                let mut scheme = Scheme::simple(ty);
                qualified_value_scheme(source, &mut scheme);
                values.insert(format!("{}.{name}", source.module_path), scheme);
            }
        }
    }
    reexports.add_aliases(&mut function_defaults);
    reexports.add_aliases(&mut callables.definitions);
    reexports.add_aliases(&mut callables.must_use);
    let mut extern_signatures = declaration_schemes.externs.clone();
    reexports.add_aliases(&mut extern_signatures);
    let mut preliminary = HashMap::new();
    let mut revoked_generalization = HashSet::new();
    let mut trait_implementations = vec![traits::SourceImplementations::default(); modules.len()];
    let prelim_cache = config
        .incremental_cache_dir
        .as_ref()
        .map(incremental_cache::ModuleIncrementalCache::new);
    let prelim_cfg_hash = prelim_cache
        .as_ref()
        .map(|_| incremental_cache::sha256_hex(&serde_json::to_vec(config).unwrap_or_default()));
    let prelim_target = prelim_cache.as_ref().map(|_| {
        config
            .native_target
            .as_ref()
            .map(|target| format!("{target:?}"))
            .unwrap_or_else(|| "default".into())
    });
    let mut prelim_interface_keys = BTreeMap::<String, String>::new();
    let mut prelim_cached_reports = HashMap::<String, (String, TypecheckReport)>::new();
    let mut prelim_skipped = 0usize;
    loop {
        let mut effects_changed = false;
        for &index in initialization_order {
            let source = &modules[index];
            if preliminary.contains_key(&index) && embedded::is_embedded(source.module) {
                continue;
            }
            let mut cached_report = None;
            if let (Some(cache), Some(cfg_hash), Some(target)) = (
                prelim_cache.as_ref(),
                prelim_cfg_hash.as_deref(),
                prelim_target.as_deref(),
            ) {
                let mut dep_ifaces = BTreeMap::new();
                for use_decl in &source.module.uses {
                    let path = match &use_decl.tree {
                        UseTree::Path { path, .. }
                        | UseTree::Item { path, .. }
                        | UseTree::Brace { path, .. }
                        | UseTree::StaticItems { path, .. } => path,
                    };
                    if let Some(target_mod) = resolve_source_module_path(source.module_path, path) {
                        if let Some(key) = prelim_interface_keys.get(&target_mod) {
                            dep_ifaces.insert(target_mod, key.clone());
                        }
                    }
                }
                let body_key = incremental_cache::compute_body_key(
                    source, dep_ifaces, config, cfg_hash, target,
                );
                if let Ok(incremental_cache::ModuleCacheLookup::Hit(entry)) = cache.lookup(&body_key)
                {
                    prelim_interface_keys.insert(
                        source.module_path.to_owned(),
                        entry.manifest.interface_key.clone(),
                    );
                    if let Ok(cached_module) =
                        serde_json::from_slice::<incremental_cache::CachedCheckedModule>(
                            &entry.mir_shard_bytes,
                        )
                    {
                        prelim_skipped += 1;
                        let restored = TypecheckReport::from_cached_checked_module(cached_module);
                        prelim_cached_reports.insert(
                            body_key,
                            (entry.manifest.interface_key.clone(), restored.clone()),
                        );
                        cached_report = Some(restored);
                    }
                }
            }
            let report = if let Some(report) = cached_report {
                reexports.add_aliases(&mut signatures);
                reexports.add_aliases(&mut values);
                reexports.add_aliases(&mut comptime_values);
                reexports.add_aliases(&mut pattern_constants);
                report
            } else {
                reexports.add_aliases(&mut signatures);
                let mut visible_signatures = visible_source_names(source, signatures.iter());
                visible_signatures.extend(default_signatures.clone());
                let visible_definitions = visible_source_names(source, callables.definitions.iter());
                let visible_defaults = visible_function_defaults(source, &function_defaults);
                reexports.add_aliases(&mut values);
                reexports.add_aliases(&mut comptime_values);
                reexports.add_aliases(&mut pattern_constants);
                let visible_values = visible_source_names(source, values.iter());
                let visible_externs = visible_source_names(source, extern_signatures.iter());
                let visible_comptime = visible_source_names(source, comptime_values.iter());
                let visible_pattern_constants =
                    visible_source_names(source, pattern_constants.iter());
                let builtin_reexports = visible_source_names(source, reexports.builtin_values());
                let type_reexports = &types.visible[index];
                let dependency = package_imports.get(index);
                let inferred = TypecheckDriver::infer_module_with_source_imports(
                    Some(source.module),
                    config,
                    &[],
                    SourceTypeImports {
                        module_path: Some(source.module_path),
                        function_signatures: Some(&visible_signatures),
                        extern_signatures: Some(&visible_externs),
                        function_defaults: Some(&visible_defaults),
                        values: Some(&visible_values),
                        comptime_values: Some(&visible_comptime),
                        pattern_constants: Some(&visible_pattern_constants),
                        builtin_reexports: Some(&builtin_reexports),
                        type_reexports: Some(type_reexports),
                        source_types: Some(types),
                        source_array_lengths: Some(&array_lengths),
                        trait_names: Some(&trait_names[index]),
                        trait_implementations: Some(&trait_implementations[index]),
                        collectors: None,
                        callable_contracts: Some(SourceCallableContracts {
                            definitions: &visible_definitions,
                            returned: &callables.returned,
                            generalizable_results: &callables.generalizable_results,
                            must_use: &callables.visible_must_use(source),
                        }),
                        package_items: dependency.map(|imports| &imports.items),
                        package_environment: dependency.map(|imports| imports.environment),
                        editor_type_references: None,
                        editor_local_references: None,
                        cfg_exclusions: None,
                    },
                )
                .expect("初回の型検査では検証対象の allocation artifact を渡さない");
                if prelim_cache.is_some() {
                    let interface =
                        incremental_cache::extract_interface_summary(source, &inferred, reexports);
                    prelim_interface_keys
                        .insert(source.module_path.to_owned(), interface.interface_key());
                }
                inferred
            };
            // 初回は、ほかのモジュールのメソッドや実装がまだ見えない。型エラーのある仮の結果から
            // 「効果が不明」を取り込むと、解決した後も消えない。
            let settled = report.can_publish_mir();
            for function in report
                .typed_module
                .functions
                .iter()
                .filter(|function| function.is_public)
            {
                let public_name = format!("{}.{}", source.module_path, function.name);
                if !signatures.contains_key(&public_name) && settled {
                    if let Some(mut scheme) =
                        report.source_function_schemes.get(&function.name).cloned()
                    {
                        qualified_value_scheme(source, &mut scheme);
                        signatures.insert(public_name.clone(), scheme);
                        effects_changed = true;
                    }
                }
                if let Some(signature) = signatures.get_mut(&public_name) {
                    effects_changed |= settled
                        && signature
                            .merge_effect_summary(&function.effects, function.unresolved_effects);
                    if let Some(scheme) = function
                        .scheme_id
                        .and_then(|id| report.typed_module.schemes.get(id))
                    {
                        effects_changed |=
                            signature.update_future_contract(&scheme.future_contract);
                    }
                }
                let id = &function.definition.def_id;
                if let Some((_, summary)) = callables.returned.get_mut(id) {
                    effects_changed |= merge_returned_summary(summary, &report, id);
                    let proven = report.generalizable_results.contains(&function.definition);
                    let stored = callables
                        .generalizable_results
                        .iter()
                        .position(|definition| definition == &function.definition);
                    match (proven, stored) {
                        (true, None) if !revoked_generalization.contains(id) => {
                            callables
                                .generalizable_results
                                .push(function.definition.clone());
                            effects_changed = true;
                        }
                        (false, Some(position)) => {
                            callables.generalizable_results.remove(position);
                            revoked_generalization.insert(id.clone());
                            effects_changed = true;
                        }
                        _ => {}
                    }
                }
            }
            for function in &report.typed_module.functions {
                let name = format!("root.{}.{}", source.module_path, function.name);
                if let Some(signature) = default_signatures.get_mut(&name) {
                    effects_changed |= settled
                        && signature
                            .merge_effect_summary(&function.effects, function.unresolved_effects);
                    if let Some(scheme) = function
                        .scheme_id
                        .and_then(|id| report.typed_module.schemes.get(id))
                    {
                        effects_changed |=
                            signature.update_future_contract(&scheme.future_contract);
                    }
                }
            }
            for (name, _) in public_value_declarations(source) {
                if let Some(mut scheme) = report.source_value_schemes.get(&name).cloned() {
                    qualified_value_scheme(source, &mut scheme);
                    let symbol = format!("{}.{name}", source.module_path);
                    effects_changed |= values.get(&symbol).is_none_or(|previous| {
                        scheme.effects != previous.effects
                            || scheme.unresolved_effects != previous.unresolved_effects
                    });
                    if let Some(value) = report.source_comptime_values.get(&name) {
                        let previous = comptime_values.insert(symbol.clone(), value.clone());
                        effects_changed |= previous
                            .as_deref()
                            .and_then(super::comptime::encode_package_value)
                            != super::comptime::encode_package_value(value);
                    }
                    if let Some(value) = report.source_pattern_constants.get(&name) {
                        let previous = pattern_constants.insert(symbol.clone(), value.clone());
                        effects_changed |= previous
                            .as_deref()
                            .and_then(super::comptime::encode_package_value)
                            != super::comptime::encode_package_value(value);
                    }
                    values.insert(symbol, scheme);
                }
            }
            effects_changed |=
                types.update_array_lengths(index, source.module_path, &report, &mut array_lengths);
            preliminary.insert(index, report);
        }
        let own = (0..modules.len())
            .map(|index| preliminary[&index].source_implementations.clone())
            .collect::<Vec<_>>();
        let foreign = traits::SourceImplementations::for_other_modules(&own);
        effects_changed |=
            trait_implementations
                .iter()
                .zip(&foreign)
                .any(|(current, next)| {
                    current.entries.len() != next.entries.len()
                        || current.bindings.len() != next.bindings.len()
                        || current.comptime_bindings.len() != next.comptime_bindings.len()
                        || next.comptime_bindings.iter().any(|(name, value)| {
                            current.comptime_bindings.get(name).and_then(|previous| {
                                super::comptime::encode_package_value(previous)
                            }) != super::comptime::encode_package_value(value)
                        })
                        || next.bindings.iter().any(|(name, scheme)| {
                            current.bindings.get(name).is_none_or(|old| {
                                old.effects != scheme.effects
                                    || old.unresolved_effects != scheme.unresolved_effects
                            })
                        })
                });
        trait_implementations = foreign;
        if !effects_changed {
            break;
        }
    }
    if prelim_cache.is_some()
        && (config.trace_enabled || std::env::var_os("REML_INCREMENTAL_CACHE_STATS").is_some())
    {
        eprintln!(
            "[INCCACHE-PRELIM] modules={} skipped_prelim={}",
            modules.len(),
            prelim_skipped
        );
    }
    let collector_candidates = source_collector_candidates(modules, &preliminary);
    let mut collector_functions = HashMap::new();
    let mut allocation = Vec::new();
    let mut public_definitions = BTreeSet::new();
    for (index, source) in modules.iter().enumerate() {
        let report = &preliminary[&index];
        for function in &report.typed_module.functions {
            let name = format!("root.{}.{}", source.module_path, function.name);
            let is_default = default_signatures.contains_key(&name)
                || report.source_implementations.is_default(&name);
            if is_default && !function.dict_params.is_empty() {
                let mut lowering = ConstrainedFunctionLowering::from_function(function);
                lowering.link_impls(&report.source_implementations.aliases);
                collector_functions.insert(name, lowering);
            }
        }
        for function in report
            .typed_module
            .functions
            .iter()
            .filter(|function| function.is_public)
        {
            let public_name = format!("{}.{}", source.module_path.trim_matches('.'), function.name);
            if !public_definitions.insert(public_name.clone()) {
                return Err(SourceModuleTypecheckError::DuplicateDefinition(public_name));
            }
            let Some(scheme) = signatures.get(&public_name).cloned() else {
                if !report.can_publish_mir() {
                    // 本体に型エラーがある。内部エラーで隠さず、その診断を報告する。
                    continue;
                }
                return Err(SourceModuleTypecheckError::MissingFunctionScheme(
                    public_name,
                ));
            };
            let mir_function = report
                .mir
                .functions
                .iter()
                .find(|candidate| candidate.name == function.name)
                .ok_or_else(|| {
                    SourceModuleTypecheckError::MissingFunctionArtifact(public_name.clone())
                })?;
            if !function.dict_params.is_empty() {
                if let Some(definition) = &mir_function.definition {
                    let mut lowering = ConstrainedFunctionLowering::from_function(function);
                    lowering.link_impls(&report.source_implementations.aliases);
                    for param in lowering.dict_params.iter_mut().filter(|param| {
                        param.trait_module == "std.collections" && param.trait_name == "Collector"
                    }) {
                        param.impl_candidates = collector_candidates
                            .iter()
                            .filter(|candidate| {
                                collector_candidate_matches(candidate, &param.trait_arguments)
                            })
                            .cloned()
                            .collect();
                    }
                    collector_functions.insert(definition.def_id.clone(), lowering);
                }
            }
            let envelope =
                serde_json::from_value(serde_json::to_value(mir_function).map_err(|_| {
                    SourceModuleTypecheckError::MissingFunctionArtifact(public_name.clone())
                })?)
                .map_err(|_| {
                    SourceModuleTypecheckError::MissingFunctionArtifact(public_name.clone())
                })?;
            allocation.push(ImportedAllocationBinding {
                public_name,
                scheme,
                function: envelope,
            });
        }
    }

    let origin_allocations = allocation
        .iter()
        .map(|binding| (binding.public_name.as_str(), binding))
        .collect::<HashMap<_, _>>();
    let aliases = reexports
        .items
        .iter()
        .filter_map(|(alias, origin)| {
            let mut binding = (*origin_allocations.get(origin.as_str())?).clone();
            binding.public_name = alias.clone();
            Some(binding)
        })
        .collect::<Vec<_>>();
    allocation.extend(aliases);
    reexports.add_aliases(&mut values);
    reexports.add_aliases(&mut comptime_values);
    reexports.add_aliases(&mut pattern_constants);

    Ok(SourceProjectImports {
        allocation,
        extern_signatures,
        values,
        comptime_values,
        pattern_constants,
        array_lengths,
        function_defaults,
        default_signatures,
        trait_implementations,
        collector_candidates,
        collector_functions,
        callables,
        cached_reports: prelim_cached_reports,
        embedded_reports: modules
            .iter()
            .enumerate()
            .filter(|(_, source)| embedded::is_embedded(source.module))
            .filter_map(|(index, _)| Some((index, preliminary.remove(&index)?)))
            .collect(),
    })
}

/// 公開した固有の関数の引数名と既定式を、取り込み先に渡す。
///
/// 値だけで決まらない既定式は、定義元で検査した関数の呼び出しに置き換える。
fn inherent_arguments<'a>(
    source: &SourceModuleInput<'a>,
) -> impl Iterator<Item = (String, DefaultArgInfo)> + 'a {
    let module_path = source.module_path;
    source
        .module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Impl(implementation) if implementation.trait_ref.is_none() => {
                Some(implementation)
            }
            _ => None,
        })
        .flat_map(move |implementation| {
            let target =
                super::normalize_impl_target_for_match(&super::canonicalize_impl_generic_label(
                    &implementation.target.render(),
                    &implementation.generics,
                ));
            implementation.items.iter().filter_map(move |item| {
                let ImplItem::Function(function) = item else {
                    return None;
                };
                (function.visibility == Visibility::Public).then(|| {
                    let mut info = package_defaults::declared_arguments(&function.params, true);
                    info.label_module = Some(module_path.to_owned());
                    let method = format!("impl__{target}__{}", function.name.name);
                    for (slot, value, inputs) in package_defaults::inherent_defaults(function) {
                        let symbol = package_default_code_name(&method, slot);
                        package_defaults::set_default_call(
                            &mut info,
                            slot,
                            format!("root.{module_path}.{symbol}"),
                            value.span,
                            inputs,
                        );
                    }
                    (format!("{module_path}.{method}"), info)
                })
            })
        })
}

fn merge_returned_summary(
    summary: &mut ReturnedCallableSummary,
    report: &TypecheckReport,
    definition_id: &str,
) -> bool {
    if let Some(observed) = report.returned_callable_summaries.get(definition_id) {
        summary.merge(observed)
    } else {
        summary.merge(&ReturnedCallableSummary::unknown())
    }
}

fn source_collector_candidates(
    modules: &[SourceModuleInput<'_>],
    preliminary: &HashMap<usize, TypecheckReport>,
) -> Vec<typed::DictImplCandidate> {
    let mut candidates = Vec::new();
    for (index, source) in modules.iter().enumerate() {
        let report = &preliminary[&index];
        if report.source_collector_candidates.is_empty() {
            continue;
        }
        let types = nominal_types::SourceTypes::link(source, &mut []);
        for candidate in &report.source_collector_candidates {
            if report
                .mir
                .impls
                .get(&candidate.impl_identity)
                .is_none_or(|implementation| implementation.span.is_none())
            {
                continue;
            }
            let push = candidate
                .methods
                .iter()
                .find(|method| method.name == "push");
            let receiver = push
                .and_then(|method| {
                    report
                        .mir
                        .functions
                        .iter()
                        .find(|function| function.name == method.implementation)
                })
                .and_then(|function| function.params.first());
            let Some(receiver) = receiver else { continue };
            let mut linked = candidate.clone();
            linked.impl_identity =
                source_impl_identity(source.module_path, &candidate.impl_identity);
            // Use the MIR emitted by the defining module for the runtime representation of a receiver containing a newtype.
            linked.target_ty = receiver.ty.clone();
            types.rewrite(&mut linked.target_ty);
            for method in &mut linked.methods {
                method.implementation =
                    format!("root.{}.{}", source.module_path, method.implementation);
            }
            candidates.push(linked);
        }
    }
    candidates.sort_by(|left, right| left.impl_identity.cmp(&right.impl_identity));
    for (tag, candidate) in candidates.iter_mut().enumerate() {
        candidate.tag = tag as i64;
    }
    candidates
}

pub(super) fn source_impl_identity(source_path: &str, local_identity: &str) -> String {
    format!("root.{source_path}::{local_identity}")
}

fn visible_source_names<'a, T: Clone + 'a>(
    source: &SourceModuleInput<'_>,
    values: impl Iterator<Item = (&'a String, &'a T)>,
) -> HashMap<String, T> {
    let mut visible = values
        .map(|(name, scheme)| (name.clone(), scheme.clone()))
        .collect::<HashMap<_, _>>();
    let mut aliases = Vec::new();
    for use_decl in &source.module.uses {
        let path = match &use_decl.tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => path,
        };
        let Some(owner) = resolve_source_module_path(source.module_path, path) else {
            continue;
        };
        let rendered = normalize_entry_import_path(&path.render());
        if rendered == owner {
            continue;
        }
        let prefix = format!("{owner}.");
        for (name, scheme) in &visible {
            if let Some(member) = name.strip_prefix(&prefix) {
                aliases.push((format!("{rendered}.{member}"), scheme.clone()));
            }
        }
    }
    visible.extend(aliases);
    visible
        .into_iter()
        .map(|(name, value)| (source_visible_name(name), value))
        .collect()
}

pub(super) fn source_visible_name(name: String) -> String {
    // 自パッケージにある同名のソース定義で標準ライブラリの登録名を上書きしない。
    if name.starts_with("std.") && !embedded::owns(&name) {
        format!("package.{name}")
    } else {
        name
    }
}

fn visible_function_defaults(
    source: &SourceModuleInput<'_>,
    defaults: &HashMap<String, DefaultArgInfo>,
) -> HashMap<String, DefaultArgInfo> {
    let mut visible = visible_source_names(source, defaults.iter());
    let aliases = source_callable_import_aliases(source.module, &visible);
    visible.extend(aliases);
    visible
}

fn visible_type_reexports(
    source: &SourceModuleInput<'_>,
    reexports: &SourceReexports,
) -> HashMap<String, String> {
    let mut names = visible_source_names(source, reexports.types.iter());
    for (name, origin) in &reexports.types {
        names.insert(format!("package.{name}"), origin.clone());
        names.insert(format!("root.{name}"), origin.clone());
    }
    for declaration in &source.module.uses {
        let path = match &declaration.tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => path,
        };
        let Some(owner) = resolve_source_module_path(source.module_path, path) else {
            continue;
        };
        let prefix = format!("{owner}.");
        let mut register = |item: &Ident, alias: Option<&Ident>| {
            if let Some(origin) = reexports.types.get(&format!("{prefix}{}", item.name)) {
                names.insert(alias.unwrap_or(item).name.clone(), origin.clone());
            }
        };
        match &declaration.tree {
            UseTree::Path { alias, .. } => {
                let local = alias
                    .as_ref()
                    .map(|alias| alias.name.as_str())
                    .unwrap_or_else(|| owner.rsplit('.').next().unwrap_or(&owner));
                for (public, origin) in &reexports.types {
                    if let Some(member) = public.strip_prefix(&prefix) {
                        names.insert(format!("{local}.{member}"), origin.clone());
                    }
                }
            }
            UseTree::Item { item, alias, .. } => register(item, alias.as_ref()),
            UseTree::Brace { items, .. } => {
                for item in items {
                    if let Some(name) = item.static_leaf_name() {
                        register(name, item.alias.as_ref());
                    }
                }
            }
            UseTree::StaticItems { .. } => {}
        }
    }
    names
}

fn check_source_bodies(
    modules: &[SourceModuleInput<'_>],
    config: &TypecheckConfig,
    imports: &mut SourceProjectImports,
    reexports: &SourceReexports,
    types: &SourceTypeDeclarations,
    trait_names: &[traits::SourceTraitNames],
    package_imports: &[SourcePackageImports<'_>],
    editor: (
        usize,
        Option<&EditorTypeReferences>,
        Option<EditorSymbols<'_>>,
    ),
) -> Result<Vec<TypecheckReport>, SourceModuleTypecheckError> {
    let analysis_editor = (editor.0, None, None);
    let editor_requested = editor.1.is_some() || editor.2.is_some();
    loop {
        let checked = check_source_bodies_once(
            modules,
            config,
            imports,
            reexports,
            types,
            trait_names,
            package_imports,
            analysis_editor,
        )?;
        let previous_proofs = imports.callables.generalizable_results.len();
        // 検証済みMIRと最終の導入環境で、すべての生成関数の根拠を再確認する。
        imports
            .callables
            .generalizable_results
            .retain(|definition| {
                checked
                    .iter()
                    .any(|report| report.generalizable_results.contains(definition))
            });
        let mut changed = imports.callables.generalizable_results.len() != previous_proofs;
        for report in &checked {
            for function in report
                .typed_module
                .functions
                .iter()
                .filter(|function| function.is_public)
            {
                let id = &function.definition.def_id;
                if let Some((_, summary)) = imports.callables.returned.get_mut(id) {
                    changed |= merge_returned_summary(summary, report, id);
                }
            }
        }
        if !changed {
            return if editor_requested {
                check_source_bodies_once(
                    modules,
                    config,
                    imports,
                    reexports,
                    types,
                    trait_names,
                    package_imports,
                    editor,
                )
            } else {
                Ok(checked)
            };
        }
    }
}

fn check_source_bodies_once(
    modules: &[SourceModuleInput<'_>],
    config: &TypecheckConfig,
    imports: &SourceProjectImports,
    reexports: &SourceReexports,
    types: &SourceTypeDeclarations,
    trait_names: &[traits::SourceTraitNames],
    package_imports: &[SourcePackageImports<'_>],
    editor: (
        usize,
        Option<&EditorTypeReferences>,
        Option<EditorSymbols<'_>>,
    ),
) -> Result<Vec<TypecheckReport>, SourceModuleTypecheckError> {
    let (entry_index, import_types, editor_symbols) = editor;
    let mut checked = Vec::with_capacity(modules.len());
    let excluded = source_cfg_exclusions(modules);
    let cache = config
        .incremental_cache_dir
        .as_ref()
        .map(incremental_cache::ModuleIncrementalCache::new);
    let cache_config_hash = cache
        .as_ref()
        .map(|_| incremental_cache::sha256_hex(&serde_json::to_vec(config).unwrap_or_default()));
    let cache_target = cache.as_ref().map(|_| {
        config
            .native_target
            .as_ref()
            .map(|target| format!("{target:?}"))
            .unwrap_or_else(|| "default".into())
    });
    let mut cached_interface_keys = BTreeMap::<String, String>::new();
    let mut cache_hits = 0usize;
    let mut cache_misses = 0usize;
    let mut cache_corrupt = 0usize;
    let mut cache_skipped = 0usize;
    for (index, source) in modules.iter().enumerate() {
        if let Some(report) = imports.embedded_reports.get(&index) {
            checked.push(report.clone());
            continue;
        }
        let mut body_key_opt = None;
        if let (Some(cache), Some(cfg_hash), Some(target)) = (
            cache.as_ref(),
            cache_config_hash.as_deref(),
            cache_target.as_deref(),
        ) {
            let mut dep_ifaces = BTreeMap::new();
            for use_decl in &source.module.uses {
                let path = match &use_decl.tree {
                    UseTree::Path { path, .. }
                    | UseTree::Item { path, .. }
                    | UseTree::Brace { path, .. }
                    | UseTree::StaticItems { path, .. } => path,
                };
                if let Some(target_mod) = resolve_source_module_path(source.module_path, path) {
                    if let Some(key) = cached_interface_keys.get(&target_mod) {
                        dep_ifaces.insert(target_mod, key.clone());
                    }
                }
            }
            let body_key = incremental_cache::compute_body_key(
                source, dep_ifaces, config, cfg_hash, target,
            );
            if let Some((iface_key, cached_report)) = imports.cached_reports.get(&body_key) {
                cache_hits += 1;
                cache_skipped += 1;
                cached_interface_keys.insert(source.module_path.to_owned(), iface_key.clone());
                checked.push(cached_report.clone());
                continue;
            }
            match cache.lookup(&body_key) {
                Ok(incremental_cache::ModuleCacheLookup::Hit(entry)) => {
                    cache_hits += 1;
                    cached_interface_keys.insert(
                        source.module_path.to_owned(),
                        entry.manifest.interface_key.clone(),
                    );
                    if let Ok(cached_module) =
                        serde_json::from_slice::<incremental_cache::CachedCheckedModule>(
                            &entry.mir_shard_bytes,
                        )
                    {
                        cache_skipped += 1;
                        checked.push(TypecheckReport::from_cached_checked_module(cached_module));
                        continue;
                    }
                }
                Ok(incremental_cache::ModuleCacheLookup::Corrupt(_)) => {
                    cache_corrupt += 1;
                }
                Ok(incremental_cache::ModuleCacheLookup::Miss) | Err(_) => {
                    cache_misses += 1;
                }
            }
            body_key_opt = Some(body_key);
        }
        let allowed_modules = referenced_source_modules(source, reexports);
        let mut visible_imports = imports
            .allocation
            .iter()
            .filter(|import| is_public_name_in_modules(&import.public_name, &allowed_modules, reexports))
            .cloned()
            .map(|mut import| {
                import.public_name = source_visible_name(import.public_name);
                import
            })
            .collect::<Vec<_>>();
        visible_imports.extend(relative_source_import_bindings(source, &imports.allocation));
        let visible_values = visible_source_names(source, imports.values.iter());
        let visible_externs = visible_source_names(source, imports.extern_signatures.iter());
        let visible_comptime = visible_source_names(source, imports.comptime_values.iter());
        let visible_pattern_constants = visible_source_names(source, imports.pattern_constants.iter());
        let visible_defaults = visible_function_defaults(source, &imports.function_defaults);
        let builtin_reexports = visible_source_names(source, reexports.builtin_values());
        let type_reexports = &types.visible[index];
        let dependency = package_imports.get(index);
        let editor_local = match editor_symbols {
            Some(EditorSymbols::Local(query)) if entry_index == index => Some(query),
            Some(EditorSymbols::WorkspaceLabels(queries)) => queries.get(index),
            _ => None,
        };
        let editor_types = match editor_symbols {
            Some(EditorSymbols::Types(queries)) => queries.get(index),
            _ if entry_index == index => {
                import_types.or_else(|| editor_local.map(|query| &query.types))
            }
            _ => None,
        };
        let report = TypecheckDriver::infer_module_with_source_imports(
            Some(source.module),
            config,
            &visible_imports,
            SourceTypeImports {
                module_path: Some(source.module_path),
                function_signatures: Some(&imports.default_signatures),
                extern_signatures: Some(&visible_externs),
                function_defaults: Some(&visible_defaults),
                values: Some(&visible_values),
                comptime_values: Some(&visible_comptime),
                pattern_constants: Some(&visible_pattern_constants),
                builtin_reexports: Some(&builtin_reexports),
                type_reexports: Some(type_reexports),
                source_types: Some(types),
                source_array_lengths: Some(&imports.array_lengths),
                trait_names: Some(&trait_names[index]),
                trait_implementations: Some(&imports.trait_implementations[index]),
                collectors: Some(SourceCollectorLinkage {
                    module_path: source.module_path,
                    candidates: &imports.collector_candidates,
                    functions: &imports.collector_functions,
                }),
                callable_contracts: Some(SourceCallableContracts {
                    definitions: &imports.callables.definitions,
                    returned: &imports.callables.returned,
                    generalizable_results: &imports.callables.generalizable_results,
                    must_use: &imports.callables.visible_must_use(source),
                }),
                package_items: dependency.map(|imports| &imports.items),
                package_environment: dependency.map(|imports| imports.environment),
                editor_type_references: editor_types,
                editor_local_references: editor_local.map(|query| &query.values),
                cfg_exclusions: Some(&excluded),
            },
        )
        .map_err(
            |error| SourceModuleTypecheckError::InvalidFunctionArtifact {
                definition: error.public_name,
                reason: error.reason,
            },
        )?;
        if let (Some(cache), Some(body_key)) = (cache.as_ref(), body_key_opt.as_deref()) {
            let interface =
                incremental_cache::extract_interface_summary(source, &report, reexports);
            let iface_key = interface.interface_key();
            cached_interface_keys.insert(source.module_path.to_owned(), iface_key.clone());
            if let Some(payload) = report.to_cached_checked_module() {
                if let (Ok(iface_bytes), Ok(payload_bytes)) = (
                    serde_json::to_vec(&interface),
                    serde_json::to_vec(&payload),
                ) {
                    let _ = cache.publish(body_key, &iface_key, &iface_bytes, &payload_bytes);
                }
            }
        }
        checked.push(report);
    }
    if cache.is_some()
        && (config.trace_enabled || std::env::var_os("REML_INCREMENTAL_CACHE_STATS").is_some())
    {
        eprintln!(
            "[INCCACHE] modules={} hit={} miss={} corrupt={} skipped_body={}",
            modules.len(),
            cache_hits,
            cache_misses,
            cache_corrupt,
            cache_skipped
        );
    }

    Ok(checked)
}

fn source_cfg_exclusions(modules: &[SourceModuleInput<'_>]) -> Vec<crate::cfg::CfgExclusion> {
    modules
        .iter()
        .flat_map(|source| {
            source
                .module
                .cfg_exclusions
                .iter()
                .filter(|excluded| excluded.public && excluded.kind.is_value_or_type())
                .cloned()
                .map(|mut excluded| {
                    let path = excluded.qualified_name.as_deref().unwrap_or(&excluded.name);
                    excluded.qualified_name = Some(format!("{}.{path}", source.module_path));
                    excluded.source_module = Some(source.module_path.to_owned());
                    excluded
                })
        })
        .collect()
}

/// Name table used only at link time, independent of the import environment and inference state.
struct SourceLinkNames {
    local_names: Vec<HashMap<String, String>>,
    public_names: HashMap<String, String>,
}
impl SourceLinkNames {
    fn collect(
        modules: &[SourceModuleInput<'_>],
        checked: &[TypecheckReport],
        entry_index: usize,
        reexports: &SourceReexports,
    ) -> Self {
        let mut local_names = Vec::with_capacity(modules.len());
        let mut linked_public_names = HashMap::new();
        for (source, report) in modules.iter().zip(checked) {
            for function in report
                .typed_module
                .functions
                .iter()
                .filter(|function| function.is_public)
            {
                linked_public_names.insert(
                    format!("{}.{}", source.module_path.trim_matches('.'), function.name),
                    format!(
                        "root.{}.{}",
                        source.module_path.trim_matches('.'),
                        function.name
                    ),
                );
            }
            let public_values = public_value_declarations(source)
                .map(|(name, _)| name)
                .collect::<HashSet<_>>();
            let mut linked_names = report
                .mir
                .functions
                .iter()
                .map(|function| {
                    let linked = if source.module_path == modules[entry_index].module_path
                        && function.name == "main"
                    {
                        "main".to_string()
                    } else {
                        format!(
                            "root.{}.{}",
                            source.module_path.trim_matches('.'),
                            function.name
                        )
                    };
                    (function.name.clone(), linked)
                })
                .collect::<HashMap<_, _>>();
            for binding in &report.mir.module_bindings {
                let qualified = format!("{}.{}", source.module_path, binding.name);
                let linked = format!("root.{qualified}");
                if public_values.contains(&binding.name) {
                    linked_public_names.insert(qualified, linked.clone());
                }
                linked_names.insert(binding.name.clone(), linked.clone());
                linked_names.insert(
                    binding.function.clone(),
                    format!("__reml_module_binding__{linked}"),
                );
            }
            local_names.push(linked_names);
        }

        reexports.add_aliases(&mut linked_public_names);
        Self {
            local_names,
            public_names: linked_public_names,
        }
    }
}

fn visible_linked_names(
    source: &SourceModuleInput<'_>,
    names: &SourceLinkNames,
) -> HashMap<String, String> {
    let mut visible = names.public_names.clone();
    for use_decl in &source.module.uses {
        let path = match &use_decl.tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => path,
        };
        let Some(canonical_owner) = resolve_source_module_path(source.module_path, path) else {
            continue;
        };
        let rendered_owner = normalize_entry_import_path(&path.render());
        for (canonical, linked) in &names.public_names {
            if let Some(member) = canonical.strip_prefix(&format!("{canonical_owner}.")) {
                visible.insert(format!("{rendered_owner}.{member}"), linked.clone());
            }
        }
    }
    visible
}

fn link_source_reports(
    modules: &[SourceModuleInput<'_>],
    checked: &mut [TypecheckReport],
    names: &SourceLinkNames,
) -> NewtypeLayouts {
    let mut newtype_layouts = HashMap::new();
    let mut dictionary_offset = 0;
    for ((source, report), local_names) in modules.iter().zip(checked).zip(&names.local_names) {
        link_source_dictionaries(report, source.module_path, local_names, dictionary_offset);
        dictionary_offset += report.mir.dict_refs.len();
        let visible_linked_names = visible_linked_names(source, names);
        let callable_aliases = source_callable_import_aliases(source.module, &visible_linked_names);
        let types = nominal_types::SourceTypes::link(source, &mut report.mir.sum_types);
        types.link_c_structs(&mut report.mir.c_structs);
        types.link_externs(&mut report.mir, source.module_path);
        for ty in &mut report.mir.sync_owner_types {
            types.rewrite(ty);
        }
        for (local, mut layout) in std::mem::take(&mut report.source_newtype_layouts) {
            let mut qualified = local.clone();
            types.rewrite(&mut qualified);
            if qualified != local {
                types.rewrite(&mut layout.carrier);
                newtype_layouts.insert(qualified, layout);
            }
        }
        for binding in &mut report.mir.module_bindings {
            binding.name = local_names[&binding.name].clone();
            binding.function = local_names[&binding.function].clone();
            types.rewrite(&mut binding.ty);
        }
        report.mir.functions.retain(|function| {
            function.name != "__reml_module_init" || function.definition.is_some()
        });
        let linked_name = |name: &str| {
            local_names
                .get(name)
                .cloned()
                .unwrap_or_else(|| format!("root.{}.{name}", source.module_path.trim_matches('.')))
        };
        // 見出しは `関数名#式の番号`。関数名と揃えないと、別のモジュールやパッケージの同名の関数と重なる。
        report.mir.qualified_calls = std::mem::take(&mut report.mir.qualified_calls)
            .into_iter()
            .map(|(key, call)| match key.split_once('#') {
                Some((owner, expression)) => (format!("{}#{expression}", linked_name(owner)), call),
                None => (key, call),
            })
            .collect();
        let mut original_locals = std::mem::take(&mut report.local_references);
        for function in &mut report.mir.functions {
            let local_references = original_locals.remove(&function.name);
            types.link_function(function);
            for expression in &mut function.exprs {
                if expression.std_api_id.is_some() {
                    continue;
                }
                if let mir::MirExprKind::Identifier { ident } = &mut expression.kind {
                    if local_references
                        .as_ref()
                        .is_some_and(|spans| spans.contains(&ident.span))
                    {
                        continue;
                    }
                    if let Some(linked) = local_names.get(&ident.name) {
                        ident.name = linked.clone();
                    } else if let Some(linked) = callable_aliases.get(&ident.name) {
                        ident.name = linked.clone();
                    } else if let Some(linked) = visible_linked_names.get(&ident.name) {
                        ident.name = linked.clone();
                    }
                }
            }
            function.name = linked_name(&function.name);
            for requirement in &mut function.capability_requirements {
                requirement.target.clone_from(&function.name);
            }
            if let Some(local_references) = local_references {
                report
                    .local_references
                    .insert(function.name.clone(), local_references);
            }
            function.allocation_body_sha256 = None;
            function.allocation_body_sha256 =
                reml_mir::serialized_mir_function_allocation_body_sha256(function).ok();
        }
    }
    newtype_layouts
}

fn link_source_dictionaries(
    report: &mut TypecheckReport,
    source_path: &str,
    symbols: &HashMap<String, String>,
    offset: usize,
) {
    use crate::semantics::typed::TraitWitness;

    fn rename(id: &mut String, names: &HashMap<String, String>) {
        if let Some(linked) = names.get(id) {
            id.clone_from(linked);
        }
    }

    fn link_witness(
        witness: &mut TraitWitness,
        names: &HashMap<String, String>,
        symbols: &HashMap<String, String>,
    ) {
        rename(&mut witness.impl_identity, names);
        for slot in witness
            .method_slots
            .iter_mut()
            .chain(&mut witness.const_slots)
        {
            rename(&mut slot.implementation, symbols);
        }
        for nested in &mut witness.nested_witnesses {
            link_witness(nested, names, symbols);
        }
    }

    let module = &mut report.mir;
    let mut names = module
        .impls
        .iter()
        .filter(|(_, implementation)| implementation.span.is_some())
        .map(|(id, _)| (id.clone(), source_impl_identity(source_path, id)))
        .collect::<HashMap<_, _>>();
    names.extend(report.source_implementations.aliases.clone());
    module.impls = std::mem::take(&mut module.impls)
        .into_iter()
        .map(|(mut id, mut implementation)| {
            rename(&mut id, &names);
            for item in &mut implementation.associated_consts {
                rename(&mut item.binding, symbols);
            }
            (id, implementation)
        })
        .collect();

    for reference in &mut module.dict_refs {
        reference.id += offset;
        rename(&mut reference.impl_id, &names);
        if let Some(witness) = &mut reference.witness {
            link_witness(witness, &names, symbols);
        }
    }
    for id in &mut report.used_impls {
        rename(id, &names);
    }
    for call in module.qualified_calls.values_mut() {
        if let Some(id) = &mut call.impl_id {
            rename(id, &names);
        }
        for id in &mut call.impl_candidates {
            rename(id, &names);
        }
        if let Some(witness_id) = call
            .identity
            .as_mut()
            .and_then(|identity| identity.witness_id.as_mut())
        {
            rename(witness_id, &names);
        }
    }
    for id in module
        .impl_registry_duplicates
        .iter_mut()
        .chain(&mut module.impl_registry_unresolved)
    {
        rename(id, &names);
    }
    for (ids, exprs) in module
        .functions
        .iter_mut()
        .map(|function| (&mut function.dict_ref_ids, &mut function.exprs))
        .chain(
            module
                .active_patterns
                .iter_mut()
                .map(|pattern| (&mut pattern.dict_ref_ids, &mut pattern.exprs)),
        )
    {
        for id in ids.iter_mut().chain(
            exprs
                .iter_mut()
                .flat_map(|expr| expr.dict_ref_ids.iter_mut()),
        ) {
            *id += offset;
        }
    }
}

fn merge_source_reports(
    modules: &[SourceModuleInput<'_>],
    mut checked: Vec<TypecheckReport>,
    entry_index: usize,
    initialization_order: &[usize],
) -> TypecheckReport {
    let bindings = initialization_order
        .iter()
        .flat_map(|&index| std::mem::take(&mut checked[index].mir.module_bindings))
        .collect();
    let mut reports = modules.iter().zip(checked).collect::<Vec<_>>();
    let (_, mut entry) = reports.swap_remove(entry_index);
    for (source, report) in reports {
        let start = entry.violations.len();
        entry.violation_modules.extend(
            (start..start + report.violations.len())
                .map(|index| (index, source.module_path.to_owned())),
        );
        entry.violations.extend(report.violations);
        entry.functions.extend(report.functions);
        entry.dsl_export_types.extend(report.dsl_export_types);
        entry.constraints.extend(report.constraints);
        entry.used_impls.extend(report.used_impls);
        entry
            .required_package_code
            .extend(report.required_package_code);
        entry
            .dependency_reexports
            .functions
            .extend(report.dependency_reexports.functions);
        entry
            .dependency_reexports
            .values
            .extend(report.dependency_reexports.values);
        entry
            .dependency_reexports
            .types
            .extend(report.dependency_reexports.types);
        entry
            .dependency_reexports
            .traits
            .extend(report.dependency_reexports.traits);
        entry.mir.functions.extend(report.mir.functions);
        entry.mir.externs.extend(report.mir.externs);
        entry
            .mir
            .sync_owner_types
            .extend(report.mir.sync_owner_types);
        entry.mir.sync_owner_types.sort_unstable();
        entry.mir.sync_owner_types.dedup();
        entry.local_references.extend(report.local_references);
        for declaration in report.mir.c_structs {
            if !entry.mir.c_structs.contains(&declaration) {
                entry.mir.c_structs.push(declaration);
            }
        }
        for sum in report.mir.sum_types {
            if !entry
                .mir
                .sum_types
                .iter()
                .any(|existing| existing.name == sum.name)
            {
                entry.mir.sum_types.push(sum);
            }
        }
        entry.mir.qualified_calls.extend(report.mir.qualified_calls);
        entry.mir.dict_refs.extend(report.mir.dict_refs);
        for (id, implementation) in report.mir.impls {
            if implementation.span.is_some() || !entry.mir.impls.contains_key(&id) {
                entry.mir.impls.insert(id, implementation);
            }
        }
        entry
            .mir
            .impl_registry_duplicates
            .extend(report.mir.impl_registry_duplicates);
        entry
            .mir
            .impl_registry_unresolved
            .extend(report.mir.impl_registry_unresolved);
    }
    entry.mir.dict_refs.sort_by_key(|reference| reference.id);
    entry.qualified_call_table = entry.mir.qualified_calls.clone();
    entry.mir.module_bindings = bindings;
    entry.mir.rebuild_module_init();
    if entry
        .violations
        .iter()
        .any(|violation| !violation.is_warning())
    {
        entry.status = TypecheckStatus::Partial;
    }
    entry
}

fn source_callable_import_aliases<T: Clone>(
    module: &Module,
    linked_public_names: &HashMap<String, T>,
) -> HashMap<String, T> {
    let mut aliases = HashMap::new();
    let mut register = |path: &ModulePath, item: &Ident, alias: Option<&Ident>| {
        let owner = normalize_entry_import_path(&path.render());
        let canonical = format!("{owner}.{}", item.name);
        if let Some(linked) = linked_public_names.get(&canonical) {
            aliases.insert(alias.unwrap_or(item).name.clone(), linked.clone());
        }
    };
    for use_decl in &module.uses {
        match &use_decl.tree {
            UseTree::Item { path, item, alias } => {
                register(path, item, alias.as_ref());
            }
            UseTree::Brace { path, items } | UseTree::StaticItems { path, items } => {
                for item in items
                    .iter()
                    .filter(|item| !item.glob && item.nested.is_empty())
                {
                    if let Some(name) = item.name.as_ref() {
                        register(path, name, item.alias.as_ref());
                    }
                }
            }
            UseTree::Path { .. } => {}
        }
    }
    aliases
}

pub fn resolve_source_module_path(
    current_module: &str,
    path: &ModulePath,
) -> Option<String> {
    match path {
        ModulePath::Root { segments } => Some(
            segments
                .iter()
                .map(|segment| segment.name.as_str())
                .collect::<Vec<_>>()
                .join("."),
        ),
        ModulePath::Relative { head, segments } => {
            let mut resolved = current_module
                .split('.')
                .filter(|segment| !segment.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>();
            match head {
                RelativeHead::Self_ => {}
                RelativeHead::Super(depth) => {
                    let depth = usize::try_from(*depth).ok()?;
                    if depth >= resolved.len() {
                        return None;
                    }
                    resolved.truncate(resolved.len() - depth);
                }
                RelativeHead::PlainIdent(ident) if ident.name == "package" => resolved.clear(),
                RelativeHead::PlainIdent(_) => return None,
            }
            resolved.extend(segments.iter().map(|segment| segment.name.clone()));
            Some(resolved.join("."))
        }
    }
}

fn source_type_decl_name(decl: &Decl) -> Option<&str> {
    match &decl.kind {
        DeclKind::Type { decl } => Some(&decl.name.name),
        DeclKind::Struct(decl) => Some(&decl.name.name),
        DeclKind::Enum(decl) => Some(&decl.name.name),
        _ => None,
    }
}

fn qualify_source_scheme(scheme: &mut Scheme, module_path: &str, public_types: &HashSet<String>) {
    qualify_source_type(&mut scheme.ty, module_path, public_types);
    for ty in scheme.constraints.values_mut() {
        qualify_source_type(ty, module_path, public_types);
    }
    for obligation in &mut scheme.trait_obligations {
        qualify_source_type(&mut obligation.target_ty, module_path, public_types);
        for argument in &mut obligation.arguments {
            qualify_source_type(argument, module_path, public_types);
        }
        for associated in obligation.associated_types.values_mut() {
            qualify_source_type(associated, module_path, public_types);
        }
    }
}

fn qualify_source_type(ty: &mut Type, module_path: &str, public_types: &HashSet<String>) {
    match ty {
        Type::Var(_) | Type::Builtin(_) | Type::Bound { .. } => {}
        Type::Forall { body, .. } => qualify_source_type(body, module_path, public_types),
        Type::Arrow {
            parameters, result, ..
        } => {
            for parameter in parameters {
                qualify_source_type(parameter, module_path, public_types);
            }
            qualify_source_type(result, module_path, public_types);
        }
        Type::App {
            constructor,
            arguments,
        } => {
            if public_types.contains(constructor.as_str()) {
                *constructor = format!("{module_path}.{constructor}").into();
            }
            for argument in arguments {
                qualify_source_type(argument, module_path, public_types);
            }
        }
        Type::ExecutionGraph(graph) => {
            qualify_source_type(&mut graph.input, module_path, public_types);
            qualify_source_type(&mut graph.output, module_path, public_types);
        }
        Type::PlanBuilder(builder) => {
            qualify_source_type(&mut builder.input, module_path, public_types);
        }
        Type::Future { output, .. } => qualify_source_type(output, module_path, public_types),
        Type::Record { fields } => {
            for field in fields.values_mut() {
                qualify_source_type(field, module_path, public_types);
            }
        }
        Type::Slice { element } | Type::FixedArray { element, .. } => {
            qualify_source_type(element, module_path, public_types)
        }
        Type::Ref { target, .. } => qualify_source_type(target, module_path, public_types),
    }
}

fn referenced_source_modules(
    source: &SourceModuleInput<'_>,
    reexports: &SourceReexports,
) -> HashSet<String> {
    let mut allowed = HashSet::new();
    allowed.insert(source.module_path.to_owned());
    for use_decl in &source.module.uses {
        let path = match &use_decl.tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => path,
        };
        if let Some(target) = resolve_source_module_path(source.module_path, path) {
            allowed.insert(target);
        }
    }
    // Include reexport owners so cross-module aliases stay visible without pulling unrelated modules.
    for (spelling, target) in &reexports.items {
        if let Some((owner, _)) = spelling.rsplit_once('.') {
            if allowed.contains(owner) {
                if let Some((target_owner, _)) = target.rsplit_once('.') {
                    allowed.insert(target_owner.to_owned());
                }
            }
        }
    }
    allowed
}

fn is_public_name_in_modules(
    name: &str,
    allowed_modules: &HashSet<String>,
    reexports: &SourceReexports,
) -> bool {
    if reexports.items.contains_key(name) {
        return true;
    }
    name.rsplit_once('.')
        .is_some_and(|(owner, _)| allowed_modules.contains(owner))
}

fn relative_source_import_bindings(
    source: &SourceModuleInput<'_>,
    imports: &[ImportedAllocationBinding],
) -> Vec<ImportedAllocationBinding> {
    let mut aliases = BTreeMap::new();
    for use_decl in &source.module.uses {
        let path = match &use_decl.tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => path,
        };
        let Some(canonical_owner) = resolve_source_module_path(source.module_path, path) else {
            continue;
        };
        let rendered_owner = normalize_entry_import_path(&path.render());
        for import in imports {
            if let Some(member) = import
                .public_name
                .strip_prefix(&format!("{canonical_owner}."))
            {
                let mut alias = import.clone();
                alias.public_name = source_visible_name(format!("{rendered_owner}.{member}"));
                aliases.insert(alias.public_name.clone(), alias);
            }
        }
    }
    aliases.into_values().collect()
}

// Use syntactic dependencies to order type collection. Diagnose cycles after determining evaluation paths.
fn source_initialization_order(
    modules: &[SourceModuleInput<'_>],
    reexports: &SourceReexports,
) -> Vec<usize> {
    let known = modules
        .iter()
        .map(|source| source.module_path.to_string())
        .collect::<HashSet<_>>();
    let mut edges = BTreeMap::<String, BTreeSet<String>>::new();
    for source in modules {
        let mut namespaces = HashMap::new();
        let mut items = HashMap::new();
        for use_decl in &source.module.uses {
            match &use_decl.tree {
                UseTree::Path { path, alias } => {
                    if let Some(target) = resolve_source_module_path(source.module_path, path) {
                        if let Some(local) = alias
                            .as_ref()
                            .map(|id| id.name.as_str())
                            .or_else(|| target.rsplit('.').next())
                        {
                            namespaces.insert(local.to_owned(), target);
                        }
                    }
                }
                UseTree::Item { path, item, alias } => {
                    if let Some(target) = resolve_source_module_path(source.module_path, path) {
                        items.insert(
                            alias.as_ref().unwrap_or(item).name.clone(),
                            format!("{target}.{}", item.name),
                        );
                    }
                }
                UseTree::Brace {
                    path,
                    items: members,
                }
                | UseTree::StaticItems {
                    path,
                    items: members,
                } => {
                    if let Some(target) = resolve_source_module_path(source.module_path, path) {
                        for member in members {
                            if let Some(name) = member.static_leaf_name() {
                                items.insert(
                                    member.alias.as_ref().unwrap_or(name).name.clone(),
                                    format!("{target}.{}", name.name),
                                );
                            }
                        }
                    }
                }
            }
        }
        let entry = edges.entry(source.module_path.to_string()).or_default();
        for decl in &source.module.decls {
            let initializer = match &decl.kind {
                DeclKind::Let { value, .. }
                | DeclKind::Var { value, .. }
                | DeclKind::Const { value, .. } => value,
                _ => continue,
            };
            visit_expr(initializer, &mut |expr| {
                let Some(rendered) = render_qualified_access(expr) else {
                    return;
                };
                let (head, tail) = rendered.split_once('.').unwrap_or((&rendered, ""));
                let qualified = if let Some(root) = rendered.strip_prefix("::") {
                    root.to_owned()
                } else if let Some(item) = items.get(head) {
                    item.clone()
                } else if let Some(namespace) = namespaces.get(head).filter(|_| !tail.is_empty()) {
                    format!("{namespace}.{tail}")
                } else {
                    return;
                };
                let origin = reexports.items.get(&qualified).unwrap_or(&qualified);
                if let Some((owner, _)) = origin.rsplit_once('.') {
                    if owner != source.module_path && known.contains(owner) {
                        entry.insert(owner.to_owned());
                    }
                }
            });
        }
    }

    fn visit(
        node: &str,
        edges: &BTreeMap<String, BTreeSet<String>>,
        seen: &mut HashSet<String>,
        order: &mut Vec<String>,
    ) {
        if seen.insert(node.to_string()) {
            for target in &edges[node] {
                visit(target, edges, seen, order);
            }
            order.push(node.to_string());
        }
    }

    let positions = modules
        .iter()
        .enumerate()
        .map(|(index, source)| (source.module_path, index))
        .collect::<HashMap<_, _>>();
    let mut seen = HashSet::new();
    let mut order = Vec::new();
    for source in modules {
        visit(source.module_path, &edges, &mut seen, &mut order);
    }
    order.iter().map(|path| positions[path.as_str()]).collect()
}
