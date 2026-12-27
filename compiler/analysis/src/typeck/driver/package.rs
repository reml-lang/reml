//! Resolves package trait imports and publishes artifacts.
//!
//! Keeps resolved dependencies in local state. Builds an artifact only after checking publication eligibility.
use super::super::trait_artifact::{self, TraitArtifactExportError, TraitArtifactFingerprints};
use super::{
    expand_trait_default_methods, model_identity_from_artifact, trait_defaults::MethodBodies,
    CurrentPackageContext,
    LockedPackageArtifact, PackageTypecheckOutput, ResolvedPackageContext, SourceTypeImports,
    TypecheckDriver, TypecheckReport,
};
use crate::parser::ast::{Module, TraitDecl};
use crate::parser::path_syntax::PathSyntaxNode;
use crate::typeck::{traits::model::TraitIdentity, TypecheckConfig};
use reml_contracts::trait_environment::{
    merge_trait_environments, resolve_trait_artifact_graph, PackageIdentity, PackageResolutionLock,
    TraitEnvironmentArtifact, TraitEnvironmentSnapshot,
};
use std::borrow::Cow;
use std::collections::HashMap;

mod items;
mod types;
pub(super) use items::PackageItemImports;
pub(super) use items::SourceDependencyReexports;
pub(super) use types::rewrite_annotation;
pub(in crate::typeck) use types::{
    parse_declaration as parse_package_type_declaration, rewrite_annotation_with_lengths,
    rewrite_declaration_types, rewrite_declaration_types_with_lengths,
    rewrite_function_types_with_lengths,
};

impl TypecheckDriver {
    pub fn infer_package_module(
        module: Option<&Module>,
        config: &TypecheckConfig,
        package: PackageIdentity,
        module_path: &str,
        fingerprints: TraitArtifactFingerprints,
        dependencies: &[TraitEnvironmentArtifact],
    ) -> Result<PackageTypecheckOutput, TraitArtifactExportError> {
        let snapshot = merge_trait_environments(dependencies)?;
        let traits = trait_artifact::imported_trait_declarations(&snapshot)?;
        let imports = PackageImports {
            snapshot,
            traits,
            identities: HashMap::new(),
            items: PackageItemImports::default(),
        };
        let context = PackageArtifactContext {
            package: Cow::Owned(package),
            module_path,
            fingerprints,
        };
        let (expanded, report) = imports.check(module, config, &context, false);
        finish_package(
            expanded.as_ref(),
            report,
            &imports.snapshot,
            context,
            || dependencies.to_vec(),
        )
    }

    pub fn infer_package_module_from_lock(
        module: Option<&Module>,
        config: &TypecheckConfig,
        lock: &PackageResolutionLock,
        module_path: &str,
        fingerprints: TraitArtifactFingerprints,
        available_artifacts: &[TraitEnvironmentArtifact],
    ) -> Result<PackageTypecheckOutput, TraitArtifactExportError> {
        Self::infer_package_module_from_lock_with_path_syntax(
            module,
            config,
            lock,
            module_path,
            fingerprints,
            available_artifacts,
            &[],
        )
    }

    /// Resolves source-authored dependency imports against the verified lock.
    pub fn infer_package_module_from_lock_with_path_syntax(
        module: Option<&Module>,
        config: &TypecheckConfig,
        lock: &PackageResolutionLock,
        module_path: &str,
        fingerprints: TraitArtifactFingerprints,
        available_artifacts: &[TraitEnvironmentArtifact],
        path_syntax: &[PathSyntaxNode],
    ) -> Result<PackageTypecheckOutput, TraitArtifactExportError> {
        let dependencies = resolve_trait_artifact_graph(lock, available_artifacts)?;
        let snapshot = merge_trait_environments(&dependencies)?;
        let (traits, identities) = imported_traits_from_lock(lock, &dependencies)?;
        let items =
            PackageItemImports::resolve(module, path_syntax, lock, module_path, &dependencies)?;
        let imports = PackageImports {
            snapshot,
            traits,
            identities,
            items,
        };
        let context = PackageArtifactContext {
            package: Cow::Borrowed(&lock.root),
            module_path,
            fingerprints,
        };
        let (expanded, mut report) = imports.check(module, config, &context, true);
        report.resolved_package = Some(Box::new(resolved_package_context(
            lock,
            &imports.snapshot,
            &dependencies,
        )));
        finish_package(
            expanded.as_ref(),
            report,
            &imports.snapshot,
            context,
            || dependencies,
        )
    }
}

pub(super) fn resolved_package_context(
    lock: &PackageResolutionLock,
    snapshot: &TraitEnvironmentSnapshot,
    dependencies: &[TraitEnvironmentArtifact],
) -> ResolvedPackageContext {
    let hashes = lock
        .packages
        .iter()
        .map(|node| (node.identity.canonical_id(), &node.artifact_sha256))
        .collect::<HashMap<_, _>>();
    ResolvedPackageContext {
        identity: lock.root.clone(),
        dependencies: snapshot.clone(),
        link_order: dependencies
            .iter()
            .map(|artifact| {
                let package_id = artifact.package.canonical_id();
                LockedPackageArtifact {
                    environment_sha256: hashes[&package_id].clone(),
                    package_id,
                }
            })
            .collect(),
    }
}

