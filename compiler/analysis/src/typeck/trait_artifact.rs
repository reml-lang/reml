//! Exports the cross-package trait environment of a type-checked module.

use super::dictionary_link::DispatchTemplate;
use super::driver::source_modules::{embedded, nominal_types::SourceTypes};
use super::driver::trait_defaults::{
    method_body_call, method_body_functions, method_body_name, method_parameter_defaults,
    parameter_default_functions, parameter_default_name,
};
use super::driver::{
    evaluated_length, parse_package_type_declaration, render_type_for_artifact,
    rewrite_annotation_with_lengths, rewrite_declaration_types_with_lengths,
    rewrite_function_types_with_lengths,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use reml_analysis_model::TRAIT_WITNESS_SCHEMA;
use reml_contracts::trait_environment::{
    package_default_code_name, CanonicalGoal, CanonicalTypePattern, ImplCodegenFingerprint,
    ImplExport, ImplRequirementExport, ObligationProofBinding, PackageCodeReference,
    PackageDictionaryParameter, PackageFunctionExport, PackageIdentity, PackageMethod, PackageReturnedCallable,
    PackageReturnedCallables, PackageScopedIoBorrows, PackageScopedIoFunction,
    PackageSyncOwnership, PackageTypeDeclaration, TraitAssociatedItemContract,
    TraitAssociatedTypeBound, TraitCodeArtifact, TraitEnvironmentArtifact, TraitEnvironmentError,
    TraitExport, TraitIdentity, TraitItemExport, TraitItemImplementation,
    TraitParameterDefaultExport, TypeConstructorIdentity, TypeSyntaxVersion, ORPHAN_POLICY_VERSION,
    TRAIT_CODE_ARTIFACT_SCHEMA, TRAIT_ENVIRONMENT_SCHEMA, TRAIT_SOLVER_SCHEMA,
};
use sha2::{Digest, Sha256};

use crate::parser::ast::{
    BinaryOp, DeclKind, Expr, ExprKind, Function, FunctionSignature, Ident, ImplDecl, ImplItem, LiteralKind,
    Module, PatternKind, TraitDecl, TraitItem, TraitItemKind, TraitRef, TypeAnnot, TypeArrayLength,
    TypeArrayLengthKind, TypeDeclBody, TypeKind, TypeLiteral, TypeRecordField, TypeTupleElement,
    TypeUnionVariant, UnaryOp, VariantPayload, Visibility, WherePredicate,
};
pub(super) use crate::parser::path_syntax::canonicalize_selection_paths as artifact_source_paths;
use crate::parser::ParserDriver;
use crate::semantics::{
    mir,
    typed::{TypedFunction, TypedModule},
};
use crate::span::Span;

/// パッケージ発行に必要な、ソースモジュールごとの検査済み情報。
#[derive(Debug, Clone)]
pub(crate) struct TraitArtifactModule {
    path: String,
    declarations: Vec<crate::parser::ast::Decl>,
    traits: HashMap<String, super::traits::model::TraitIdentity>,
    types: HashMap<String, String>,
    impl_aliases: HashMap<String, String>,
    implementation_symbols: HashMap<(String, String), String>,
    checked_impl_ids: HashMap<Span, String>,
    shadowed_primitive_types: HashSet<String>,
    comptime_bindings: HashMap<Span, Vec<crate::semantics::typed::TypedComptimeImplementation>>,
    comptime_trait_defaults:
        HashMap<(Span, String), reml_contracts::trait_environment::PackageComptimeValue>,
    checked_symbols: HashMap<Span, String>,
    /// 検査で補った既定メソッドも含む、実行コードを持つ関数の名前。
    function_names: HashSet<String>,
    proof_sites: Vec<TraitProofSite>,
    function_traits: HashMap<String, HashSet<String>>,
    parameter_default_functions: HashMap<String, (PackageFunctionExport, HashSet<String>)>,
    /// 署名にそのまま書ける、トレイトの引数の既定式のソース。
    parameter_default_sources: HashMap<Span, String>,
}

#[derive(Debug, Clone)]
struct TraitProofSite {
    function: String,
    ordinal: usize,
    dict_ref: usize,
    witness: crate::semantics::typed::TraitWitness,
}

impl TraitArtifactModule {
    /// 宣言のソース位置に対応する元のテキストから、引数の既定式を書き写す。
    pub(crate) fn with_source(mut self, source: Option<&str>) -> Self {
        self.parameter_default_sources = self
            .declarations
            .iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::Trait(declaration) => Some(&declaration.items),
                _ => None,
            })
            .flatten()
            .filter_map(|item| match &item.kind {
                TraitItemKind::Function { signature, .. } => Some(&signature.params),
                _ => None,
            })
            .flatten()
            .filter_map(|param| param.default.as_ref())
            .filter(|value| portable_dependency_default(value))
            .filter_map(|value| {
                let text = source?.get(value.span.start as usize..value.span.end as usize)?;
                Some((value.span, text.to_owned()))
            })
            .collect();
        self
    }

    pub(crate) fn new(
        path: &str,
        module: &Module,
        typed: &TypedModule,
        traits: HashMap<String, super::traits::model::TraitIdentity>,
        types: HashMap<String, String>,
        impl_aliases: HashMap<String, String>,
        implementation_symbols: HashMap<(String, String), String>,
        lengths: &HashMap<String, i64>,
        checked_type_shadows: &HashSet<&str>,
    ) -> Self {
        let mut comptime_bindings = HashMap::<_, Vec<_>>::new();
        for binding in &typed.comptime_implementations {
            comptime_bindings
                .entry(binding.implementation_span)
                .or_default()
                .push(binding.clone());
        }
        let shadowed_primitive_types = module
            .decls
            .iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::Type { decl } => Some(decl.name.name.as_str()),
                DeclKind::Struct(decl) => Some(decl.name.name.as_str()),
                DeclKind::Enum(decl) => Some(decl.name.name.as_str()),
                _ => None,
            })
            .filter(|name| crate::primitive_names::builtin_label(name).is_some())
            .chain(checked_type_shadows.iter().copied())
            .map(str::to_owned)
            .collect::<HashSet<_>>();
        let shadowed = |name: &str| shadowed_primitive_types.contains(name);
        let parameter_default_functions =
            export_trait_parameter_default_functions(module, typed, path, &types, lengths);
        Self {
            path: path.to_owned(),
            declarations: module
                .decls
                .iter()
                .filter(|decl| {
                    matches!(
                        decl.kind,
                        DeclKind::Trait(_)
                            | DeclKind::Impl(_)
                            | DeclKind::Type { .. }
                            | DeclKind::Struct(_)
                            | DeclKind::Enum(_)
                    )
                })
                .cloned()
                .map(|mut declaration| {
                    if !lengths.is_empty() {
                        normalize_declaration_array_lengths(&mut declaration, &|name| {
                            lengths.get(name).copied()
                        });
                    }
                    declaration
                })
                .collect(),
            traits,
            types,
            impl_aliases,
            implementation_symbols,
            comptime_bindings,
            checked_impl_ids: module
                .decls
                .iter()
                .filter_map(|decl| {
                    let DeclKind::Impl(implementation) = &decl.kind else {
                        return None;
                    };
                    let reference = implementation.trait_ref.as_ref()?;
                    let identity = super::driver::semantic_impl_id(
                        reference,
                        &render_type_for_artifact(
                            &implementation.target,
                            &implementation.generics,
                            shadowed,
                        ),
                        &implementation.generics,
                        shadowed,
                    );
                    Some((implementation.span, identity))
                })
                .collect(),
            shadowed_primitive_types,
            comptime_trait_defaults: typed.comptime_trait_defaults.clone(),
            checked_symbols: typed
                .functions
                .iter()
                .map(|function| (function.span, function.name.clone()))
                .chain(
                    typed
                        .module_bindings
                        .iter()
                        .map(|binding| (binding.span, binding.name.clone())),
                )
                .collect(),
            function_names: typed
                .functions
                .iter()
                .map(|function| function.name.clone())
                .collect(),
            proof_sites: trait_proof_sites(typed),
            function_traits: module
                .functions
                .iter()
                .filter(|function| function.visibility == Visibility::Public)
                .map(|function| (function.name.name.clone(), function_trait_names(function)))
                .chain(typed.functions.iter().filter_map(|checked| {
                    let (implementation, function) = public_method(module, checked)?;
                    let mut names = function_trait_names(function);
                    names.extend(predicate_trait_names(&implementation.where_clause));
                    Some((checked.name.clone(), names))
                }))
                .collect(),
            parameter_default_functions,
            parameter_default_sources: HashMap::new(),
        }
    }
}

fn trait_proof_sites(typed: &TypedModule) -> Vec<TraitProofSite> {
    typed
        .functions
        .iter()
        .flat_map(|function| {
            function
                .dict_ref_ids
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(ordinal, dict_ref)| {
                    let witness = typed.dict_refs.get(dict_ref)?.witness.as_ref()?.clone();
                    Some(TraitProofSite {
                        function: function.name.clone(),
                        ordinal,
                        dict_ref,
                        witness,
                    })
                })
        })
        .collect()
}

/// 検査済みの関数が、公開型に固有の `impl` で定義した公開項目なら、その宣言を返す。
fn public_method<'a>(
    module: &'a Module,
    checked: &TypedFunction,
) -> Option<(&'a ImplDecl, &'a Function)> {
    if !checked.is_public || !checked.name.starts_with("impl__") {
        return None;
    }
    let found = module.decls.iter().find_map(|decl| {
        let DeclKind::Impl(implementation) = &decl.kind else {
            return None;
        };
        if implementation.trait_ref.is_some() {
            return None;
        }
        implementation.items.iter().find_map(|item| match item {
            // 既定式の実行コードも同じ範囲を持つので、名前も照合する。
            ImplItem::Function(function)
                if function.span == checked.span
                    && checked.name.ends_with(&format!("__{}", function.name.name)) =>
            {
                Some((implementation, function))
            }
            _ => None,
        })
    })?;
    let owner = method_owner(found.0);
    module
        .decls
        .iter()
        .any(|decl| {
            decl.visibility == Visibility::Public
                && match &decl.kind {
                    DeclKind::Type { decl } => decl.name.name == owner,
                    DeclKind::Struct(decl) => decl.name.name == owner,
                    DeclKind::Enum(decl) => decl.name.name == owner,
                    _ => false,
                }
        })
        .then_some(found)
}

fn method_owner(implementation: &ImplDecl) -> String {
    let target = implementation.target.render();
    target.split('<').next().unwrap_or(&target).to_owned()
}

/// 固有の `impl` の項目を、`Self` を含まない単独の関数の宣言にする。
fn standalone_method(
    implementation: &ImplDecl,
    function: &Function,
    type_names: &HashMap<String, String>,
    lengths: &HashMap<String, i64>,
) -> Function {
    let generics = &implementation.generics;
    let mut names = HashMap::<String, String>::new();
    let resolve = |annotation: &TypeAnnot, names: &HashMap<String, String>| {
        let mut annotation = annotation.clone();
        rewrite_annotation_with_lengths(
            &mut annotation,
            &mut |name| {
                if !generics.iter().any(|generic| generic.name == name.name) {
                    if let Some(resolved) = names
                        .get(&name.name)
                        .cloned()
                        .or_else(|| export_type_name(type_names, &name.name))
                    {
                        name.name = resolved;
                    }
                }
            },
            &mut |length| normalize_array_length(length, lengths),
        );
        annotation
    };
    let target = resolve(&implementation.target, &names);
    names.insert("Self".into(), target.render());
    for item in &implementation.items {
        let ImplItem::Decl(item) = item else { continue };
        let DeclKind::Type { decl } = &item.kind else {
            continue;
        };
        if let Some(TypeDeclBody::Alias { ty }) = &decl.body {
            let resolved = resolve(ty, &names).render();
            names.insert(format!("Self::{}", decl.name.name), resolved.clone());
            names.insert(decl.name.name.clone(), resolved);
        }
    }
    let mut function = function.clone();
    let mut parameters = generics.clone();
    parameters.extend(
        std::mem::take(&mut function.generics)
            .into_iter()
            .filter(|own| !generics.iter().any(|generic| generic.name == own.name)),
    );
    function.generics = parameters;
    function
        .where_clause
        .splice(0..0, implementation.where_clause.iter().cloned());
    rewrite_function_types_with_lengths(
        &mut function,
        |name| {
            names
                .get(name)
                .cloned()
                .or_else(|| export_type_name(type_names, name))
        },
        &mut |length| normalize_array_length(length, lengths),
    );
    for param in &mut function.params {
        if param.type_annotation.is_none()
            && matches!(&param.pattern.kind, PatternKind::Var(name) if name.name == "self")
        {
            param.type_annotation = Some(target.clone());
        }
    }
    function
}

fn predicate_trait_names(predicates: &[WherePredicate]) -> impl Iterator<Item = String> + '_ {
    predicates
        .iter()
        .flat_map(|predicate| match predicate {
            WherePredicate::TypeBound { bounds, .. } => bounds.as_slice(),
            WherePredicate::Trait { trait_ref } => std::slice::from_ref(trait_ref),
        })
        .map(|reference| reference.name.name.clone())
}

fn function_trait_names(function: &Function) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut types = function
        .params
        .iter()
        .filter_map(|param| param.type_annotation.as_ref())
        .chain(function.ret_type.as_ref())
        .collect::<Vec<_>>();
    for predicate in &function.where_clause {
        let traits = match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                types.push(target);
                bounds.as_slice()
            }
            WherePredicate::Trait { trait_ref } => std::slice::from_ref(trait_ref),
        };
        for trait_ref in traits {
            names.insert(trait_ref.name.name.clone());
            types.extend(&trait_ref.args);
        }
    }
    while let Some(ty) = types.pop() {
        match &ty.kind {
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
                names.insert(trait_ref.name.name.clone());
                types.push(self_type);
                types.extend(&trait_ref.args);
            }
            TypeKind::App { args, .. } => types.extend(args),
            TypeKind::Array { element, .. } | TypeKind::Slice { element } => types.push(element),
            TypeKind::Ref { target, .. } => types.push(target),
            TypeKind::Tuple { elements } => {
                types.extend(elements.iter().map(|element| &element.ty))
            }
            TypeKind::Record { fields } => types.extend(fields.iter().map(|field| &field.ty)),
            TypeKind::Fn { params, ret, .. } => {
                types.extend(params);
                types.push(ret);
            }
            TypeKind::Union { variants } => {
                types.extend(variants.iter().filter_map(|variant| match variant {
                    TypeUnionVariant::Type { ty } => Some(ty),
                    _ => None,
                }))
            }
            TypeKind::Ident { .. } | TypeKind::Literal { .. } => {}
        }
    }
    names
}

#[derive(Debug, Clone)]
pub struct TraitArtifactFingerprints {
    pub compiler: String,
    pub stdlib: String,
    pub source: String,
}

#[derive(Debug)]
pub enum TraitArtifactExportError {
    UnresolvedTrait(String),
    DuplicateImplIdentity(String),
    Contract(TraitEnvironmentError),
    InvalidImportedContract(String),
}

impl fmt::Display for TraitArtifactExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnresolvedTrait(name) => {
                write!(formatter, "typeclass.artifact.trait_unresolved: {name}")
            }
            Self::DuplicateImplIdentity(identity) => {
                write!(
                    formatter,
                    "typeclass.artifact.duplicate_identity: {identity}"
                )
            }
            Self::Contract(error) => error.fmt(formatter),
            Self::InvalidImportedContract(message) => {
                write!(formatter, "typeclass.artifact.contract_invalid: {message}")
            }
        }
    }
}

