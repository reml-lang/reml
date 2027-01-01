//! 依存先の型を定義元の名前空間で解決する。

use super::super::source_modules::embedded;
use super::super::{register_scoped_type_decls, stdlib_surface, TypeEnv};
use crate::parser::ast::{
    Decl, DeclKind, Function, Ident, TypeAnnot, TypeArrayLength, TypeDeclBody,
    TypeDeclVariantPayload, TypeKind, TypeRecordField, TypeUnionVariant, VariantPayload,
    Visibility, WherePredicate,
};
use crate::parser::ParserDriver;
use crate::typeck::trait_artifact::{
    artifact_source_paths, package_code_symbol, portable_dependency_default,
    TraitArtifactExportError,
};
use reml_contracts::stdlib::{v3 as library_contract, StdlibCategory};
use reml_contracts::trait_environment::{PackageTypeDeclaration, TraitEnvironmentArtifact};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Default)]
pub(super) struct PackageTypes {
    pub(super) declarations: Vec<Decl>,
    names: BTreeMap<String, BTreeMap<String, String>>,
    symbols: BTreeMap<String, (String, bool)>,
    dependencies: BTreeMap<String, BTreeSet<String>>,
    provider_packages: BTreeSet<String>,
    pub(super) required_embedded_modules: HashSet<&'static str>,
}

impl PackageTypes {
    pub(super) fn from_artifacts(
        artifacts: &[TraitEnvironmentArtifact],
    ) -> Result<Self, TraitArtifactExportError> {
        let mut types = Self {
            required_embedded_modules: embedded::modules_in_artifacts(artifacts),
            ..Self::default()
        };
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            types.dependencies.insert(
                package_id.clone(),
                artifact
                    .dependency_package_identities
                    .iter()
                    .cloned()
                    .collect(),
            );
            let names = types.names.entry(package_id.clone()).or_default();
            names.extend(embedded::type_paths().map(|path| (path.clone(), path)));
            for entry in &artifact.type_declarations {
                let path = format!("{}.{}", entry.module_path, entry.name);
                let symbol = package_code_symbol(&artifact.package, &path);
                types
                    .symbols
                    .insert(symbol.clone(), (package_id.clone(), entry.is_public));
                names.insert(path, symbol);
            }
            if library_contract::provider_contract(&artifact.package.name).is_some() {
                types
                    .provider_packages
                    .insert(artifact.package.name.clone());
                for member in library_contract::provider_members(&artifact.package.name)
                    .iter()
                    .filter(|member| member.category == StdlibCategory::Type)
                {
                    names
                        .entry(format!("{}.{}", member.module_path, member.name))
                        .or_insert_with(|| member.binding_path.clone());
                }
            }
        }
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            for alias in &artifact.public_type_aliases {
                let origin = alias
                    .definition_package_id
                    .as_deref()
                    .unwrap_or(&package_id);
                let path = alias.definition_path();
                let canonical = if alias.is_builtin() {
                    path
                } else {
                    types
                        .names
                        .get(origin)
                        .and_then(|names| names.get(&path))
                        .cloned()
                        .ok_or_else(|| {
                            TraitArtifactExportError::InvalidImportedContract(format!(
                                "public type reexport target: {origin} {path}"
                            ))
                        })?
                };
                types
                    .names
                    .entry(package_id.clone())
                    .or_default()
                    .insert(format!("{}.{}", alias.module_path, alias.name), canonical);
            }
        }
        for artifact in artifacts {
            let package_id = artifact.package.canonical_id();
            for entry in &artifact.type_declarations {
                let mut declaration = parse_declaration(entry)?;
                declaration.visibility = if entry.is_public {
                    Visibility::Public
                } else {
                    Visibility::Private
                };
                let path = format!("{}.{}", entry.module_path, entry.name);
                let canonical = types.names[&package_id][&path].clone();
                types.qualify_declaration(
                    &package_id,
                    &entry.module_path,
                    &mut declaration,
                    canonical,
                );
                types.declarations.push(declaration);
            }
        }
        Ok(types)
    }

    pub(super) fn name(&self, package_id: &str, module_path: &str, name: &str) -> Option<&str> {
        let name = if name.contains("::") {
            std::borrow::Cow::Owned(name.replace("::", "."))
        } else {
            std::borrow::Cow::Borrowed(name)
        };
        if let Some(names) = self.names.get(package_id) {
            // 標準と同じ名前のモジュールの型は、公開資料に `package.base.x.T` と書かれている。
            let path = name.strip_prefix("package.").unwrap_or(&name);
            if let Some(visible) = names
                .get(path)
                .or_else(|| names.get(&format!("{module_path}.{name}")))
            {
                return Some(visible);
            }
        }
        let (symbol, (owner, is_public)) = self.symbols.get_key_value(name.as_ref())?;
        (owner == package_id
            || *is_public
                && self
                    .dependencies
                    .get(package_id)
                    .is_some_and(|deps| deps.contains(owner)))
        .then_some(symbol.as_str())
    }

    pub(super) fn register(&self, env: &mut TypeEnv, visible: &HashMap<String, String>) {
        register_scoped_type_decls(&self.declarations, env);
        for name in self.symbols.keys() {
            env.mark_package_type_symbol(name);
        }
        env.import_type_reexports(visible);
        env.import_type_constructor_reexports(visible);
    }

    pub(super) fn register_provider_type_declarations(&self, env: &mut TypeEnv) {
        for contract in self
            .provider_packages
            .iter()
            .filter_map(|name| library_contract::provider_contract(name))
        {
            stdlib_surface::types::apply_contract_types(env, Default::default(), contract);
        }
    }

    fn qualify_declaration(
        &self,
        package_id: &str,
        module_path: &str,
        declaration: &mut Decl,
        canonical: String,
    ) {
        rewrite_declaration_types(declaration, |name| {
            self.name(package_id, module_path, name).map(str::to_owned)
        });
        match &mut declaration.kind {
            DeclKind::Type { decl } => decl.name.name = canonical,
            DeclKind::Struct(decl) => decl.name.name = canonical,
            DeclKind::Enum(decl) => decl.name.name = canonical,
            _ => unreachable!("型宣言の形式は読み込み時に検証済み"),
        }
    }

    pub(super) fn qualify_function(
        &self,
        package_id: &str,
        module_path: &str,
        function: &mut Function,
    ) {
        rewrite_function_types(function, |name| {
            self.name(package_id, module_path, name).map(str::to_owned)
        });
    }

    pub(super) fn qualify_value(
        &self,
        package_id: &str,
        module_path: &str,
        parameters: &[String],
        annotation: &mut TypeAnnot,
    ) {
        rewrite_annotation(annotation, &mut |name| {
            if !parameters.contains(&name.name) {
                if let Some(canonical) = self.name(package_id, module_path, &name.name) {
                    name.name = canonical.to_owned();
                }
            }
        });
    }
}