/// Dependency trait environment used only during checking, independent of inference state and published artifacts.
struct PackageImports {
    snapshot: TraitEnvironmentSnapshot,
    traits: Vec<TraitDecl>,
    identities: HashMap<String, TraitIdentity>,
    items: PackageItemImports,
}
struct PackageArtifactContext<'a> {
    package: Cow<'a, PackageIdentity>,
    module_path: &'a str,
    fingerprints: TraitArtifactFingerprints,
}
impl PackageImports {
    fn check(
        &self,
        module: Option<&Module>,
        config: &TypecheckConfig,
        context: &PackageArtifactContext<'_>,
        diagnose_dependency_overlaps: bool,
    ) -> (Option<Module>, TypecheckReport) {
        let mut traits = self.traits.clone();
        let mut identities = self.identities.clone();
        self.items.extend_traits(&mut traits, &mut identities);
        let expanded = module.map(|module| {
            expand_trait_default_methods(module, &traits, MethodBodies::published_by(config, false))
        });
        let current_package_id = context.package.canonical_id();
        let mut report = match expanded.as_ref() {
            Some(module) => TypecheckDriver::infer_module_from_ast(
                module,
                config,
                Some(&self.snapshot),
                &traits,
                &identities,
                &[],
                SourceTypeImports {
                    package_items: Some(&self.items),
                    ..SourceTypeImports::default()
                },
                Some(CurrentPackageContext {
                    package_id: current_package_id.as_str(),
                    module_path: context.module_path,
                    diagnose_dependency_overlaps,
                }),
            ),
            None => TypecheckDriver::infer_module(None, config),
        };
        self.items.link(&mut report);
        (expanded, report)
    }
}

fn finish_package(
    module: Option<&Module>,
    report: TypecheckReport,
    snapshot: &TraitEnvironmentSnapshot,
    context: PackageArtifactContext<'_>,
    dependencies: impl FnOnce() -> Vec<TraitEnvironmentArtifact>,
) -> Result<PackageTypecheckOutput, TraitArtifactExportError> {
    if !report.can_publish_mir() {
        return Ok(PackageTypecheckOutput {
            report,
            artifact: None,
            environment: None,
        });
    }
    let Some(module) = module else {
        return Ok(PackageTypecheckOutput {
            report,
            artifact: None,
            environment: None,
        });
    };
    let artifact = trait_artifact::export_checked_trait_environment(
        module,
        &report,
        context.package.into_owned(),
        context.module_path,
        context.fingerprints,
        None,
        Some(snapshot),
    )?;
    let mut complete = dependencies();
    complete.push(artifact.clone());
    let environment = merge_trait_environments(&complete)?;
    Ok(PackageTypecheckOutput {
        report,
        artifact: Some(artifact),
        environment: Some(environment),
    })
}

pub(super) fn imported_traits_from_lock(
    lock: &PackageResolutionLock,
    dependencies: &[TraitEnvironmentArtifact],
) -> Result<
    (Vec<TraitDecl>, HashMap<String, TraitIdentity>),
    trait_artifact::TraitArtifactExportError,
> {
    let mut public_counts = HashMap::<&str, usize>::new();
    for artifact in dependencies {
        for exported in artifact
            .traits
            .iter()
            .filter(|exported| exported.visibility == "public")
        {
            *public_counts
                .entry(&exported.identity.declaration_name)
                .or_default() += 1;
        }
    }
    let aliases = lock
        .direct_dependencies
        .iter()
        .map(|edge| (edge.package_id.as_str(), edge.import_alias.as_str()))
        .collect::<HashMap<_, _>>();
    let mut declarations = Vec::new();
    let mut identities = HashMap::new();
    for artifact in dependencies {
        let mut local_counts = HashMap::<&str, usize>::new();
        for exported in artifact
            .traits
            .iter()
            .filter(|exported| exported.visibility == "public")
        {
            *local_counts
                .entry(&exported.identity.declaration_name)
                .or_default() += 1;
        }
        let package_id = artifact.package.canonical_id();
        let parsed = trait_artifact::imported_trait_declarations_from_exports(&artifact.traits)?;
        for (exported, declaration) in artifact.traits.iter().zip(parsed) {
            let identity = model_identity_from_artifact(&exported.identity);
            let name = identity.declaration_name.as_str();
            let canonical = trait_artifact::package_trait_symbol(
                &artifact.package,
                &identity.module_path,
                name,
            );
            let mut spellings = vec![canonical.clone(), canonical.replace('.', "::")];
            if exported.visibility == "public" {
                if public_counts.get(name) == Some(&1) {
                    spellings.push(name.to_owned());
                }
                if let Some(alias) = aliases.get(package_id.as_str()) {
                    if local_counts.get(name) == Some(&1) {
                        spellings.push(format!("{alias}::{name}"));
                    }
                }
            }
            spellings.sort();
            spellings.dedup();
            for spelling in spellings {
                let mut declaration = declaration.clone();
                declaration.name.name.clone_from(&spelling);
                declarations.push(declaration);
                if identities
                    .insert(spelling.clone(), identity.clone())
                    .is_some()
                {
                    return Err(
                        trait_artifact::TraitArtifactExportError::InvalidImportedContract(format!(
                            "duplicate package trait alias: {spelling}"
                        )),
                    );
                }
            }
        }
    }
    Ok((declarations, identities))
}