pub(crate) fn imported_trait_declarations(
    snapshot: &reml_contracts::trait_environment::TraitEnvironmentSnapshot,
) -> Result<Vec<TraitDecl>, TraitArtifactExportError> {
    imported_trait_declarations_from_exports(&snapshot.traits)
}

pub(crate) fn imported_trait_declarations_from_exports(
    traits: &[TraitExport],
) -> Result<Vec<TraitDecl>, TraitArtifactExportError> {
    let mut names = BTreeMap::new();
    let mut declarations = Vec::new();
    for exported in traits {
        if let Some(previous) = names.insert(
            exported.identity.declaration_name.clone(),
            exported.identity.canonical_id(),
        ) {
            if previous != exported.identity.canonical_id() {
                return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                    "unaliased trait name is ambiguous: {}",
                    exported.identity.declaration_name
                )));
            }
            continue;
        }
        let generic_names = exported
            .generic_parameters
            .iter()
            .enumerate()
            .map(|(index, _)| format!("T{index}"))
            .collect::<Vec<_>>();
        let generics = if generic_names.is_empty() {
            String::new()
        } else {
            format!("<{}>", generic_names.join(", "))
        };
        let requirements = if exported.requirements.is_empty() {
            String::new()
        } else {
            format!(
                " where {}",
                exported
                    .requirements
                    .iter()
                    .map(|goal| {
                        let arguments = goal
                            .explicit_arguments
                            .iter()
                            .map(|argument| replace_artifact_generics(argument))
                            .collect::<Vec<_>>();
                        let target = replace_artifact_generics(&goal.self_type);
                        let name = &goal.trait_identity.declaration_name;
                        // 引数が対象型だけなら、`T: Trait` の省略形と同じ要求になる。
                        if arguments == [target.clone()] {
                            format!("{target}: {name}")
                        } else {
                            format!("{target}: {name}<{}>", arguments.join(", "))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let mut items = Vec::new();
        let mut structured_items = Vec::new();
        for item in &exported.items {
            match item.kind.as_str() {
                "method" => {
                    let mut signature = replace_artifact_generics(&item.signature);
                    if !signature.trim_end().ends_with(';') {
                        signature.push(';');
                    }
                    items.push(signature);
                }
                "associated_const" => {
                    let Some(TraitAssociatedItemContract::Const {
                        ty,
                        comptime,
                        default_implementation_symbol,
                        ..
                    }) = &item.associated_contract
                    else {
                        return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                            "missing associated const contract: {}::{}",
                            exported.identity.declaration_name, item.name
                        )));
                    };
                    let span = Span::new(0, 0);
                    structured_items.push(TraitItem {
                        attrs: Vec::new(),
                        kind: TraitItemKind::AssociatedConst {
                            comptime: *comptime,
                            name: Ident {
                                name: item.name.clone(),
                                span,
                            },
                            type_annotation: annotation_from_pattern(ty, &generic_names)?,
                            default: default_implementation_symbol.as_ref().map(|symbol| {
                                Box::new(Expr::identifier(Ident {
                                    name: symbol.clone(),
                                    span,
                                }))
                            }),
                        },
                        span,
                    });
                }
                "associated_type" => {
                    let Some(TraitAssociatedItemContract::Type { bounds, default }) =
                        &item.associated_contract
                    else {
                        return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                            "missing associated type contract: {}::{}",
                            exported.identity.declaration_name, item.name
                        )));
                    };
                    let span = Span::new(0, 0);
                    structured_items.push(TraitItem {
                        attrs: Vec::new(),
                        kind: TraitItemKind::AssociatedType {
                            name: Ident {
                                name: item.name.clone(),
                                span,
                            },
                            bounds: bounds
                                .iter()
                                .map(|bound| {
                                    Ok(TraitRef {
                                        name: Ident {
                                            name: bound.trait_identity.declaration_name.clone(),
                                            span,
                                        },
                                        args: bound
                                            .arguments
                                            .iter()
                                            .map(|argument| {
                                                annotation_from_pattern(argument, &generic_names)
                                            })
                                            .collect::<Result<Vec<_>, _>>()?,
                                        span,
                                    })
                                })
                                .collect::<Result<Vec<_>, TraitArtifactExportError>>()?,
                            default: default
                                .as_ref()
                                .map(|default| annotation_from_pattern(default, &generic_names))
                                .transpose()?,
                        },
                        span,
                    });
                }
                kind => {
                    return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                        "unknown trait item kind: {kind}"
                    )));
                }
            }
        }
        let source = format!(
            "trait {}{}{} {{ {} }}",
            exported.identity.declaration_name,
            generics,
            requirements,
            items.join(" ")
        );
        let parsed = ParserDriver::parse_with_type_syntax(&source, exported.type_syntax);
        let blocking_diagnostics = parsed
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                !matches!(
                    diagnostic.severity,
                    Some(crate::diagnostic::DiagnosticSeverity::Warning)
                        | Some(crate::diagnostic::DiagnosticSeverity::Info)
                        | Some(crate::diagnostic::DiagnosticSeverity::Hint)
                )
            })
            .collect::<Vec<_>>();
        if !blocking_diagnostics.is_empty() {
            return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                "{}: {:?}",
                exported.identity.canonical_id(),
                blocking_diagnostics
            )));
        }
        let mut declaration = parsed
            .value
            .as_ref()
            .into_iter()
            .flat_map(|module| module.decls.iter())
            .find_map(|decl| match &decl.kind {
                DeclKind::Trait(declaration) => Some(declaration.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                TraitArtifactExportError::InvalidImportedContract(format!(
                    "trait declaration was not reconstructed: {}",
                    exported.identity.canonical_id()
                ))
            })?;
        for item in &mut declaration.items {
            let TraitItemKind::Function { signature, .. } = &mut item.kind else {
                continue;
            };
            for bound in predicate_bounds_mut(&mut signature.where_clause) {
                if let Some(identity) = exported.trait_bindings.get(&bound.name.name) {
                    bound.name.name = imported_bound_name(identity);
                }
            }
        }
        declaration.items.extend(structured_items);
        let declared = declaration.clone();
        for item in &mut declaration.items {
            let TraitItemKind::Function {
                signature,
                default_body,
            } = &mut item.kind
            else {
                continue;
            };
            *default_body = exported
                .items
                .iter()
                .find(|item| item.kind == "method" && item.name == signature.name.name)
                .and_then(|item| item.parameter_defaults.get(&signature.params.len()))
                .map(|body| {
                    let symbol = package_symbol(
                        &exported.identity.definition_package.canonical_id(),
                        body.function.code_name(),
                    );
                    Box::new(method_body_call(
                        symbol,
                        &declared,
                        signature,
                        signature.span,
                    ))
                });
        }
        declarations.push(declaration);
    }
    Ok(declarations)
}

pub(crate) fn replace_artifact_generics(label: &str) -> String {
    let mut result = String::with_capacity(label.len());
    let chars = label.chars().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '$'
            && index + 2 < chars.len()
            && matches!(chars[index + 1], 't' | 'm' | 'g')
            && chars[index + 2].is_ascii_digit()
        {
            let kind = chars[index + 1];
            let start = index + 2;
            let mut end = start;
            while end < chars.len() && chars[end].is_ascii_digit() {
                end += 1;
            }
            let prefix = if kind == 'm' { 'M' } else { 'T' };
            result.push(prefix);
            result.extend(chars[start..end].iter());
            index = end;
        } else {
            result.push(chars[index]);
            index += 1;
        }
    }
    result
}

pub(crate) fn annotation_from_pattern(
    pattern: &CanonicalTypePattern,
    generic_names: &[String],
) -> Result<TypeAnnot, TraitArtifactExportError> {
    annotation_from_scoped_pattern(pattern, generic_names, &[])
}

fn annotation_from_scoped_pattern(
    pattern: &CanonicalTypePattern,
    generic_names: &[String],
    binders: &[usize],
) -> Result<TypeAnnot, TraitArtifactExportError> {
    let span = Span::new(0, 0);
    let annotation = |kind| TypeAnnot {
        kind,
        annotation_kind: None,
        span,
    };
    let convert = |pattern| annotation_from_scoped_pattern(pattern, generic_names, binders);
    Ok(match pattern {
        CanonicalTypePattern::Generic { index } => annotation(TypeKind::Ident {
            name: Ident {
                name: generic_names.get(*index).cloned().ok_or_else(|| {
                    TraitArtifactExportError::InvalidImportedContract(format!(
                        "associated item generic index out of range: {index}"
                    ))
                })?,
                span,
            },
        }),
        CanonicalTypePattern::Bound { depth, index } => {
            let level = binders
                .len()
                .checked_sub(*depth)
                .and_then(|scope| scope.checked_sub(1));
            let level = level
                .filter(|&level| *index < binders[level])
                .ok_or_else(|| {
                    TraitArtifactExportError::InvalidImportedContract(format!(
                        "関数型の型変数が束縛の範囲外です。深さ {depth}、位置 {index}"
                    ))
                })?;
            annotation(TypeKind::Ident {
                name: pattern_binder_name(level, *index, span),
            })
        }
        CanonicalTypePattern::QuantifiedFunction {
            arity,
            labels,
            arguments,
            requires_unsafe,
        } => {
            let generics = (0..*arity)
                .map(|index| pattern_binder_name(binders.len(), index, span))
                .collect();
            let mut nested = binders.to_vec();
            nested.push(*arity);
            let args = arguments
                .iter()
                .map(|pattern| annotation_from_scoped_pattern(pattern, generic_names, &nested))
                .collect::<Result<Vec<_>, _>>()?;
            annotation(function_pattern_annotation(*requires_unsafe, generics, labels, args, span)?)
        }
        CanonicalTypePattern::Constructor {
            name,
            identity,
            arguments,
        } => {
            let name = &identity
                .as_ref()
                .and_then(embedded::type_path)
                .unwrap_or_else(|| name.clone());
            let args = arguments
                .iter()
                .map(convert)
                .collect::<Result<Vec<_>, _>>()?;
            if args.is_empty() {
                annotation(TypeKind::Ident {
                    name: Ident {
                        name: name.clone(),
                        span,
                    },
                })
            } else {
                annotation(TypeKind::App {
                    callee: Ident {
                        name: name.clone(),
                        span,
                    },
                    args,
                })
            }
        }
        CanonicalTypePattern::Structural {
            shape,
            labels,
            constants,
            arguments,
        } => {
            let args = arguments
                .iter()
                .map(convert)
                .collect::<Result<Vec<_>, _>>()?;
            match shape.as_str() {
                "literal" => {
                    let value = constants.first().ok_or_else(|| {
                        TraitArtifactExportError::InvalidImportedContract(
                            "literal type pattern has no value".into(),
                        )
                    })?;
                    if let Some(raw) = value.strip_prefix("int:") {
                        annotation(TypeKind::Literal {
                            value: TypeLiteral::Int {
                                value: raw.parse().map_err(|_| {
                                    TraitArtifactExportError::InvalidImportedContract(
                                        "invalid literal type integer".into(),
                                    )
                                })?,
                                raw: raw.into(),
                            },
                        })
                    } else if let Some(value) = value.strip_prefix("string:") {
                        annotation(TypeKind::Literal {
                            value: TypeLiteral::String {
                                value: value.into(),
                            },
                        })
                    } else {
                        return Err(TraitArtifactExportError::InvalidImportedContract(
                            "unknown literal type pattern".into(),
                        ));
                    }
                }
                "array" if args.len() == 1 => annotation(TypeKind::Array {
                    element: Box::new(args[0].clone()),
                    length: TypeArrayLength {
                        kind: TypeArrayLengthKind::Literal {
                            value: constants
                                .first()
                                .and_then(|value| value.parse().ok())
                                .ok_or_else(|| {
                                    TraitArtifactExportError::InvalidImportedContract(
                                        "array type pattern has invalid length".into(),
                                    )
                                })?,
                        },
                        raw: constants[0].clone(),
                        span,
                    },
                }),
                "tuple" => annotation(TypeKind::Tuple {
                    elements: args
                        .into_iter()
                        .enumerate()
                        .map(|(index, ty)| TypeTupleElement {
                            label: labels.get(index).filter(|label| !label.is_empty()).map(
                                |label| Ident {
                                    name: label.clone(),
                                    span,
                                },
                            ),
                            ty,
                        })
                        .collect(),
                }),
                "record" => annotation(TypeKind::Record {
                    fields: args
                        .into_iter()
                        .enumerate()
                        .map(|(index, ty)| TypeRecordField {
                            label: Ident {
                                name: labels.get(index).cloned().unwrap_or_default(),
                                span,
                            },
                            ty,
                            default_expr: None,
                        })
                        .collect(),
                }),
                "slice" if args.len() == 1 => annotation(TypeKind::Slice {
                    element: Box::new(args[0].clone()),
                }),
                "ref" if args.len() == 1 => annotation(TypeKind::Ref {
                    target: Box::new(args[0].clone()),
                    mutable: constants.first().is_some_and(|value| value == "mutable"),
                }),
                "function" => {
                    annotation(function_pattern_annotation(constants.first().is_some_and(|value| value == "unsafe"), Vec::new(), labels, args, span)?)
                }
                "union" => annotation(TypeKind::Union {
                    variants: args
                        .into_iter()
                        .map(|ty| TypeUnionVariant::Type { ty })
                        .collect(),
                }),
                "projection" if !args.is_empty() && labels.len() == 2 => {
                    annotation(TypeKind::Projection {
                        self_type: Box::new(args[0].clone()),
                        trait_ref: TraitRef {
                            name: Ident {
                                name: labels[0].clone(),
                                span,
                            },
                            args: args.into_iter().skip(1).collect(),
                            span,
                        },
                        item: Ident {
                            name: labels[1].clone(),
                            span,
                        },
                    })
                }
                _ => {
                    return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                        "unsupported associated item type pattern shape: {shape}"
                    )));
                }
            }
        }
    })
}

fn pattern_binder_name(level: usize, index: usize, span: Span) -> Ident {
    Ident {
        name: format!("$fn{level}_{index}"),
        span,
    }
}

fn function_pattern_annotation(
    requires_unsafe: bool,
    generics: Vec<Ident>,
    labels: &[String],
    mut params: Vec<TypeAnnot>,
    span: Span,
) -> Result<TypeKind, TraitArtifactExportError> {
    let ret = params.pop().ok_or_else(|| {
        TraitArtifactExportError::InvalidImportedContract("関数型に戻り値の型がありません".into())
    })?;
    Ok(TypeKind::Fn {
        requires_unsafe,
        generics,
        params,
        param_labels: labels
            .iter()
            .map(|label| {
                (!label.is_empty()).then(|| Ident {
                    name: label.clone(),
                    span,
                })
            })
            .collect(),
        ret: Box::new(ret),
    })
}

impl std::error::Error for TraitArtifactExportError {}

impl From<TraitEnvironmentError> for TraitArtifactExportError {
    fn from(value: TraitEnvironmentError) -> Self {
        Self::Contract(value)
    }
}

/// Converts all trait declarations and implementations in the module to a versioned artifact.
///
/// Pass the `typed_module` from a successful [`crate::typeck::TypecheckReport`].
/// The caller is responsible for allowing publication only when the report has succeeded.
pub fn export_trait_environment(
    module: &Module,
    typed_module: &TypedModule,
    package: PackageIdentity,
    module_path: &str,
    fingerprints: TraitArtifactFingerprints,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    export_trait_environment_with_dependencies(
        module,
        typed_module,
        package,
        module_path,
        fingerprints,
        None,
    )
}