pub(in crate::typeck) fn rewrite_declaration_types(
    declaration: &mut Decl,
    resolve: impl Fn(&str) -> Option<String>,
) {
    rewrite_declaration_types_with_lengths(declaration, resolve, &mut |_| {});
}

pub(in crate::typeck) fn rewrite_declaration_types_with_lengths(
    declaration: &mut Decl,
    resolve: impl Fn(&str) -> Option<String>,
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    let generics = match &declaration.kind {
        DeclKind::Type { decl } => &decl.generics,
        DeclKind::Struct(decl) => &decl.generics,
        DeclKind::Enum(decl) => &decl.generics,
        _ => return,
    };
    let generics = generics
        .iter()
        .map(|parameter| parameter.name.clone())
        .collect::<HashSet<_>>();
    let mut qualify = |name: &mut Ident| {
        if !generics.contains(&name.name) {
            if let Some(canonical) = resolve(&name.name) {
                name.name = canonical;
            }
        }
    };
    match &mut declaration.kind {
        DeclKind::Type { decl } => match &mut decl.body {
            Some(TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty }) => {
                rewrite_annotation_with_lengths(ty, &mut qualify, lengths)
            }
            Some(TypeDeclBody::Sum { variants }) => {
                for variant in variants {
                    match &mut variant.payload {
                        Some(TypeDeclVariantPayload::Tuple { elements }) => {
                            for element in elements {
                                rewrite_annotation_with_lengths(
                                    &mut element.ty,
                                    &mut qualify,
                                    lengths,
                                );
                            }
                        }
                        Some(TypeDeclVariantPayload::Record { fields, .. }) => {
                            rewrite_fields(fields, &mut qualify, lengths)
                        }
                        None => {}
                    }
                }
            }
            None => {}
        },
        DeclKind::Struct(decl) => {
            rewrite_fields(&mut decl.fields, &mut qualify, lengths);
        }
        DeclKind::Enum(decl) => {
            for variant in &mut decl.variants {
                match &mut variant.payload {
                    Some(VariantPayload::Tuple { elements }) => {
                        for element in elements {
                            rewrite_annotation_with_lengths(&mut element.ty, &mut qualify, lengths);
                        }
                    }
                    Some(VariantPayload::Record { fields }) => {
                        rewrite_fields(fields, &mut qualify, lengths)
                    }
                    None => {}
                }
            }
        }
        _ => unreachable!("型宣言の形式は読み込み時に検証済み"),
    }
}

pub(in crate::typeck) fn rewrite_function_types(
    function: &mut Function,
    resolve: impl Fn(&str) -> Option<String>,
) {
    rewrite_function_types_with_lengths(function, resolve, &mut |_| {});
}