/// Also records authored default arguments when the source being published is available.
pub fn export_trait_environment_with_source(
    module: &Module,
    typed_module: &TypedModule,
    package: PackageIdentity,
    module_path: &str,
    fingerprints: TraitArtifactFingerprints,
    source: &str,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    export_trait_environment_with_source_and_dependencies(
        module,
        typed_module,
        package,
        module_path,
        fingerprints,
        source,
        None,
    )
}

/// 依存環境を固定したパッケージの公開情報を、宣言の既定式も含めて生成する。
pub fn export_trait_environment_with_source_and_dependencies(
    module: &Module,
    typed_module: &TypedModule,
    package: PackageIdentity,
    module_path: &str,
    fingerprints: TraitArtifactFingerprints,
    source: &str,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let mut artifact = export_trait_environment_with_dependencies(
        module,
        typed_module,
        package,
        module_path,
        fingerprints,
        dependencies,
    )?;
    artifact.public_functions = public_function_exports(
        module,
        typed_module,
        module_path,
        Some(source),
        &HashMap::new(),
        &local_comptime_lengths(module, typed_module),
    );
    artifact.validate()?;
    Ok(artifact)
}

/// Publishes namespaced executable MIR cryptographically bound to the environment artifact.
pub fn export_trait_code(
    environment: &TraitEnvironmentArtifact,
    module: &mir::MirModule,
) -> Result<TraitCodeArtifact, TraitArtifactExportError> {
    export_trait_code_with_locals(
        environment,
        module,
        &HashMap::new(),
        &BTreeMap::new(),
        false,
    )
}

/// 局所束縛の参照先を保ち、パッケージの名前空間を付けてコードを発行する。
pub fn export_trait_code_from_report(
    environment: &TraitEnvironmentArtifact,
    report: &crate::typeck::TypecheckReport,
) -> Result<TraitCodeArtifact, TraitArtifactExportError> {
    export_trait_code_with_locals(
        environment,
        &report.mir,
        report.local_references(),
        report.required_package_code(),
        report.source_set_exports().is_some(),
    )
}

fn export_trait_code_with_locals(
    environment: &TraitEnvironmentArtifact,
    module: &mir::MirModule,
    locals: &HashMap<String, HashSet<Span>>,
    required_package_code: &BTreeMap<String, PackageCodeReference>,
    is_source_set: bool,
) -> Result<TraitCodeArtifact, TraitArtifactExportError> {
    environment.validate()?;
    let mut code_types = environment
        .type_declarations
        .iter()
        .map(|declaration| {
            let path = format!("{}.{}", declaration.module_path, declaration.name);
            let symbol = package_code_symbol(&environment.package, &path);
            let local = if is_source_set {
                path
            } else {
                declaration.name.clone()
            };
            (local, symbol)
        })
        .collect::<BTreeMap<_, _>>();
    let dependency_prefixes = environment
        .dependency_package_identities
        .iter()
        .map(|id| package_symbol(id, ""))
        .collect::<Vec<_>>();
    for declaration in &module.c_structs {
        // 標準の型と依存パッケージの型は、どのパッケージの実行コードでも同じ名前にする。
        if embedded::owns(&declaration.name)
            || dependency_prefixes
                .iter()
                .any(|prefix| declaration.name.starts_with(prefix))
        {
            continue;
        }
        code_types.entry(declaration.name.clone()).or_insert_with(|| {
            package_code_symbol(&environment.package, &declaration.name)
        });
    }
    let namespaced_module = if code_types.is_empty() && module.externs.is_empty() {
        None
    } else {
        let mut renamed = module.clone();
        let mut types = SourceTypes::with_names(code_types, &mut renamed.sum_types);
        for entry in &environment.type_declarations {
            let local = if is_source_set {
                format!("{}.{}", entry.module_path, entry.name)
            } else {
                entry.name.clone()
            };
            types.add_variants(&local, &parse_package_type_declaration(entry)?);
        }
        types.link_module(&mut renamed);
        types.link_externs(&mut renamed, &package_code_symbol(&environment.package, "extern"));
        Some(renamed)
    };
    let module = namespaced_module.as_ref().unwrap_or(module);
    let mut value = serde_json::to_value(module)
        .map_err(|error| TraitArtifactExportError::InvalidImportedContract(error.to_string()))?;
    namespace_trait_code_module(&mut value, &environment.package, locals)?;
    let functions = value["functions"]
        .as_array()
        .expect("namespace_trait_code_module validates the function array");
    let symbols = functions
        .iter()
        .filter_map(|function| function["name"].as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for function in &environment.public_functions {
        let symbol = package_code_symbol(&environment.package, function.code_name());
        if !symbols.contains(symbol.as_str()) {
            return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                "public function has no executable MIR: {}.{}",
                function.module_path, function.name,
            )));
        }
        for &position in function.default_effects.keys() {
            let name = package_default_code_name(function.code_name(), position);
            let symbol = package_code_symbol(&environment.package, &name);
            if !symbols.contains(symbol.as_str()) {
                return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                    "公開関数の既定式に実行コードがありません: {}.{} 引数 {}",
                    function.module_path,
                    function.name,
                    position.saturating_add(1),
                )));
            }
        }
    }
    let bindings = value["module_bindings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|binding| Some((binding["name"].as_str()?, binding["function"].as_str()?)))
        .collect::<BTreeMap<_, _>>();
    for exported in &environment.public_values {
        let symbol = package_code_symbol(&environment.package, exported.code_name());
        if !bindings
            .get(symbol.as_str())
            .is_some_and(|initializer| symbols.contains(initializer))
        {
            return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                "public value has no executable initializer: {}.{}",
                exported.module_path, exported.name,
            )));
        }
    }
    let package_id = environment.package.canonical_id();
    let mut implementation_names = environment
        .impls
        .iter()
        .filter_map(|implementation| {
            let module_path = &implementation.module_path;
            let prefix = format!("{package_id}::{module_path}::");
            let local = implementation.impl_identity.strip_prefix(&prefix)?;
            let local = if is_source_set {
                format!("root.{module_path}::{local}")
            } else {
                local.to_owned()
            };
            Some((local, implementation.impl_identity.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    // 内蔵モジュールの実装は公開しないが、実行コードの中では自分の写しとして区別する。
    implementation_names.extend(module.impls.keys().filter_map(|local| {
        let name = local.strip_prefix("root.")?;
        embedded::owns_implementation(name)
            .then(|| (local.clone(), format!("{package_id}::{name}")))
    }));
    if is_source_set {
        for item in environment
            .impls
            .iter()
            .flat_map(|implementation| &implementation.item_implementations)
        {
            if item.kind == "method" && !symbols.contains(item.implementation_symbol.as_str())
                || item.kind == "associated_const"
                    && !bindings.contains_key(item.implementation_symbol.as_str())
            {
                return Err(TraitArtifactExportError::InvalidImportedContract(format!(
                    "トレイト実装に実行コードがありません: {}",
                    item.implementation_symbol,
                )));
            }
        }
    }
    if let Some(impls) = value
        .get_mut("impls")
        .and_then(serde_json::Value::as_object_mut)
    {
        for (local, spec) in std::mem::take(impls) {
            let exported = implementation_names.get(&local).cloned().unwrap_or(local);
            if impls.insert(exported.clone(), spec).is_some() {
                return Err(TraitArtifactExportError::DuplicateImplIdentity(exported));
            }
        }
    }
    let published_impls = environment
        .impls
        .iter()
        .map(|implementation| {
            (
                implementation.impl_identity.as_str(),
                &implementation.trait_identity,
            )
        })
        .collect::<BTreeMap<_, _>>();
    rewrite_impl_references(&mut value, &implementation_names, &published_impls);
    let mut artifact = TraitCodeArtifact {
        schema: TRAIT_CODE_ARTIFACT_SCHEMA.into(),
        package: environment.package.clone(),
        trait_environment_sha256: reml_contracts::trait_environment::trait_artifact_sha256(
            environment,
        )?,
        mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
        code_sha256: String::new(),
        required_package_code: required_package_code.clone(),
        module: value,
    };
    artifact.refresh_code_sha256()?;
    artifact.verify_returned_callable_code(environment)?;
    artifact.verify_scoped_io_code(environment)?;
    artifact.verify_sync_ownership_code(environment)?;
    artifact.validate()?;
    Ok(artifact)
}

fn rewrite_impl_references(
    value: &mut serde_json::Value,
    names: &BTreeMap<String, String>,
    traits: &BTreeMap<&str, &TraitIdentity>,
) {
    match value {
        serde_json::Value::Object(fields) => {
            if fields.get("schema").and_then(serde_json::Value::as_str)
                == Some(TRAIT_WITNESS_SCHEMA)
            {
                let identity = fields
                    .get("impl_identity")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|id| traits.get(names.get(id).map_or(id, String::as_str)));
                if let Some(identity) = identity {
                    fields.insert("trait_identity".into(), identity.canonical_id().into());
                    fields.insert(
                        "trait_definition_package".into(),
                        identity.definition_package.canonical_id().into(),
                    );
                }
            }
            for (field, value) in fields {
                match field.as_str() {
                    "impl_id" | "impl_identity" | "witness_id" => {
                        if let Some(name) = value.as_str().and_then(|name| names.get(name)) {
                            *value = serde_json::Value::String(name.clone());
                        }
                    }
                    "impl_candidates" => {
                        for candidate in value.as_array_mut().into_iter().flatten() {
                            if let Some(name) = candidate.as_str().and_then(|name| names.get(name))
                            {
                                *candidate = serde_json::Value::String(name.clone());
                            }
                        }
                    }
                    _ => rewrite_impl_references(value, names, traits),
                }
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                rewrite_impl_references(value, names, traits);
            }
        }
        _ => {}
    }
}

fn namespace_trait_code_module(
    module: &mut serde_json::Value,
    package: &PackageIdentity,
    locals: &HashMap<String, HashSet<Span>>,
) -> Result<(), TraitArtifactExportError> {
    let bindings = module["module_bindings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|binding| {
            Some((
                binding["name"].as_str()?.to_owned(),
                binding["function"].as_str()?.to_owned(),
            ))
        })
        .collect::<Vec<_>>();
    let functions = module
        .get_mut("functions")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| {
            TraitArtifactExportError::InvalidImportedContract(
                "MIR module.functions must be an array".into(),
            )
        })?;
    functions.retain(|function| {
        function.get("name").and_then(serde_json::Value::as_str) != Some("main")
    });
    let mut renames = functions
        .iter()
        .filter_map(|function| function.get("name").and_then(serde_json::Value::as_str))
        .map(|name| (name.to_string(), package_code_symbol(package, name)))
        .collect::<BTreeMap<_, _>>();
    for (name, initializer) in bindings {
        let scoped = package_code_symbol(package, &name);
        renames.insert(initializer, format!("__reml_module_binding__{scoped}"));
        renames.insert(name, scoped);
    }
    let package_id = package.canonical_id();
    for function in functions {
        let name = function["name"].as_str().unwrap_or_default();
        let local_spans = locals.get(name);
        if let Some(scoped) = renames.get(name) {
            function["name"] = serde_json::Value::String(scoped.clone());
        }
        rewrite_function_identifiers(function, &renames, local_spans, &package_id);
    }
    if let Some(bindings) = module
        .get_mut("module_bindings")
        .and_then(serde_json::Value::as_array_mut)
    {
        for binding in bindings {
            rewrite_named_field(binding, "name", &renames);
            rewrite_named_field(binding, "function", &renames);
        }
    }
    if let Some(impls) = module
        .get_mut("impls")
        .and_then(serde_json::Value::as_object_mut)
    {
        for spec in impls.values_mut() {
            if let Some(constants) = spec
                .get_mut("associated_consts")
                .and_then(serde_json::Value::as_array_mut)
            {
                for constant in constants {
                    rewrite_named_field(constant, "binding", &renames);
                }
            }
        }
    }
    rewrite_witness_symbols(module, &renames);
    if let Some(calls) = module
        .get_mut("qualified_calls")
        .and_then(serde_json::Value::as_object_mut)
    {
        let old = std::mem::take(calls);
        for (key, value) in old {
            let (owner, suffix) = key.split_once('#').unwrap_or((&key, ""));
            let owner = renames.get(owner).map(String::as_str).unwrap_or(owner);
            let key = if suffix.is_empty() {
                owner.to_string()
            } else {
                format!("{owner}#{suffix}")
            };
            calls.insert(key, value);
        }
    }
    Ok(())
}

fn rewrite_function_identifiers(
    value: &mut serde_json::Value,
    renames: &BTreeMap<String, String>,
    local_spans: Option<&HashSet<Span>>,
    package: &str,
) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                rewrite_function_identifiers(item, renames, local_spans, package);
            }
        }
        serde_json::Value::Object(object) => {
            if object.get("kind").and_then(serde_json::Value::as_str) == Some("identifier")
                && object
                    .get("std_api_id")
                    .is_none_or(serde_json::Value::is_null)
            {
                if let Some(ident) = object
                    .get_mut("ident")
                    .and_then(serde_json::Value::as_object_mut)
                {
                    let lexical = local_spans.is_some_and(|spans| {
                        ident
                            .get("span")
                            .and_then(|span| {
                                let start = u32::try_from(span["start"].as_u64()?).ok()?;
                                let end = u32::try_from(span["end"].as_u64()?).ok()?;
                                Some(Span::new(start, end))
                            })
                            .is_some_and(|span| spans.contains(&span))
                    });
                    if let Some(name) = ident
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .filter(|_| !lexical)
                        .and_then(|name| {
                            renames
                                .get(name)
                                .cloned()
                                .or_else(|| DispatchTemplate::publish(name, package))
                        })
                    {
                        ident.insert("name".into(), serde_json::Value::String(name));
                    }
                }
            }
            for nested in object.values_mut() {
                rewrite_function_identifiers(nested, renames, local_spans, package);
            }
        }
        _ => {}
    }
}

fn rewrite_named_field(
    value: &mut serde_json::Value,
    field: &str,
    renames: &BTreeMap<String, String>,
) {
    if let Some(object) = value.as_object_mut() {
        if let Some(name) = object
            .get(field)
            .and_then(serde_json::Value::as_str)
            .and_then(|name| renames.get(name))
            .cloned()
        {
            object.insert(field.into(), serde_json::Value::String(name));
        }
    }
}

fn rewrite_witness_symbols(value: &mut serde_json::Value, renames: &BTreeMap<String, String>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                rewrite_witness_symbols(item, renames);
            }
        }
        serde_json::Value::Object(object) => {
            if object.contains_key("implementation") && object.contains_key("id") {
                if let Some(symbol) = object
                    .get("implementation")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|name| renames.get(name))
                    .cloned()
                {
                    object.insert("implementation".into(), serde_json::Value::String(symbol));
                }
            }
            for nested in object.values_mut() {
                rewrite_witness_symbols(nested, renames);
            }
        }
        _ => {}
    }
}

pub(crate) fn export_trait_environment_with_dependencies(
    module: &Module,
    typed_module: &TypedModule,
    package: PackageIdentity,
    module_path: &str,
    fingerprints: TraitArtifactFingerprints,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let lengths = local_comptime_lengths(module, typed_module);
    let source = TraitArtifactModule::new(
        module_path,
        module,
        typed_module,
        HashMap::new(),
        HashMap::new(),
        HashMap::new(),
        HashMap::new(),
        &lengths,
        &HashSet::new(),
    );
    let mut artifact = export_trait_modules(&[source], package, fingerprints, dependencies, false)?;
    artifact.type_declarations =
        package_type_declarations(module, module_path, &HashMap::new(), &lengths);
    artifact.public_functions = public_function_exports(
        module,
        typed_module,
        module_path,
        None,
        &HashMap::new(),
        &lengths,
    );
    artifact.validate()?;
    Ok(artifact)
}

/// 検査済みのソース集合から、すべてのトレイトと実装の配布環境を作る。
pub fn export_source_trait_environment(
    exports: &super::driver::SourcePackageExports,
    package: PackageIdentity,
    fingerprints: TraitArtifactFingerprints,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let mut artifact = export_trait_modules(
        &exports.trait_modules,
        package,
        fingerprints,
        dependencies,
        true,
    )?;
    artifact.public_functions = exports.functions.clone();
    bind_public_function_traits(&mut artifact, &exports.trait_modules, dependencies);
    Ok(artifact)
}

/// 検査済みのソース集合の公開項目と、実行コードに対応する戻り値の契約を発行する。
pub fn export_checked_source_trait_environment(
    report: &super::driver::TypecheckReport,
    package: PackageIdentity,
    fingerprints: TraitArtifactFingerprints,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let exports = report.source_set_exports().ok_or_else(|| {
        TraitArtifactExportError::InvalidImportedContract("ソース集合の検査結果がありません".into())
    })?;
    let mut artifact =
        export_source_trait_environment(exports, package, fingerprints, dependencies)?;
    artifact
        .public_function_aliases
        .clone_from(&exports.function_aliases);
    artifact.public_values.clone_from(&exports.values);
    artifact
        .public_value_aliases
        .clone_from(&exports.value_aliases);
    artifact
        .type_declarations
        .clone_from(&exports.type_declarations);
    artifact
        .public_type_aliases
        .clone_from(&exports.type_aliases);
    artifact
        .public_trait_aliases
        .clone_from(&exports.trait_aliases);
    add_dependency_reexports(&mut artifact, report);
    seal_function_contracts(
        &mut artifact,
        report,
        exports.returned_callables.clone(),
        exports.scoped_io_borrows.clone(),
        None,
    )?;
    Ok(artifact)
}

/// 型検査で使った名前解決を、単一ファイルの配布インターフェースにも引き継ぐ。
pub fn export_checked_trait_environment(
    module: &Module,
    report: &super::driver::TypecheckReport,
    package: PackageIdentity,
    module_path: &str,
    fingerprints: TraitArtifactFingerprints,
    source_text: Option<&str>,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let modules = [TraitArtifactModule::new(
        module_path,
        module,
        &report.typed_module,
        report.trait_export_names.clone(),
        report.type_export_names.clone(),
        HashMap::new(),
        HashMap::new(),
        &report.package_array_lengths(),
        &report.shadowed_primitive_types,
    )
    .with_source(source_text)];
    let mut artifact = export_trait_modules(&modules, package, fingerprints, dependencies, false)?;
    artifact.type_declarations = report.package_type_declarations(module, module_path);
    artifact.public_functions = report.package_function_exports(module, module_path, source_text);
    let builtin =
        super::driver::source_modules::single_source_builtin_reexports(module, module_path);
    artifact.public_function_aliases = builtin.functions;
    artifact.public_value_aliases = builtin.values;
    artifact.public_type_aliases = builtin.types;
    artifact.public_values = report.public_value_exports(module, module_path);
    bind_public_function_traits(&mut artifact, &modules, dependencies);
    add_dependency_reexports(&mut artifact, report);
    seal_function_contracts(
        &mut artifact,
        report,
        report.package_returned_callables(module_path),
        report.package_scoped_io_borrows(module_path),
        Some(module_path),
    )?;
    Ok(artifact)
}

fn add_dependency_reexports(
    artifact: &mut TraitEnvironmentArtifact,
    report: &super::driver::TypecheckReport,
) {
    let reexports = report.dependency_reexports();
    artifact
        .public_function_aliases
        .extend_from_slice(&reexports.functions);
    artifact
        .public_value_aliases
        .extend_from_slice(&reexports.values);
    artifact
        .public_type_aliases
        .extend_from_slice(&reexports.types);
    artifact
        .public_trait_aliases
        .extend_from_slice(&reexports.traits);
}

fn seal_function_contracts(
    artifact: &mut TraitEnvironmentArtifact,
    report: &super::driver::TypecheckReport,
    mut functions: Vec<PackageReturnedCallable>,
    mut scoped_io: Vec<PackageScopedIoFunction>,
    module_path: Option<&str>,
) -> Result<(), TraitArtifactExportError> {
    if report.can_publish_mir() {
        let exported = artifact
            .public_functions
            .iter()
            .map(|function| (function.module_path.as_str(), function.name.as_str()))
            .collect::<HashSet<_>>();
        functions
            .retain(|facts| exported.contains(&(facts.module_path.as_str(), facts.name.as_str())));
        scoped_io
            .retain(|facts| exported.contains(&(facts.module_path.as_str(), facts.name.as_str())));
        let mut sync_ownership = report.sync_ownership.clone();
        if let Some(path) = module_path {
            for function in &mut sync_ownership {
                function.module_path = path.to_owned();
            }
        }
        sync_ownership
            .retain(|facts| exported.contains(&(facts.module_path.as_str(), facts.name.as_str())));
        if !functions.is_empty() || !scoped_io.is_empty() || !sync_ownership.is_empty() {
            let code_sha256 = export_trait_code_from_report(artifact, report)?.code_sha256;
            if !functions.is_empty() {
                artifact.returned_callables = Some(PackageReturnedCallables {
                    code_sha256: code_sha256.clone(),
                    functions,
                });
            }
            if !scoped_io.is_empty() {
                artifact.scoped_io_borrows = Some(PackageScopedIoBorrows {
                    code_sha256: code_sha256.clone(),
                    functions: scoped_io,
                });
            }
            if !sync_ownership.is_empty() {
                artifact.sync_ownership = Some(PackageSyncOwnership {
                    code_sha256,
                    functions: sync_ownership,
                });
            }
        }
    }
    artifact.validate()?;
    Ok(())
}

fn bind_public_function_traits(
    artifact: &mut TraitEnvironmentArtifact,
    modules: &[TraitArtifactModule],
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
) {
    let package_id = artifact.package.canonical_id();
    let definitions = artifact
        .traits
        .iter()
        .chain(
            dependencies
                .into_iter()
                .flat_map(|snapshot| &snapshot.traits),
        )
        .map(|entry| (entry.identity.canonical_id(), &entry.identity))
        .collect::<BTreeMap<_, _>>();
    let modules = modules
        .iter()
        .map(|source| (source.path.trim_start_matches("::"), source))
        .collect::<HashMap<_, _>>();
    for function in &mut artifact.public_functions {
        let source = modules[function.module_path.as_str()];
        for name in source
            .function_traits
            .get(&function.name)
            .into_iter()
            .flatten()
        {
            let local = artifact
                .traits
                .iter()
                .find(|entry| {
                    entry.identity.module_path == source.path
                        && entry.identity.declaration_name == *name
                })
                .map(|entry| &entry.identity);
            let imported = || -> Option<&TraitIdentity> {
                let identity = source.traits.get(name)?;
                let owner = if identity.definition_package == "<current>" {
                    &package_id
                } else {
                    &identity.definition_package
                };
                definitions
                    .get(&format!(
                        "{owner}::{}::{}#{}@{}",
                        identity.module_path,
                        identity.declaration_name,
                        identity.declaration_id,
                        identity.schema_version
                    ))
                    .copied()
            };
            if let Some(identity) = local.or_else(imported) {
                function
                    .trait_bindings
                    .insert(name.clone(), identity.clone());
            }
        }
        for dictionary in function
            .dictionaries
            .iter_mut()
            .chain(function.default_dictionaries.values_mut().flatten())
        {
            if dictionary.trait_package.is_none()
                && artifact.traits.iter().any(|entry| {
                    entry.identity.module_path == dictionary.trait_module
                        && entry.identity.declaration_name == dictionary.trait_name
                })
            {
                dictionary.trait_package = Some(package_id.clone());
            }
        }
    }
}