pub(in crate::typeck) fn rewrite_function_types_with_lengths(
    function: &mut Function,
    resolve: impl Fn(&str) -> Option<String>,
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    let generics = function
        .generics
        .iter()
        .map(|parameter| parameter.name.as_str())
        .collect::<HashSet<_>>();
    let mut qualify = |name: &mut Ident| {
        if !generics.contains(name.name.as_str()) {
            if let Some(canonical) = resolve(&name.name) {
                name.name = canonical;
            }
        }
    };
    for parameter in &mut function.params {
        if let Some(ty) = &mut parameter.type_annotation {
            rewrite_annotation_with_lengths(ty, &mut qualify, lengths);
        }
    }
    if let Some(ty) = &mut function.ret_type {
        rewrite_annotation_with_lengths(ty, &mut qualify, lengths);
    }
    for predicate in &mut function.where_clause {
        let traits = match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                rewrite_annotation_with_lengths(target, &mut qualify, lengths);
                bounds.as_mut_slice()
            }
            WherePredicate::Trait { trait_ref } => std::slice::from_mut(trait_ref),
        };
        for bound in traits {
            for argument in &mut bound.args {
                rewrite_annotation_with_lengths(argument, &mut qualify, lengths);
            }
        }
    }
}

pub(in crate::typeck) fn parse_declaration(
    entry: &PackageTypeDeclaration,
) -> Result<Decl, TraitArtifactExportError> {
    let parsed = ParserDriver::parse_with_type_syntax(
        &artifact_source_paths(entry.declaration.clone()),
        entry.type_syntax,
    );
    parsed
        .value
        .filter(|module| {
            parsed.diagnostics.is_empty()
                && module.header.is_none()
                && module.uses.is_empty()
                && module.functions.is_empty()
                && module.exprs.is_empty()
                && module.decls.len() == 1
                && module.decls[0].attrs.is_empty()
                && match &module.decls[0].kind {
                    DeclKind::Type { decl } => decl.name.name == entry.name,
                    DeclKind::Struct(decl) => decl.name.name == entry.name,
                    DeclKind::Enum(decl) => decl.name.name == entry.name,
                    _ => false,
                }
        })
        .and_then(|mut module| module.decls.pop())
        .ok_or_else(|| {
            TraitArtifactExportError::InvalidImportedContract(format!(
                "invalid package type declaration: {}.{}",
                entry.module_path, entry.name,
            ))
        })
}

fn rewrite_fields(
    fields: &mut [TypeRecordField],
    qualify: &mut dyn FnMut(&mut Ident),
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    for field in fields {
        rewrite_annotation_with_lengths(&mut field.ty, qualify, lengths);
        if field
            .default_expr
            .as_ref()
            .is_some_and(|expr| !portable_dependency_default(expr))
        {
            field.default_expr = None;
        }
    }
}

pub(in crate::typeck::driver) fn rewrite_annotation(
    annotation: &mut TypeAnnot,
    qualify: &mut dyn FnMut(&mut Ident),
) {
    rewrite_annotation_with_lengths(annotation, qualify, &mut |_| {});
}

pub(in crate::typeck) fn rewrite_annotation_with_lengths(
    annotation: &mut TypeAnnot,
    qualify: &mut dyn FnMut(&mut Ident),
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    match &mut annotation.kind {
        TypeKind::Ident { name } => qualify(name),
        TypeKind::Literal { .. } => {}
        TypeKind::App { callee, args } => {
            qualify(callee);
            for argument in args {
                rewrite_annotation_with_lengths(argument, qualify, lengths);
            }
        }
        TypeKind::Projection {
            self_type,
            trait_ref,
            ..
        }
        | TypeKind::WitnessProjection {
            self_type,
            trait_ref,
            ..
        } => {
            rewrite_annotation_with_lengths(self_type, qualify, lengths);
            for argument in &mut trait_ref.args {
                rewrite_annotation_with_lengths(argument, qualify, lengths);
            }
        }
        TypeKind::Array { element, length } => {
            if let crate::parser::ast::TypeArrayLengthKind::Projection { projection } =
                &mut length.kind
            {
                rewrite_annotation_with_lengths(projection, qualify, lengths);
            }
            lengths(length);
            rewrite_annotation_with_lengths(element, qualify, lengths);
        }
        TypeKind::Slice { element } => rewrite_annotation_with_lengths(element, qualify, lengths),
        TypeKind::Tuple { elements } => {
            for element in elements {
                rewrite_annotation_with_lengths(&mut element.ty, qualify, lengths);
            }
        }
        TypeKind::Record { fields } => rewrite_fields(fields, qualify, lengths),
        TypeKind::Ref { target, .. } => rewrite_annotation_with_lengths(target, qualify, lengths),
        TypeKind::Fn {
            generics,
            params,
            ret,
            ..
        } => {
            let qualify = &mut |name: &mut Ident| {
                if !generics.iter().any(|parameter| parameter.name == name.name) {
                    qualify(name);
                }
            };
            for parameter in params {
                rewrite_annotation_with_lengths(parameter, qualify, lengths);
            }
            rewrite_annotation_with_lengths(ret, qualify, lengths);
        }
        TypeKind::Union { variants } => {
            for variant in variants {
                if let TypeUnionVariant::Type { ty } = variant {
                    rewrite_annotation_with_lengths(ty, qualify, lengths);
                }
            }
        }
    }
}