fn export_trait_modules(
    modules: &[TraitArtifactModule],
    package: PackageIdentity,
    fingerprints: TraitArtifactFingerprints,
    dependencies: Option<&reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
    is_source_set: bool,
) -> Result<TraitEnvironmentArtifact, TraitArtifactExportError> {
    let package_id = package.canonical_id();
    let dependency_traits = dependencies
        .into_iter()
        .flat_map(|snapshot| &snapshot.traits);
    let trait_definitions = dependency_traits
        .clone()
        .map(|export| export.identity.clone())
        .chain(modules.iter().flat_map(|source| {
            source
                .declarations
                .iter()
                .filter_map(|decl| match &decl.kind {
                    DeclKind::Trait(declaration) => {
                        Some(trait_identity(&package, &source.path, declaration))
                    }
                    _ => None,
                })
        }))
        .map(|identity| (identity.canonical_id(), identity))
        .chain(
            super::driver::operator_traits::artifact_identities()
                .map(|(canonical, _, identity)| (canonical, identity)),
        )
        .collect::<BTreeMap<_, _>>();
    let type_constructors = modules
        .iter()
        .filter(|source| !embedded::owns(&source.path))
        .flat_map(|source| collect_type_constructors(&source.declarations, &package, &source.path))
        .collect::<Vec<_>>();
    // 内蔵モジュールの型は、標準ライブラリの定義として参照するだけで、このパッケージの型にはしない。
    let language = PackageIdentity::language();
    let embedded_constructors = modules
        .iter()
        .filter(|source| embedded::owns(&source.path))
        .flat_map(|source| collect_type_constructors(&source.declarations, &language, &source.path))
        .collect::<Vec<_>>();
    let all_constructors = dependencies
        .into_iter()
        .flat_map(|snapshot| &snapshot.type_constructors)
        .chain(&type_constructors)
        .chain(&embedded_constructors);
    let mut type_paths = BTreeMap::new();
    for constructor in all_constructors.clone() {
        let path = format!(
            "{}.{}",
            constructor.module_path, constructor.declaration_name
        );
        type_paths.insert(
            package_code_symbol(&constructor.definition_package, &path),
            constructor.clone(),
        );
        if constructor.definition_package == package || constructor.definition_package == language {
            type_paths.insert(path, constructor.clone());
        }
    }

    let mut traits = Vec::new();
    let mut impls = Vec::new();
    let mut codegen_fingerprints = Vec::new();
    let mut local_to_exported_impl = BTreeMap::new();
    if let Some(dependencies) = dependencies {
        local_to_exported_impl.extend(dependencies.impls.iter().map(|exported| {
            (
                exported.impl_identity.clone(),
                exported.impl_identity.clone(),
            )
        }));
    }

    let mut source_scopes = BTreeMap::new();
    for source in modules
        .iter()
        .filter(|source| !embedded::owns(&source.path))
    {
        let module_path = source.path.as_str();
        let mut identities = dependency_traits
            .clone()
            .map(|export| {
                (
                    export.identity.declaration_name.clone(),
                    export.identity.clone(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for (alias, identity) in &source.traits {
            let owner = if identity.definition_package == "<current>" {
                &package_id
            } else {
                &identity.definition_package
            };
            let canonical = format!(
                "{owner}::{}::{}#{}@{}",
                identity.module_path,
                identity.declaration_name,
                identity.declaration_id,
                identity.schema_version
            );
            if let Some(definition) = trait_definitions.get(&canonical) {
                identities.insert(alias.clone(), definition.clone());
            }
        }
        for decl in &source.declarations {
            if let DeclKind::Trait(declaration) = &decl.kind {
                identities.insert(
                    declaration.name.name.clone(),
                    trait_identity(&package, module_path, declaration),
                );
            }
        }
        for marker in [
            TraitIdentity::immutable_marker(),
            TraitIdentity::shareable_marker(),
            TraitIdentity::collection_key_marker(),
            TraitIdentity::c_value_marker(),
            TraitIdentity::atomic_value_marker(),
            TraitIdentity::atomic_integer_marker(),
            TraitIdentity::held_value_marker(),
        ] {
            identities
                .entry(marker.declaration_name.clone())
                .or_insert(marker);
        }
        for (_, names, identity) in super::driver::operator_traits::artifact_identities() {
            for name in names {
                identities.entry(name).or_insert_with(|| identity.clone());
            }
        }
        let type_aliases = collect_type_aliases(&source.declarations);
        let mut type_constructor_map = all_constructors
            .clone()
            .filter(|constructor| {
                constructor.module_path == module_path
                    || constructor.definition_package != package
                        && constructor.definition_package != language
            })
            .map(|constructor| (constructor.declaration_name.clone(), constructor.clone()))
            .collect::<BTreeMap<_, _>>();
        if is_source_set || !source.types.is_empty() {
            type_constructor_map.extend(type_paths.clone());
            for (alias, path) in &source.types {
                if let Some(constructor) = type_paths.get(path) {
                    type_constructor_map.insert(alias.clone(), constructor.clone());
                }
            }
        }
        for decl in &source.declarations {
            match &decl.kind {
                DeclKind::Trait(trait_decl) => {
                    let identity = identities
                        .get(&trait_decl.name.name)
                        .expect("identity was collected")
                        .clone();
                    let generic_replacements = trait_decl
                        .generics
                        .iter()
                        .enumerate()
                        .map(|(index, generic)| (generic.name.as_str(), format!("$t{index}")))
                        .collect::<BTreeMap<_, _>>();
                    let trait_pattern_replacements = trait_decl
                        .generics
                        .iter()
                        .enumerate()
                        .map(|(index, generic)| (generic.name.as_str(), format!("$g{index}")))
                        .collect::<BTreeMap<_, _>>();
                    let requirements = export_requirements(
                        &trait_decl.where_clause,
                        &identities,
                        &generic_replacements,
                    )?;
                    for bound in trait_decl
                        .items
                        .iter()
                        .filter_map(|item| match &item.kind {
                            TraitItemKind::AssociatedType { bounds, .. } => Some(bounds),
                            _ => None,
                        })
                        .flatten()
                    {
                        if !identities.contains_key(&bound.name.name) {
                            return Err(TraitArtifactExportError::UnresolvedTrait(
                                bound.name.name.clone(),
                            ));
                        }
                    }
                    let items = trait_decl
                        .items
                        .iter()
                        .map(
                            |item| -> Result<TraitItemExport, TraitArtifactExportError> {
                                Ok(match &item.kind {
                                    TraitItemKind::Function {
                                        signature,
                                        default_body,
                                    } => {
                                        let mut replacements = generic_replacements.clone();
                                        for (index, generic) in signature.generics.iter().enumerate() {
                                            replacements
                                                .insert(generic.name.as_str(), format!("$m{index}"));
                                        }
                                        let arity = signature.params.len();
                                        let bodies = default_body.iter().map(|_| (
                                            arity,
                                            method_body_name(&identity.declaration_name, &signature.name.name),
                                            (0..arity).collect::<Vec<_>>(),
                                        ));
                                        let parameter_defaults = method_parameter_defaults(signature)
                                            .map(|(slot, _, inputs)| (
                                                slot,
                                                parameter_default_name(
                                                    &identity.declaration_name, &signature.name.name, slot,
                                                ),
                                                inputs,
                                            ))
                                            .chain(bodies)
                                            .filter_map(|(slot, name, inputs)| {
                                                let (function, needed_traits) =
                                                    source.parameter_default_functions.get(&name)?;
                                                let mut function = function.clone();
                                                if is_source_set {
                                                    function.linked_name =
                                                        Some(format!("root.{module_path}.{name}"));
                                                }
                                                function.trait_bindings = needed_traits.iter()
                                                    .filter_map(|name| Some((name.clone(), identities.get(name)?.clone())))
                                                    .collect();
                                                Some((slot, TraitParameterDefaultExport { inputs, function }))
                                            })
                                            .collect::<BTreeMap<_, _>>();
                                        let mut exported_signature = signature.clone();
                                        for &slot in parameter_defaults.keys().filter(|slot| **slot < arity) {
                                            exported_signature.params[slot].default = None;
                                        }
                                        // 式の描画は診断用なので、残る既定式は元のテキストで書く。
                                        let mut default_sources = Vec::new();
                                        for (slot, param) in exported_signature.params.iter_mut().enumerate() {
                                            let Some(default) = &mut param.default else {
                                                continue;
                                            };
                                            if let Some(text) = source.parameter_default_sources.get(&default.span) {
                                                *default = Expr::identifier(Ident {
                                                    name: format!("__reml_default_{slot}"),
                                                    span: default.span,
                                                });
                                                default_sources.push((default.render(), text));
                                            }
                                        }
                                        let mut rendered = replace_type_tokens(
                                            &exported_signature.render(),
                                            &replacements,
                                        );
                                        for (placeholder, text) in &default_sources {
                                            rendered = rendered.replacen(placeholder, text, 1);
                                        }
                                        TraitItemExport {
                                            slot_id: slot_id(&identity, "method", &signature.name.name),
                                            kind: "method".into(),
                                            name: signature.name.name.clone(),
                                            signature: rendered,
                                            has_default: default_body.is_some(),
                                            parameter_defaults,
                                            associated_contract: None,
                                        }
                                    }
                                    TraitItemKind::AssociatedConst {
                                        comptime,
                                        name,
                                        type_annotation,
                                        default,
                                    } => TraitItemExport {
                                        slot_id: slot_id(&identity, "associated_const", &name.name),
                                        kind: "associated_const".into(),
                                        name: name.name.clone(),
                                        signature: replace_type_tokens(
                                            &type_annotation.render(),
                                            &generic_replacements,
                                        ),
                                        has_default: default.is_some(),
                                        parameter_defaults: BTreeMap::new(),
                                        associated_contract: Some(TraitAssociatedItemContract::Const {
                                            comptime: *comptime,
                                            ty: type_pattern(
                                                type_annotation,
                                                &trait_pattern_replacements,
                                                &type_constructor_map,
                                                &type_aliases,
                                            ),
                                            default_implementation_symbol: default.as_ref().map(|_| {
                                                format!(
                                                    "{}::default::associated_const::{}",
                                                    identity.canonical_id(),
                                                    name.name
                                                )
                                            }),
                                            default_comptime_value: source.comptime_trait_defaults
                                                .get(&(trait_decl.span, name.name.clone())).cloned(),
                                        }),
                                    },
                                    TraitItemKind::AssociatedType {
                                        name,
                                        bounds,
                                        default,
                                    } => TraitItemExport {
                                        slot_id: slot_id(&identity, "associated_type", &name.name),
                                        kind: "associated_type".into(),
                                        name: name.name.clone(),
                                        signature: format!(
                                            "bounds=[{}];default={}",
                                            bounds
                                                .iter()
                                                .map(TraitRef::render)
                                                .collect::<Vec<_>>()
                                                .join(","),
                                            default
                                                .as_ref()
                                                .map(|value| value.render())
                                                .unwrap_or_else(|| "<required>".into())
                                        ),
                                        has_default: default.is_some(),
                                        parameter_defaults: BTreeMap::new(),
                                        associated_contract: Some(TraitAssociatedItemContract::Type {
                                            bounds: bounds
                                                .iter()
                                                .map(|bound| TraitAssociatedTypeBound {
                                                    trait_identity: identities
                                                        .get(&bound.name.name)
                                                        .expect("associated type bound was validated")
                                                        .clone(),
                                                    arguments: bound
                                                        .args
                                                        .iter()
                                                        .map(|argument| {
                                                            type_pattern(
                                                                argument,
                                                                &trait_pattern_replacements,
                                                                &type_constructor_map,
                                                                &type_aliases,
                                                            )
                                                        })
                                                        .collect(),
                                                })
                                                .collect(),
                                            default: default.as_ref().map(|default| {
                                                type_pattern(
                                                    default,
                                                    &trait_pattern_replacements,
                                                    &type_constructor_map,
                                                    &type_aliases,
                                                )
                                            }),
                                        }),
                                    },
                                })
                            },
                        )
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut declared = trait_decl.clone();
                    let trait_bindings = declared
                        .items
                        .iter_mut()
                        .filter_map(|item| match &mut item.kind {
                            TraitItemKind::Function { signature, .. } => {
                                Some(predicate_bounds_mut(&mut signature.where_clause))
                            }
                            _ => None,
                        })
                        .flatten()
                        .filter_map(|bound| {
                            let name = &bound.name.name;
                            Some((name.clone(), identities.get(name)?.clone()))
                        })
                        .collect();
                    traits.push(TraitExport {
                        identity,
                        trait_bindings,
                        type_syntax: TypeSyntaxVersion::Grouped,
                        visibility: match decl.visibility {
                            Visibility::Public => "public",
                            Visibility::Private => "private",
                        }
                        .into(),
                        generic_parameters: trait_decl
                            .generics
                            .iter()
                            .enumerate()
                            .map(|(index, _)| format!("$t{index}"))
                            .collect(),
                        requirements,
                        items,
                    });
                }
                DeclKind::Impl(impl_decl) => {
                    let Some(trait_ref) = &impl_decl.trait_ref else {
                        continue;
                    };
                    let trait_identity =
                        identities
                            .get(&trait_ref.name.name)
                            .cloned()
                            .ok_or_else(|| {
                                TraitArtifactExportError::UnresolvedTrait(
                                    trait_ref.name.name.clone(),
                                )
                            })?;
                    let replacements = impl_decl
                        .generics
                        .iter()
                        .enumerate()
                        .map(|(index, generic)| (generic.name.as_str(), format!("$g{index}")))
                        .collect::<BTreeMap<_, _>>();
                    let shadowed = |name: &str| source.shadowed_primitive_types.contains(name);
                    let target =
                        render_type_for_artifact(&impl_decl.target, &impl_decl.generics, shadowed);
                    let self_type = replace_type_tokens(&target, &replacements);
                    let explicit_arguments = trait_ref
                        .args
                        .iter()
                        .map(|argument| {
                            replace_type_tokens(
                                &render_type_for_artifact(argument, &impl_decl.generics, shadowed),
                                &replacements,
                            )
                        })
                        .collect::<Vec<_>>();
                    let local_impl_identity = if is_source_set {
                        super::driver::semantic_impl_id(
                            trait_ref,
                            &target,
                            &impl_decl.generics,
                            shadowed,
                        )
                    } else {
                        semantic_impl_identity(
                            &trait_ref.name.name,
                            &self_type,
                            &explicit_arguments,
                        )
                    };
                    let impl_identity =
                        format!("{package_id}::{module_path}::{local_impl_identity}");
                    // ソースで検査された証明と、発行用に配列長を確定した実装を対応付ける。
                    let checked_impl = &source.checked_impl_ids[&impl_decl.span];
                    let source_impl_identity = if is_source_set {
                        format!("root.{module_path}::{checked_impl}")
                    } else {
                        checked_impl.clone()
                    };
                    if local_to_exported_impl
                        .insert(source_impl_identity.clone(), impl_identity.clone())
                        .is_some()
                    {
                        return Err(TraitArtifactExportError::DuplicateImplIdentity(
                            impl_identity,
                        ));
                    }
                    let symbol = |item_name: &str, span: Span| {
                        let local = source
                            .implementation_symbols
                            .get(&(source_impl_identity.clone(), item_name.to_owned()))
                            .cloned()
                            .unwrap_or_else(|| {
                                let local =
                                    source.checked_symbols.get(&span).cloned().unwrap_or_else(
                                        || {
                                            local_impl_item_symbol(
                                                &trait_ref.name.name,
                                                &self_type,
                                                &explicit_arguments,
                                                item_name,
                                            )
                                        },
                                    );
                                if is_source_set {
                                    format!("root.{module_path}.{local}")
                                } else {
                                    local
                                }
                            });
                        package_code_symbol(&package, &local)
                    };
                    let mut item_implementations = impl_decl
                        .items
                        .iter()
                        .filter_map(|item| match item {
                            ImplItem::Function(function) => Some(TraitItemImplementation {
                                slot_id: slot_id(&trait_identity, "method", &function.name.name),
                                kind: "method".into(),
                                item_name: function.name.name.clone(),
                                implementation_symbol: symbol(&function.name.name, function.span),
                                associated_type_value: None,
                                comptime_value: None,
                            }),
                            ImplItem::Decl(item_decl) => match &item_decl.kind {
                                DeclKind::Fn { signature } => Some(TraitItemImplementation {
                                    slot_id: slot_id(
                                        &trait_identity,
                                        "method",
                                        &signature.name.name,
                                    ),
                                    kind: "method".into(),
                                    item_name: signature.name.name.clone(),
                                    implementation_symbol: symbol(
                                        &signature.name.name,
                                        item_decl.span,
                                    ),
                                    associated_type_value: None,
                                    comptime_value: None,
                                }),
                                DeclKind::Type { decl } => Some(TraitItemImplementation {
                                    slot_id: slot_id(
                                        &trait_identity,
                                        "associated_type",
                                        &decl.name.name,
                                    ),
                                    kind: "associated_type".into(),
                                    item_name: decl.name.name.clone(),
                                    implementation_symbol: format!(
                                        "{impl_identity}::associated_type::{}",
                                        decl.name.name
                                    ),
                                    comptime_value: None,
                                    associated_type_value: match &decl.body {
                                        Some(TypeDeclBody::Alias { ty }) => Some(type_pattern(
                                            ty,
                                            &replacements,
                                            &type_constructor_map,
                                            &type_aliases,
                                        )),
                                        _ => None,
                                    },
                                }),
                                DeclKind::Const {
                                    name,
                                    comptime: false,
                                    ..
                                } => Some(TraitItemImplementation {
                                    slot_id: slot_id(
                                        &trait_identity,
                                        "associated_const",
                                        &name.name,
                                    ),
                                    kind: "associated_const".into(),
                                    item_name: name.name.clone(),
                                    implementation_symbol: symbol(&name.name, item_decl.span),
                                    associated_type_value: None,
                                    comptime_value: None,
                                }),
                                _ => None,
                            },
                        })
                        .collect::<Vec<_>>();
                    // 実装が書かなかったメソッドは、検査で補った既定の本体の実行コードを指す。
                    for (name, body) in
                        default_methods(modules, &package, dependencies, &trait_identity)
                    {
                        if item_implementations
                            .iter()
                            .any(|item| item.kind == "method" && item.item_name == *name)
                        {
                            continue;
                        }
                        let local = match source
                            .implementation_symbols
                            .get(&(source_impl_identity.clone(), name.to_owned()))
                        {
                            Some(symbol) => symbol.clone(),
                            None => {
                                // 書かれたメソッドがあれば、その名前から実装の接頭辞を得る。
                                let written = impl_decl.items.iter().find_map(|item| {
                                    let ImplItem::Function(function) = item else {
                                        return None;
                                    };
                                    let prefix = source
                                        .checked_symbols
                                        .get(&function.span)?
                                        .strip_suffix(function.name.name.as_str())?;
                                    Some(format!("{prefix}{name}"))
                                });
                                let label = super::driver::normalize_impl_target_for_match;
                                let arguments = explicit_arguments
                                    .iter()
                                    .map(|argument| label(argument))
                                    .collect::<Vec<_>>();
                                let local = written.unwrap_or_else(|| {
                                    local_impl_item_symbol(
                                        &trait_ref.name.name,
                                        &label(&self_type),
                                        &arguments,
                                        name,
                                    )
                                });
                                if !source.function_names.contains(&local) {
                                    continue;
                                }
                                if is_source_set {
                                    format!("root.{module_path}.{local}")
                                } else {
                                    local
                                }
                            }
                        };
                        let slot = slot_id(&trait_identity, "method", name);
                        codegen_fingerprints.push(ImplCodegenFingerprint {
                            impl_identity: impl_identity.clone(),
                            item_slot_id: slot.clone(),
                            implementation_sha256: format!("{:x}", Sha256::digest(body.as_bytes())),
                        });
                        item_implementations.push(TraitItemImplementation {
                            slot_id: slot,
                            kind: "method".into(),
                            item_name: name.to_owned(),
                            implementation_symbol: package_code_symbol(&package, &local),
                            associated_type_value: None,
                            comptime_value: None,
                        });
                    }
                    // 型検査で補った既定値も、実装が供給する確定値として発行する。
                    for binding in source
                        .comptime_bindings
                        .get(&impl_decl.span)
                        .into_iter()
                        .flatten()
                    {
                        let slot = slot_id(&trait_identity, "associated_const", &binding.name);
                        let local = if is_source_set {
                            format!("root.{module_path}.{}", binding.symbol)
                        } else {
                            binding.symbol.clone()
                        };
                        let value_bytes = serde_json::to_vec(&binding.value).map_err(|error| {
                            TraitArtifactExportError::InvalidImportedContract(error.to_string())
                        })?;
                        codegen_fingerprints.push(ImplCodegenFingerprint {
                            impl_identity: impl_identity.clone(),
                            item_slot_id: slot.clone(),
                            implementation_sha256: format!("{:x}", Sha256::digest(value_bytes)),
                        });
                        item_implementations.push(TraitItemImplementation {
                            slot_id: slot,
                            kind: "associated_const".into(),
                            item_name: binding.name.clone(),
                            implementation_symbol: package_code_symbol(&package, &local),
                            associated_type_value: None,
                            comptime_value: Some(binding.value.clone()),
                        });
                    }
                    for item in &impl_decl.items {
                        let (item_name, source) = match item {
                            ImplItem::Function(function) => {
                                (function.name.name.as_str(), function.render())
                            }
                            ImplItem::Decl(item_decl) => match &item_decl.kind {
                                DeclKind::Fn { signature } => {
                                    (signature.name.name.as_str(), signature.render())
                                }
                                DeclKind::Const {
                                    name,
                                    value,
                                    comptime: false,
                                    ..
                                } => (name.name.as_str(), value.render()),
                                _ => continue,
                            },
                        };
                        codegen_fingerprints.push(ImplCodegenFingerprint {
                            impl_identity: impl_identity.clone(),
                            item_slot_id: slot_id(
                                &trait_identity,
                                match item {
                                    ImplItem::Decl(item_decl)
                                        if matches!(item_decl.kind, DeclKind::Const { .. }) =>
                                    {
                                        "associated_const"
                                    }
                                    _ => "method",
                                },
                                item_name,
                            ),
                            implementation_sha256: format!(
                                "{:x}",
                                Sha256::digest(source.as_bytes())
                            ),
                        });
                    }
                    impls.push(ImplExport {
                        impl_identity,
                        definition_package: package.clone(),
                        module_path: module_path.into(),
                        trait_identity,
                        self_type,
                        explicit_arguments,
                        input_patterns: std::iter::once(type_pattern(
                            &impl_decl.target,
                            &replacements,
                            &type_constructor_map,
                            &type_aliases,
                        ))
                        .chain(trait_ref.args.iter().map(|argument| {
                            type_pattern(
                                argument,
                                &replacements,
                                &type_constructor_map,
                                &type_aliases,
                            )
                        }))
                        .collect(),
                        generic_parameters: impl_decl
                            .generics
                            .iter()
                            .enumerate()
                            .map(|(index, _)| format!("$g{index}"))
                            .collect(),
                        requirements: export_impl_requirements(
                            &impl_decl.where_clause,
                            &identities,
                            &replacements,
                            &type_constructor_map,
                            &type_aliases,
                        )?,
                        item_implementations,
                    });
                }
                _ => {}
            }
        }
        source_scopes.insert(module_path, identities);
    }

    let exported_traits = traits
        .iter()
        .chain(
            dependencies
                .into_iter()
                .flat_map(|snapshot| &snapshot.traits),
        )
        .map(|declaration| (&declaration.identity, declaration))
        .collect::<BTreeMap<_, _>>();
    for implementation in &mut impls {
        if let Some(declaration) = exported_traits.get(&implementation.trait_identity) {
            export_associated_type_defaults(implementation, declaration);
        }
    }

    let mut proof_bindings = Vec::new();
    for source in modules
        .iter()
        .filter(|source| !embedded::owns(&source.path))
    {
        for site in &source.proof_sites {
            let witness = &site.witness;
            // 標準のReaderとWriterの実装はMIR内のwitnessで実行時ABIに結び付く。
            // 配布パッケージが提供するトレイト実装としては登録しない。
            // 内蔵モジュールと言語組み込みの演算子の実装も、このパッケージが提供するものではない。
            if witness.is_native_io_resource()
                || super::driver::operator_traits::is_builtin_impl(&witness.impl_identity)
                || witness
                    .impl_identity
                    .strip_prefix("root.")
                    .is_some_and(embedded::owns_implementation)
            {
                continue;
            }
            let owner = if witness.trait_definition_package == "<current>" {
                &package_id
            } else {
                &witness.trait_definition_package
            };
            let identity = format!(
                "{owner}::{}::{}#{}@{}",
                witness.trait_module_path,
                witness.trait_declaration_name,
                witness.trait_declaration_id,
                witness.trait_schema_version
            );
            let trait_identity = trait_definitions
                .get(&identity)
                .or_else(|| {
                    (!is_source_set)
                        .then(|| {
                            source_scopes[source.path.as_str()].get(&witness.trait_declaration_name)
                        })
                        .flatten()
                })
                .cloned()
                .ok_or_else(|| {
                    TraitArtifactExportError::UnresolvedTrait(
                        witness.trait_declaration_name.clone(),
                    )
                })?;
            let local_impl = source
                .impl_aliases
                .get(&witness.impl_identity)
                .unwrap_or(&witness.impl_identity);
            let impl_identity = local_to_exported_impl
                .get(local_impl)
                .or_else(|| {
                    // このモジュールの実装は、パッケージ名を付けない名前で登録してある。
                    local_impl
                        .strip_prefix(&format!("{package_id}::{}::", source.path))
                        .and_then(|local| local_to_exported_impl.get(local))
                })
                .cloned()
                .or_else(|| {
                    impls
                        .iter()
                        .any(|implementation| implementation.impl_identity == witness.impl_identity)
                        .then(|| witness.impl_identity.clone())
                })
                .ok_or_else(|| {
                    TraitArtifactExportError::DuplicateImplIdentity(format!(
                        "proof references unavailable impl {}",
                        witness.impl_identity,
                    ))
                })?;
            let function = if is_source_set {
                format!("root.{}.{}", source.path, site.function)
            } else {
                site.function.clone()
            };
            let proof_id = if is_source_set {
                format!("dict-ref:{}:{}", source.path, site.dict_ref)
            } else {
                format!("dict-ref:{}", site.dict_ref)
            };
            proof_bindings.push(ObligationProofBinding {
                owner_identity: format!("function:{function}"),
                obligation_slot_id: format!("dict-ref:{}", site.ordinal),
                proof_id,
                goal: CanonicalGoal {
                    trait_identity,
                    self_type: witness.self_type.clone(),
                    explicit_arguments: witness.explicit_args.clone(),
                },
                impl_identity,
            });
        }
    }

    let mut artifact = TraitEnvironmentArtifact {
        schema: TRAIT_ENVIRONMENT_SCHEMA.into(),
        package,
        runtime_profile: None,
        orphan_policy_version: ORPHAN_POLICY_VERSION.into(),
        witness_abi_version: TRAIT_WITNESS_SCHEMA.into(),
        solver_policy_version: TRAIT_SOLVER_SCHEMA.into(),
        compiler_fingerprint: fingerprints.compiler,
        stdlib_fingerprint: fingerprints.stdlib,
        source_fingerprint: fingerprints.source,
        dependency_environment_sha256: dependencies
            .map(|snapshot| snapshot.environment_sha256.clone()),
        dependency_package_identities: dependencies
            .into_iter()
            .flat_map(|snapshot| snapshot.packages.iter())
            .map(PackageIdentity::canonical_id)
            .collect(),
        dependency_impl_identities: dependencies
            .into_iter()
            .flat_map(|snapshot| snapshot.impls.iter())
            .map(|exported| exported.impl_identity.clone())
            .collect(),
        type_constructors,
        type_declarations: Vec::new(),
        public_type_aliases: Vec::new(),
        public_trait_aliases: Vec::new(),
        public_functions: Vec::new(),
        returned_callables: None,
        scoped_io_borrows: None,
        sync_ownership: None,
        public_function_aliases: Vec::new(),
        public_values: Vec::new(),
        public_value_aliases: Vec::new(),
        traits,
        impls,
        codegen_fingerprints,
        proof_bindings,
        impl_set_sha256: String::new(),
    };
    artifact.refresh_impl_set_sha256()?;
    artifact.validate()?;
    Ok(artifact)
}

fn local_comptime_lengths(module: &Module, typed_module: &TypedModule) -> HashMap<String, i64> {
    let names = module
        .decls
        .iter()
        .filter_map(|decl| {
            let DeclKind::Let {
                pattern,
                comptime: true,
                ..
            } = &decl.kind
            else {
                return None;
            };
            let PatternKind::Var(ident) = &pattern.kind else {
                return None;
            };
            Some(ident.name.as_str())
        })
        .collect::<HashSet<_>>();
    typed_module
        .module_bindings
        .iter()
        .filter_map(|binding| {
            if !names.contains(binding.name.as_str()) {
                return None;
            }
            Some((binding.name.clone(), evaluated_length(&binding.value)?))
        })
        .chain(
            typed_module
                .comptime_projection_lengths
                .iter()
                .map(|(key, length)| (key.clone(), *length)),
        )
        .collect()
}

fn normalize_array_length(length: &mut TypeArrayLength, lengths: &HashMap<String, i64>) {
    rewrite_array_length(length, &|name| lengths.get(name).copied());
}

fn rewrite_array_length(length: &mut TypeArrayLength, resolve: &dyn Fn(&str) -> Option<i64>) {
    let value = match &length.kind {
        TypeArrayLengthKind::Literal { value } => Some(*value),
        TypeArrayLengthKind::Name { name } => resolve(&name.name),
        TypeArrayLengthKind::Projection { .. } => resolve(&length.raw),
    };
    if let Some(value) = value {
        length.kind = TypeArrayLengthKind::Literal { value };
        length.raw = value.to_string();
    }
}

pub(in crate::typeck) fn normalize_declaration_array_lengths(
    decl: &mut crate::parser::ast::Decl,
    resolve: &dyn Fn(&str) -> Option<i64>,
) {
    rewrite_declaration_array_lengths(decl, &mut |length| rewrite_array_length(length, resolve));
}

pub(in crate::typeck) fn rewrite_declaration_array_lengths(
    decl: &mut crate::parser::ast::Decl,
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    let mut normalize = |ty: &mut TypeAnnot| {
        rewrite_annotation_with_lengths(ty, &mut |_| {}, lengths);
    };
    match &mut decl.kind {
        DeclKind::Trait(declaration) => rewrite_trait_array_lengths(declaration, lengths),
        DeclKind::Impl(implementation) => {
            normalize(&mut implementation.target);
            if let Some(trait_ref) = &mut implementation.trait_ref {
                trait_ref.args.iter_mut().for_each(&mut normalize);
            }
            normalize_bounds(&mut implementation.where_clause, &mut normalize);
            for item in &mut implementation.items {
                match item {
                    ImplItem::Function(function) => {
                        rewrite_function_types_with_lengths(function, |_| None, lengths)
                    }
                    ImplItem::Decl(declaration) => {
                        rewrite_declaration_array_lengths(declaration, lengths)
                    }
                }
            }
        }
        DeclKind::Type { .. } | DeclKind::Struct(_) | DeclKind::Enum(_) => {
            rewrite_declaration_types_with_lengths(decl, |_| None, lengths);
        }
        DeclKind::Const {
            type_annotation, ..
        } => normalize(type_annotation),
        DeclKind::Let {
            type_annotation: Some(ty),
            ..
        }
        | DeclKind::Var {
            type_annotation: Some(ty),
            ..
        } => normalize(ty),
        _ => {}
    }
}

pub(super) fn normalize_trait_array_lengths(
    declaration: &mut TraitDecl,
    lengths: &HashMap<String, i64>,
) {
    rewrite_trait_array_lengths(declaration, &mut |length| {
        normalize_array_length(length, lengths)
    });
}

pub(in crate::typeck) fn rewrite_trait_array_lengths(
    declaration: &mut TraitDecl,
    lengths: &mut dyn FnMut(&mut TypeArrayLength),
) {
    let mut normalize = |ty: &mut TypeAnnot| {
        rewrite_annotation_with_lengths(ty, &mut |_| {}, lengths);
    };
    normalize_bounds(&mut declaration.where_clause, &mut normalize);
    for item in &mut declaration.items {
        match &mut item.kind {
            TraitItemKind::Function { signature, .. } => {
                for param in &mut signature.params {
                    if let Some(ty) = &mut param.type_annotation {
                        normalize(ty);
                    }
                }
                if let Some(ty) = &mut signature.ret_type {
                    normalize(ty);
                }
                normalize_bounds(&mut signature.where_clause, &mut normalize);
            }
            TraitItemKind::AssociatedConst {
                type_annotation, ..
            } => normalize(type_annotation),
            TraitItemKind::AssociatedType {
                bounds, default, ..
            } => {
                for bound in bounds {
                    bound.args.iter_mut().for_each(&mut normalize);
                }
                if let Some(ty) = default {
                    normalize(ty);
                }
            }
        }
    }
}

/// トレイトの宣言が制約に書いたトレイトを順に渡す。
pub(in crate::typeck) fn trait_bounds_mut(
    declaration: &mut TraitDecl,
) -> impl Iterator<Item = &mut TraitRef> {
    let TraitDecl {
        where_clause,
        items,
        ..
    } = declaration;
    predicate_bounds_mut(where_clause).chain(items.iter_mut().flat_map(|item| {
        let (predicates, bounds) = match &mut item.kind {
            TraitItemKind::Function { signature, .. } => {
                (signature.where_clause.as_mut_slice(), Default::default())
            }
            TraitItemKind::AssociatedType { bounds, .. } => {
                (Default::default(), bounds.as_mut_slice())
            }
            TraitItemKind::AssociatedConst { .. } => Default::default(),
        };
        predicate_bounds_mut(predicates).chain(bounds)
    }))
}

pub(in crate::typeck) fn predicate_bounds_mut(
    predicates: &mut [WherePredicate],
) -> impl Iterator<Item = &mut TraitRef> {
    predicates.iter_mut().flat_map(|predicate| match predicate {
        WherePredicate::TypeBound { bounds, .. } => bounds.as_mut_slice(),
        WherePredicate::Trait { trait_ref } => std::slice::from_mut(trait_ref),
    })
}

/// 利用側の名前に左右されない、別のパッケージのトレイトの名前。
/// 標準のトレイトは、どのパッケージでも同じ名前で引ける。
fn imported_bound_name(identity: &TraitIdentity) -> String {
    if identity.definition_package == PackageIdentity::language() {
        return identity.declaration_name.clone();
    }
    package_trait_symbol(
        &identity.definition_package,
        &identity.module_path,
        &identity.declaration_name,
    )
}

fn normalize_bounds(predicates: &mut [WherePredicate], normalize: &mut impl FnMut(&mut TypeAnnot)) {
    for predicate in predicates {
        let traits = match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                normalize(target);
                bounds.as_mut_slice()
            }
            WherePredicate::Trait { trait_ref } => std::slice::from_mut(trait_ref),
        };
        for reference in traits {
            reference.args.iter_mut().for_each(&mut *normalize);
        }
    }
}

pub(super) fn package_type_declarations(
    module: &Module,
    module_path: &str,
    type_names: &HashMap<String, String>,
    lengths: &HashMap<String, i64>,
) -> Vec<PackageTypeDeclaration> {
    module
        .decls
        .iter()
        .filter_map(|declaration| {
            let mut resolved;
            let declaration = if type_names.is_empty() && lengths.is_empty() {
                declaration
            } else {
                resolved = declaration.clone();
                rewrite_declaration_types_with_lengths(
                    &mut resolved,
                    |name| export_type_name(type_names, name),
                    &mut |length| normalize_array_length(length, lengths),
                );
                &resolved
            };
            let (name, rendered) = match &declaration.kind {
                DeclKind::Type { decl } => (&decl.name.name, decl.render()),
                DeclKind::Struct(decl) => (&decl.name.name, decl.render()),
                DeclKind::Enum(decl) => (&decl.name.name, decl.render()),
                _ => return None,
            };
            Some(PackageTypeDeclaration {
                module_path: module_path.trim_start_matches("::").to_owned(),
                name: name.clone(),
                declaration: artifact_source_paths(rendered),
                type_syntax: TypeSyntaxVersion::Grouped,
                is_public: declaration.visibility == Visibility::Public,
            })
        })
        .collect()
}

pub(super) fn public_function_exports(
    module: &Module,
    typed_module: &TypedModule,
    module_path: &str,
    source: Option<&str>,
    type_names: &HashMap<String, String>,
    lengths: &HashMap<String, i64>,
) -> Vec<PackageFunctionExport> {
    let checked_functions = typed_module
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect::<HashMap<_, _>>();
    typed_module
        .functions
        .iter()
        .filter(|function| function.is_public && function.name != "main")
        .filter_map(|checked| {
            let method = public_method(module, checked);
            let declaration = match method {
                Some((_, function)) => function,
                None => module.functions.iter().find(|function| {
                    function.binding_key() == checked.name && function.qualified_name.is_none()
                })?,
            };
            let mut resolved;
            let declaration = if let Some((implementation, function)) = method {
                resolved = standalone_method(implementation, function, type_names, lengths);
                &resolved
            } else if type_names.is_empty() && lengths.is_empty() { declaration } else {
                resolved = declaration.clone();
                rewrite_function_types_with_lengths(
                    &mut resolved,
                    |name| export_type_name(type_names, name),
                    &mut |length| normalize_array_length(length, lengths),
                );
                &resolved
            };
            let mut generics = if method.is_some() {
                declaration
                    .generics
                    .iter()
                    .map(|generic| generic.name.clone())
                    .collect()
            } else {
                checked.generic_parameters.clone()
            };
            let mut inferred = BTreeMap::new();
            let mut signature_type = |annotation: Option<&TypeAnnot>, ty: &str| {
                if let Some(annotation) = annotation {
                    return annotation.render();
                }
                let mut rendered = String::new();
                let mut rest = ty;
                while let Some((prefix, suffix)) = rest.split_once("'t") {
                    rendered.push_str(prefix);
                    let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
                    if digits == 0 {
                        rendered.push_str("'t");
                        rest = suffix;
                        continue;
                    }
                    let generic =
                        inferred
                            .entry(suffix[..digits].to_owned())
                            .or_insert_with(|| {
                                let mut index = generics.len();
                                let name = loop {
                                    let candidate = format!("Inferred{index}");
                                    if !generics.contains(&candidate) {
                                        break candidate;
                                    }
                                    index += 1;
                                };
                                generics.push(name.clone());
                                name
                            });
                    rendered.push_str(generic);
                    rest = &suffix[digits..];
                }
                rendered.push_str(rest);
                rendered
            };
            let parameters = declaration
                .params
                .iter()
                .zip(&checked.params)
                .map(|(param, ty)| {
                    let name = match (&param.external_label, &param.pattern.kind) {
                        (Some(label), PatternKind::Var(ident)) => {
                            format!("{} {}", label.name, ident.name)
                        }
                        (_, PatternKind::Var(ident)) => ident.name.clone(),
                        _ => "_".into(),
                    };
                    let ty = signature_type(param.type_annotation.as_ref(), &ty.ty);
                    let default = param
                        .default
                        .as_ref()
                        .filter(|value| portable_dependency_default(value))
                        .and_then(|value| {
                            source?.get(value.span.start as usize..value.span.end as usize)
                        });
                    match default {
                        Some(default) => format!("{name}: {ty} = {default}"),
                        None => format!("{name}: {ty}"),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let result = signature_type(declaration.ret_type.as_ref(), &checked.return_type);
            let generics = if generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", generics.join(", "))
            };
            let requirements = if declaration.where_clause.is_empty() {
                String::new()
            } else {
                format!(
                    " where {}",
                    declaration
                        .where_clause
                        .iter()
                        .map(WherePredicate::render)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let asynchronous = if declaration.is_async { "async " } else { "" };
            let safety = if declaration.is_unsafe { "unsafe " } else { "" };
            let defaults = declaration
                .params
                .iter()
                .enumerate()
                .filter_map(|(position, param)| {
                    param.default.as_ref()?;
                    let name = package_default_code_name(&checked.name, position);
                    Some((position, *checked_functions.get(name.as_str())?))
                })
                .collect::<Vec<_>>();
            let attribute = if declaration.attrs.iter().any(|attr| attr.name.name == "must_use") {
                "@must_use\n"
            } else {
                ""
            };
            let scheme = checked.scheme_id.and_then(|id| typed_module.schemes.get(id));
            let call_effects = checked.exported_call_effects(scheme);
            Some(PackageFunctionExport {
                module_path: module_path.trim_start_matches("::").to_owned(),
                name: checked.name.clone(),
                method: method.map(|(implementation, function)| PackageMethod {
                    owner: method_owner(implementation),
                    name: function.name.name.clone(),
                    is_prop: function.is_prop,
                }),
                linked_name: None,
                type_syntax: TypeSyntaxVersion::Grouped,
                signature: artifact_source_paths(format!(
                    "{attribute}{asynchronous}{safety}fn {}{generics}({parameters}) -> {result}{requirements}",
                    method.map_or(&checked.name, |(_, function)| &function.name.name)
                )),
                trait_bindings: BTreeMap::new(),
                effects: checked.effects.clone(),
                effects_complete: Some(call_effects.complete),
                call_effects: Some(call_effects),
                future_effects: scheme
                    .map(|scheme| scheme.future_contract.clone())
                    .filter(|contract| !contract.is_empty()),
                default_inputs: defaults
                    .iter()
                    .filter(|(_, implementation)| !implementation.params.is_empty())
                    .map(|(position, implementation)| {
                        let inputs = checked
                            .params
                            .iter()
                            .take(declaration.params.len())
                            .enumerate()
                            .filter_map(|(index, param)| {
                                implementation
                                    .params
                                    .iter()
                                    .any(|input| input.span == param.span)
                                    .then_some(index)
                            })
                            .collect();
                        (*position, inputs)
                    })
                    .collect(),
                dictionaries: export_callable_dictionaries(checked),
                default_dictionaries: defaults
                    .iter()
                    .filter_map(|(position, implementation)| {
                        let dictionaries = export_callable_dictionaries(implementation);
                        (!dictionaries.is_empty()).then_some((*position, dictionaries))
                    })
                    .collect(),
                default_effects_complete: defaults
                    .iter()
                    .map(|(position, implementation)| (*position, !implementation.unresolved_effects))
                    .collect(),
                default_effects: defaults
                    .into_iter()
                    .map(|(position, implementation)| (position, implementation.effects.clone()))
                    .collect(),
            })
        })
        .collect()
}

fn export_trait_parameter_default_functions(
    module: &Module,
    typed: &TypedModule,
    path: &str,
    types: &HashMap<String, String>,
    lengths: &HashMap<String, i64>,
) -> HashMap<String, (PackageFunctionExport, HashSet<String>)> {
    let functions = typed
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect::<HashMap<_, _>>();
    parameter_default_functions(module, true)
        .chain(method_body_functions(module))
        .filter_map(|mut function| {
            let checked = *functions.get(function.name.name.as_str())?;
            rewrite_function_types_with_lengths(
                &mut function,
                |name| export_type_name(types, name),
                &mut |length| normalize_array_length(length, lengths),
            );
            let traits = function_trait_names(&function);
            let code = function.name.name.clone();
            let name = "__RemlTraitParameterDefault".to_owned();
            let signature = FunctionSignature {
                name: Ident {
                    name: name.clone(),
                    span: function.name.span,
                },
                qualified_name: None,
                generics: function.generics,
                params: function.params,
                varargs: false,
                ret_type: function.ret_type,
                where_clause: function.where_clause,
                effect: None,
                is_async: false,
                is_unsafe: function.is_unsafe,
                is_prop: false,
                span: function.span,
            };
            let scheme = checked.scheme_id.and_then(|id| typed.schemes.get(id));
            let call_effects = checked.exported_call_effects(scheme);
            let export = PackageFunctionExport {
                method: None,
                module_path: path.to_owned(),
                name,
                signature: artifact_source_paths(signature.render()),
                type_syntax: TypeSyntaxVersion::Grouped,
                trait_bindings: BTreeMap::new(),
                linked_name: Some(code.clone()),
                effects: checked.effects.clone(),
                effects_complete: Some(call_effects.complete),
                call_effects: Some(call_effects),
                future_effects: scheme
                    .map(|scheme| scheme.future_contract.clone())
                    .filter(|contract| !contract.is_empty()),
                default_effects: BTreeMap::new(),
                default_effects_complete: BTreeMap::new(),
                default_inputs: BTreeMap::new(),
                dictionaries: export_callable_dictionaries(checked),
                default_dictionaries: BTreeMap::new(),
            };
            Some((code, (export, traits)))
        })
        .collect()
}

fn export_callable_dictionaries(
    function: &crate::semantics::typed::TypedFunction,
) -> Vec<PackageDictionaryParameter> {
    function
        .dict_params
        .iter()
        .map(|dictionary| PackageDictionaryParameter {
            name: dictionary.name.clone(),
            trait_module: dictionary.trait_module.clone(),
            trait_name: dictionary.trait_name.clone(),
            trait_package: dictionary
                .trait_package
                .clone()
                .filter(|package| package != "<current>"),
            trait_arguments: dictionary.trait_arguments.clone(),
            target_ty: dictionary.target_ty.clone(),
            param_index: dictionary.param_index,
            implementation_tags: dictionary
                .impl_candidates
                .iter()
                .map(|candidate| (candidate.impl_identity.clone(), candidate.tag))
                .collect(),
        })
        .collect()
}

fn export_type_name(type_names: &HashMap<String, String>, name: &str) -> Option<String> {
    type_names
        .get(name)
        .or_else(|| {
            name.contains("::")
                .then(|| type_names.get(&name.replace("::", ".")))
                .flatten()
        })
        .cloned()
}

/// Caller-side expansion of dependency defaults is limited to expressions with no names to resolve.
pub(crate) fn portable_dependency_default(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(literal) => match &literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => elements.iter().all(portable_dependency_default),
            LiteralKind::Repeat { value, length } => {
                matches!(length.kind, TypeArrayLengthKind::Literal { .. })
                    && portable_dependency_default(value)
            }
            LiteralKind::Record { type_name, fields } => {
                type_name.is_none()
                    && fields
                        .iter()
                        .all(|field| portable_dependency_default(&field.value))
            }
            _ => true,
        },
        ExprKind::Unary {
            operator: UnaryOp::Not | UnaryOp::Neg,
            expr,
        } => portable_dependency_default(expr),
        ExprKind::Binary {
            operator,
            left,
            right,
        } if !matches!(operator, BinaryOp::PipeOp | BinaryOp::Custom(_)) => {
            portable_dependency_default(left) && portable_dependency_default(right)
        }
        _ => false,
    }
}

fn collect_type_constructors(
    declarations: &[crate::parser::ast::Decl],
    package: &PackageIdentity,
    module_path: &str,
) -> Vec<TypeConstructorIdentity> {
    declarations
        .iter()
        .filter_map(|decl| {
            let (name, arity, kind) = match &decl.kind {
                DeclKind::Type { decl } => match &decl.body {
                    Some(TypeDeclBody::Alias { .. }) => return None,
                    Some(TypeDeclBody::Newtype { .. }) => {
                        (&decl.name.name, decl.generics.len(), "newtype")
                    }
                    Some(TypeDeclBody::Sum { .. }) => (&decl.name.name, decl.generics.len(), "sum"),
                    None => (&decl.name.name, decl.generics.len(), "abstract"),
                },
                DeclKind::Struct(decl) => (&decl.name.name, decl.generics.len(), "struct"),
                DeclKind::Enum(decl) => (&decl.name.name, decl.generics.len(), "enum"),
                _ => return None,
            };
            Some(TypeConstructorIdentity {
                definition_package: package.clone(),
                module_path: module_path.into(),
                declaration_name: name.clone(),
                declaration_id: format!("{module_path}::{name}"),
                arity,
                kind: kind.into(),
            })
        })
        .collect()
}

fn collect_type_aliases(
    declarations: &[crate::parser::ast::Decl],
) -> BTreeMap<String, (Vec<String>, TypeAnnot)> {
    declarations
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Type { decl } => match &decl.body {
                Some(TypeDeclBody::Alias { ty }) => Some((
                    decl.name.name.clone(),
                    (
                        decl.generics
                            .iter()
                            .map(|generic| generic.name.clone())
                            .collect(),
                        ty.clone(),
                    ),
                )),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn type_pattern(
    annotation: &TypeAnnot,
    generic_replacements: &BTreeMap<&str, String>,
    constructors: &BTreeMap<String, TypeConstructorIdentity>,
    aliases: &BTreeMap<String, (Vec<String>, TypeAnnot)>,
) -> CanonicalTypePattern {
    type_pattern_inner(
        annotation,
        generic_replacements,
        constructors,
        aliases,
        &[],
        0,
    )
}

pub(super) fn source_impl_input_patterns<'a>(
    annotations: impl IntoIterator<Item = &'a TypeAnnot>,
    generics: &[Ident],
    aliases: &BTreeMap<String, (Vec<String>, TypeAnnot)>,
) -> Vec<CanonicalTypePattern> {
    let replacements = generics
        .iter()
        .enumerate()
        .map(|(index, generic)| (generic.name.as_str(), format!("$g{index}")))
        .collect();
    let constructors = BTreeMap::new();
    annotations
        .into_iter()
        .map(|annotation| type_pattern(annotation, &replacements, &constructors, aliases))
        .collect()
}

/// 関連型を照合するとき、関数型の型引数を実装全体の型引数へ持ち出さないための判定。
pub(super) fn uses_outer_function_binder(annotation: &TypeAnnot, binders: &[&[Ident]]) -> bool {
    type_pattern_inner(
        annotation,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        binders,
        0,
    )
    .has_open_binder()
}

pub(super) fn function_binder_index<'a>(
    name: &str,
    binders: impl DoubleEndedIterator<Item = &'a [Ident]>,
) -> Option<(usize, usize)> {
    binders.rev().enumerate().find_map(|(depth, scope)| {
        scope
            .iter()
            .position(|parameter| parameter.name == name)
            .map(|index| (depth, index))
    })
}

fn type_pattern_inner(
    annotation: &TypeAnnot,
    generic_replacements: &BTreeMap<&str, String>,
    constructors: &BTreeMap<String, TypeConstructorIdentity>,
    aliases: &BTreeMap<String, (Vec<String>, TypeAnnot)>,
    binders: &[&[Ident]],
    depth: usize,
) -> CanonicalTypePattern {
    if depth >= reml_contracts::trait_environment::MAX_TYPE_PATTERN_DEPTH {
        return CanonicalTypePattern::Constructor {
            name: String::new(),
            identity: None,
            arguments: vec![],
        };
    }
    let lower = |argument: &TypeAnnot| {
        type_pattern_inner(
            argument,
            generic_replacements,
            constructors,
            aliases,
            binders,
            depth + 1,
        )
    };
    let structural = |shape: &str,
                      labels: Vec<String>,
                      constants: Vec<String>,
                      arguments: Vec<CanonicalTypePattern>| {
        CanonicalTypePattern::Structural {
            shape: shape.into(),
            labels,
            constants,
            arguments,
        }
    };
    let constructor = |name: &str, arguments: Vec<CanonicalTypePattern>| {
        let identity = constructors.get(name).cloned();
        let name = if identity.is_none() && arguments.is_empty() {
            crate::primitive_names::builtin_label(name).unwrap_or(name)
        } else {
            name
        };
        CanonicalTypePattern::Constructor {
            name: identity.as_ref().map_or_else(
                || name.to_owned(),
                |identity| identity.declaration_name.clone(),
            ),
            identity,
            arguments,
        }
    };
    match &annotation.kind {
        TypeKind::Ident { name } => {
            if let Some((depth, index)) = function_binder_index(&name.name, binders.iter().copied())
            {
                CanonicalTypePattern::Bound { depth, index }
            } else if let Some(replacement) = generic_replacements.get(name.name.as_str()) {
                let index = replacement
                    .strip_prefix("$g")
                    .and_then(|value| value.parse().ok())
                    .expect("impl generic replacement must be canonical");
                CanonicalTypePattern::Generic { index }
            } else if let Some(expanded) =
                expand_alias_pattern(&name.name, &[], constructors, aliases, depth + 1)
            {
                expanded
            } else {
                constructor(&name.name, vec![])
            }
        }
        TypeKind::Literal { value } => structural(
            "literal",
            vec![],
            vec![match value {
                TypeLiteral::Int { value, .. } => format!("int:{value}"),
                TypeLiteral::String { value } => format!("string:{value}"),
            }],
            vec![],
        ),
        TypeKind::Array { element, length } => structural(
            "array",
            vec![],
            vec![match &length.kind {
                TypeArrayLengthKind::Literal { value } => value.to_string(),
                TypeArrayLengthKind::Name { name } => name.name.clone(),
                TypeArrayLengthKind::Projection { .. } => length.raw.clone(),
            }],
            vec![lower(element)],
        ),
        TypeKind::App { callee, args } => {
            let arguments = args.iter().map(lower).collect::<Vec<_>>();
            expand_alias_pattern(&callee.name, &arguments, constructors, aliases, depth + 1)
                .unwrap_or_else(|| constructor(&callee.name, arguments))
        }
        TypeKind::Projection {
            self_type,
            trait_ref,
            item,
        }
        | TypeKind::WitnessProjection {
            self_type,
            trait_ref,
            item,
        } => structural(
            "projection",
            vec![trait_ref.name.name.clone(), item.name.clone()],
            vec![],
            std::iter::once(self_type.as_ref())
                .chain(trait_ref.args.iter())
                .map(lower)
                .collect(),
        ),
        TypeKind::Tuple { elements } => structural(
            "tuple",
            elements
                .iter()
                .map(|element| {
                    element
                        .label
                        .as_ref()
                        .map(|label| label.name.clone())
                        .unwrap_or_default()
                })
                .collect(),
            vec![],
            elements.iter().map(|element| lower(&element.ty)).collect(),
        ),
        TypeKind::Record { fields } => structural(
            "record",
            fields
                .iter()
                .map(|field| field.label.name.clone())
                .collect(),
            vec![],
            fields.iter().map(|field| lower(&field.ty)).collect(),
        ),
        TypeKind::Slice { element } => structural("slice", vec![], vec![], vec![lower(element)]),
        TypeKind::Ref { target, mutable } => structural(
            "ref",
            vec![],
            vec![if *mutable { "mutable" } else { "shared" }.into()],
            vec![lower(target)],
        ),
        TypeKind::Fn {
            generics,
            params,
            param_labels,
            ret,
            requires_unsafe,
        } => {
            let labels = params
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    param_labels
                        .get(index)
                        .and_then(Option::as_ref)
                        .map(|label| label.name.clone())
                        .unwrap_or_default()
                })
                .collect();
            let arguments = params.iter().chain(std::iter::once(ret.as_ref()));
            if generics.is_empty() {
                let constants = if *requires_unsafe { vec!["unsafe".into()] } else { vec![] };
                structural("function", labels, constants, arguments.map(lower).collect())
            } else {
                let mut nested = binders.to_vec();
                nested.push(generics);
                CanonicalTypePattern::QuantifiedFunction {
                    arity: generics.len(),
                    requires_unsafe: *requires_unsafe,
                    labels,
                    arguments: arguments
                        .map(|argument| {
                            type_pattern_inner(
                                argument,
                                generic_replacements,
                                constructors,
                                aliases,
                                &nested,
                                depth + 1,
                            )
                        })
                        .collect(),
                }
            }
        }
        TypeKind::Union { variants } => structural(
            "union",
            vec![],
            vec![],
            variants
                .iter()
                .map(|variant| match variant {
                    TypeUnionVariant::Type { ty } => lower(ty),
                    TypeUnionVariant::Variant { name, payload, .. } => match payload {
                        None => structural(
                            "variant",
                            vec![],
                            vec![name.name.clone(), "unit".into()],
                            vec![],
                        ),
                        Some(VariantPayload::Record { fields }) => structural(
                            "variant",
                            fields
                                .iter()
                                .map(|field| field.label.name.clone())
                                .collect(),
                            vec![name.name.clone(), "record".into()],
                            fields.iter().map(|field| lower(&field.ty)).collect(),
                        ),
                        Some(VariantPayload::Tuple { elements }) => structural(
                            "variant",
                            elements
                                .iter()
                                .map(|element| {
                                    element
                                        .label
                                        .as_ref()
                                        .map(|label| label.name.clone())
                                        .unwrap_or_default()
                                })
                                .collect(),
                            vec![name.name.clone(), "tuple".into()],
                            elements.iter().map(|element| lower(&element.ty)).collect(),
                        ),
                    },
                })
                .collect(),
        ),
    }
}

fn expand_alias_pattern(
    name: &str,
    arguments: &[CanonicalTypePattern],
    constructors: &BTreeMap<String, TypeConstructorIdentity>,
    aliases: &BTreeMap<String, (Vec<String>, TypeAnnot)>,
    depth: usize,
) -> Option<CanonicalTypePattern> {
    let (parameters, body) = aliases.get(name)?;
    if parameters.len() != arguments.len() {
        return None;
    }
    let replacements = parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| (parameter.as_str(), format!("$g{index}")))
        .collect::<BTreeMap<_, _>>();
    let pattern = type_pattern_inner(body, &replacements, constructors, aliases, &[], depth);
    Some(instantiate_type_pattern(pattern, arguments))
}

fn export_associated_type_defaults(implementation: &mut ImplExport, declaration: &TraitExport) {
    let arguments = &implementation.input_patterns[1..];
    if arguments.len() != declaration.generic_parameters.len() {
        return;
    }
    for item in &declaration.items {
        let Some(TraitAssociatedItemContract::Type {
            default: Some(default),
            ..
        }) = &item.associated_contract
        else {
            continue;
        };
        if implementation
            .item_implementations
            .iter()
            .any(|entry| entry.slot_id == item.slot_id)
        {
            continue;
        }
        implementation
            .item_implementations
            .push(TraitItemImplementation {
                slot_id: item.slot_id.clone(),
                kind: item.kind.clone(),
                item_name: item.name.clone(),
                implementation_symbol: format!(
                    "{}::associated_type::{}",
                    implementation.impl_identity, item.name
                ),
                associated_type_value: Some(instantiate_type_pattern(default.clone(), arguments)),
                comptime_value: None,
            });
    }
}

fn instantiate_type_pattern(
    pattern: CanonicalTypePattern,
    arguments: &[CanonicalTypePattern],
) -> CanonicalTypePattern {
    rewrite_pattern_bindings(pattern, 0, &|binding, nested| {
        let CanonicalTypePattern::Generic { index } = binding else {
            return binding;
        };
        let argument = arguments[index].clone();
        if nested == 0 {
            return argument;
        }
        // 本体にある量化をまたいでも、実引数の束縛先を保つ。
        rewrite_pattern_bindings(argument, 0, &|binding, inside_argument| match binding {
            CanonicalTypePattern::Bound { depth, index } if depth >= inside_argument => {
                CanonicalTypePattern::Bound {
                    depth: depth + nested,
                    index,
                }
            }
            _ => binding,
        })
    })
}

fn rewrite_pattern_bindings(
    mut pattern: CanonicalTypePattern,
    nested: usize,
    rewrite: &impl Fn(CanonicalTypePattern, usize) -> CanonicalTypePattern,
) -> CanonicalTypePattern {
    let (children, depth) = match &mut pattern {
        CanonicalTypePattern::Generic { .. } | CanonicalTypePattern::Bound { .. } => {
            return rewrite(pattern, nested);
        }
        CanonicalTypePattern::Constructor { arguments, .. }
        | CanonicalTypePattern::Structural { arguments, .. } => (arguments, nested),
        CanonicalTypePattern::QuantifiedFunction { arguments, .. } => (arguments, nested + 1),
    };
    *children = std::mem::take(children)
        .into_iter()
        .map(|child| rewrite_pattern_bindings(child, depth, rewrite))
        .collect();
    pattern
}

fn trait_identity(
    package: &PackageIdentity,
    module_path: &str,
    declaration: &TraitDecl,
) -> TraitIdentity {
    TraitIdentity {
        definition_package: if embedded::owns(module_path) {
            PackageIdentity::language()
        } else {
            package.clone()
        },
        module_path: module_path.into(),
        declaration_name: declaration.name.name.clone(),
        declaration_id: format!("{module_path}::{}", declaration.name.name),
        schema_version: 1,
    }
}

fn slot_id(identity: &TraitIdentity, kind: &str, name: &str) -> String {
    format!("{}::{kind}::{name}", identity.canonical_id())
}

fn semantic_impl_identity(trait_name: &str, self_type: &str, arguments: &[String]) -> String {
    if arguments.len() == 1 && arguments[0] == self_type {
        format!("{trait_name}::{self_type}")
    } else {
        format!("{trait_name}<{}>::{self_type}", arguments.join(","))
    }
}

fn normalize_code_type_label(label: &str) -> String {
    match label {
        "Int" | "i8" | "i16" | "i32" | "i64" | "isize" => "i64".into(),
        "String" | "Str" | "Text" => "Str".into(),
        "Unit" => "()".into(),
        _ => label.into(),
    }
}

/// 既定の本体を持つメソッドの名前と、その本体を表す文字列。
///
/// 依存パッケージのトレイトでは、本体の代わりに宣言したパッケージとその関数で表す。
fn default_methods<'a>(
    modules: &'a [TraitArtifactModule],
    package: &'a PackageIdentity,
    dependencies: Option<&'a reml_contracts::trait_environment::TraitEnvironmentSnapshot>,
    identity: &'a TraitIdentity,
) -> impl Iterator<Item = (&'a str, String)> {
    let inherited = dependencies
        .into_iter()
        .flat_map(|snapshot| &snapshot.traits)
        .filter(move |declaration| declaration.identity == *identity)
        .flat_map(|declaration| &declaration.items)
        .filter(|item| item.kind == "method" && item.has_default)
        .map(|item| {
            let body = method_body_name(&identity.declaration_name, &item.name);
            let owner = identity.definition_package.canonical_id();
            (item.name.as_str(), format!("{owner}::{body}"))
        });
    modules
        .iter()
        .filter(move |source| {
            identity.definition_package == *package
                && source.path.trim_start_matches("::") == identity.module_path
        })
        .flat_map(|source| &source.declarations)
        .filter_map(move |decl| match &decl.kind {
            DeclKind::Trait(declaration) if declaration.name.name == identity.declaration_name => {
                Some(&declaration.items)
            }
            _ => None,
        })
        .flatten()
        .filter_map(|item| match &item.kind {
            TraitItemKind::Function {
                signature,
                default_body: Some(body),
            } => Some((signature.name.name.as_str(), body.render())),
            _ => None,
        })
        .chain(inherited)
}

fn local_impl_item_symbol(
    trait_name: &str,
    self_type: &str,
    arguments: &[String],
    item_name: &str,
) -> String {
    let self_type = normalize_code_type_label(self_type);
    let arguments = arguments
        .iter()
        .map(|argument| normalize_code_type_label(argument))
        .collect::<Vec<_>>();
    if arguments.len() == 1 && arguments[0] == self_type {
        format!("impl__{self_type}__{item_name}")
    } else {
        format!(
            "impl__{}__{}__{}__{}",
            trait_name.replace("::", "__").replace('.', "__"),
            arguments.join("__"),
            self_type,
            item_name
        )
    }
}

pub(crate) fn package_code_symbol(package: &PackageIdentity, local_symbol: &str) -> String {
    package_symbol(&package.canonical_id(), local_symbol)
}

pub(in crate::typeck) fn package_symbol(package_id: &str, local_symbol: &str) -> String {
    let digest = format!("{:x}", Sha256::digest(package_id.as_bytes()));
    format!("pkg__{}__{local_symbol}", &digest[..16])
}

pub(crate) fn package_trait_symbol(
    package: &PackageIdentity,
    module_path: &str,
    name: &str,
) -> String {
    package_code_symbol(package, &format!("{module_path}.{name}"))
}

fn export_requirements(
    predicates: &[WherePredicate],
    identities: &BTreeMap<String, TraitIdentity>,
    replacements: &BTreeMap<&str, String>,
) -> Result<Vec<CanonicalGoal>, TraitArtifactExportError> {
    let mut goals = Vec::new();
    for predicate in predicates {
        match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                let self_type = replace_type_tokens(&target.render(), replacements);
                for bound in bounds {
                    let identity = identities.get(&bound.name.name).cloned().ok_or_else(|| {
                        TraitArtifactExportError::UnresolvedTrait(bound.name.name.clone())
                    })?;
                    let explicit_arguments = if bound.args.is_empty() {
                        vec![self_type.clone()]
                    } else {
                        bound
                            .args
                            .iter()
                            .map(|argument| replace_type_tokens(&argument.render(), replacements))
                            .collect()
                    };
                    goals.push(CanonicalGoal {
                        trait_identity: identity,
                        self_type: self_type.clone(),
                        explicit_arguments,
                    });
                }
            }
            WherePredicate::Trait { trait_ref } => {
                let identity = identities
                    .get(&trait_ref.name.name)
                    .cloned()
                    .ok_or_else(|| {
                        TraitArtifactExportError::UnresolvedTrait(trait_ref.name.name.clone())
                    })?;
                let explicit_arguments = trait_ref
                    .args
                    .iter()
                    .map(|argument| replace_type_tokens(&argument.render(), replacements))
                    .collect::<Vec<_>>();
                let Some(self_type) = explicit_arguments.first().cloned() else {
                    continue;
                };
                goals.push(CanonicalGoal {
                    trait_identity: identity,
                    self_type,
                    explicit_arguments,
                });
            }
        }
    }
    Ok(goals)
}

fn export_impl_requirements(
    predicates: &[WherePredicate],
    identities: &BTreeMap<String, TraitIdentity>,
    replacements: &BTreeMap<&str, String>,
    constructors: &BTreeMap<String, TypeConstructorIdentity>,
    aliases: &BTreeMap<String, (Vec<String>, TypeAnnot)>,
) -> Result<Vec<ImplRequirementExport>, TraitArtifactExportError> {
    let goals = export_requirements(predicates, identities, replacements)?;
    let mut patterns = Vec::new();
    for predicate in predicates {
        match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                let self_pattern = type_pattern(target, replacements, constructors, aliases);
                for bound in bounds {
                    let explicit_patterns = if bound.args.is_empty() {
                        vec![self_pattern.clone()]
                    } else {
                        bound
                            .args
                            .iter()
                            .map(|argument| {
                                type_pattern(argument, replacements, constructors, aliases)
                            })
                            .collect()
                    };
                    patterns.push(
                        std::iter::once(self_pattern.clone())
                            .chain(explicit_patterns)
                            .collect::<Vec<_>>(),
                    );
                }
            }
            WherePredicate::Trait { trait_ref } => {
                let explicit_patterns = trait_ref
                    .args
                    .iter()
                    .map(|argument| type_pattern(argument, replacements, constructors, aliases))
                    .collect::<Vec<_>>();
                let Some(self_pattern) = explicit_patterns.first().cloned() else {
                    continue;
                };
                patterns.push(
                    std::iter::once(self_pattern)
                        .chain(explicit_patterns)
                        .collect(),
                );
            }
        }
    }
    if goals.len() != patterns.len() {
        return Err(TraitArtifactExportError::InvalidImportedContract(
            "impl requirement goal/pattern count mismatch".into(),
        ));
    }
    Ok(goals
        .into_iter()
        .zip(patterns)
        .map(|(goal, input_patterns)| ImplRequirementExport {
            goal,
            input_patterns,
        })
        .collect())
}

fn replace_type_tokens(label: &str, replacements: &BTreeMap<&str, String>) -> String {
    let mut result = String::with_capacity(label.len());
    let mut token = String::new();
    let flush = |token: &mut String, result: &mut String| {
        if token.is_empty() {
            return;
        }
        result.push_str(
            replacements
                .get(token.as_str())
                .map(String::as_str)
                .unwrap_or(token),
        );
        token.clear();
    };
    for character in label.chars() {
        if character.is_alphanumeric() || character == '_' {
            token.push(character);
        } else {
            flush(&mut token, &mut result);
            result.push(character);
        }
    }
    flush(&mut token, &mut result);
    result
}
