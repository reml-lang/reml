//! Validates an impl declaration against its trait contract before solving.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use crate::parser::ast::{
    DeclKind, EffectAnnotation, Function, FunctionSignature, ImplItem, Module, TraitDecl,
    TraitItemKind, TypeAnnot, WherePredicate,
};
use crate::span::Span;
use crate::typeck::driver::trait_defaults::{constants_in_defaults, unresolvable_self_defaults};
use crate::typeck::driver::source_modules::{embedded, traits::display_bound_name};
use crate::typeck::driver::normalize_effect_tag_name;
use crate::typeck::trait_artifact::{predicate_bounds_mut, rewrite_declaration_array_lengths};

use super::model::{ImplIdentity, StructuredTraitRef, TraitIdentity, TraitObligationKey};

#[derive(Debug, Clone)]
pub(crate) enum ConformanceIssueKind {
    UnknownTrait,
    GenericArity {
        expected: usize,
        actual: usize,
    },
    MissingMethod,
    ExtraMethod,
    DuplicateMethod,
    SignatureMismatch {
        expected: String,
        actual: String,
    },
    ArgumentLabelMismatch {
        expected: Option<String>,
        actual: String,
    },
    MissingAssociatedConst,
    ExtraAssociatedConst,
    DuplicateAssociatedConst,
    AssociatedConstStageMismatch {
        comptime: bool,
    },
    AssociatedConstTypeMismatch {
        expected: String,
        actual: String,
    },
    MissingAssociatedType,
    ExtraAssociatedType,
    DuplicateAssociatedType,
    SupertraitUnknown,
    DefaultSelfUnavailable,
    /// 既定の引数が使う関連定数の名前。
    DefaultConstUnavailable(String),
    SupertraitCycle {
        path: String,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct ConformanceIssue {
    pub kind: ConformanceIssueKind,
    pub trait_name: String,
    pub item_name: Option<String>,
    pub span: Span,
    pub related_span: Option<Span>,
}

#[derive(Debug, Clone)]
struct MethodContract<'a> {
    signature: &'a FunctionSignature,
    has_default: bool,
    span: Span,
}

struct ConstContract<'a> {
    type_annotation: &'a TypeAnnot,
    comptime: bool,
    has_default: bool,
    span: Span,
}

struct AssociatedTypeContract<'a> {
    default: Option<&'a TypeAnnot>,
    span: Span,
}

enum ImplMethod<'a> {
    Function(&'a Function),
    Signature(&'a FunctionSignature),
}

impl ImplMethod<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Function(function) => function.name.name.as_str(),
            Self::Signature(signature) => signature.name.name.as_str(),
        }
    }

    fn span(&self) -> Span {
        match self {
            Self::Function(function) => function.span,
            Self::Signature(signature) => signature.span,
        }
    }

    fn generics_len(&self) -> usize {
        match self {
            Self::Function(function) => function.generics.len(),
            Self::Signature(signature) => signature.generics.len(),
        }
    }

    fn generic_names(&self) -> Vec<&str> {
        match self {
            Self::Function(function) => function
                .generics
                .iter()
                .map(|generic| generic.name.as_str())
                .collect(),
            Self::Signature(signature) => signature
                .generics
                .iter()
                .map(|generic| generic.name.as_str())
                .collect(),
        }
    }

    fn params(&self) -> &[crate::parser::ast::Param] {
        match self {
            Self::Function(function) => &function.params,
            Self::Signature(signature) => &signature.params,
        }
    }

    fn ret_type(&self) -> Option<&TypeAnnot> {
        match self {
            Self::Function(function) => function.ret_type.as_ref(),
            Self::Signature(signature) => signature.ret_type.as_ref(),
        }
    }

    fn is_async(&self) -> bool {
        match self {
            Self::Function(function) => function.is_async,
            Self::Signature(signature) => signature.is_async,
        }
    }

    fn is_unsafe(&self) -> bool {
        match self {
            Self::Function(function) => function.is_unsafe,
            Self::Signature(signature) => signature.is_unsafe,
        }
    }

    fn effect(&self) -> Option<&EffectAnnotation> {
        match self {
            Self::Function(function) => function.effect.as_ref(),
            Self::Signature(signature) => signature.effect.as_ref(),
        }
    }

    fn where_clause(&self) -> &[WherePredicate] {
        match self {
            Self::Function(function) => &function.where_clause,
            Self::Signature(signature) => &signature.where_clause,
        }
    }

    fn varargs(&self) -> bool {
        match self {
            Self::Function(_) => false,
            Self::Signature(signature) => signature.varargs,
        }
    }

    fn render(&self) -> String {
        match self {
            // `Function::render` appends the body; diagnostics compare signatures only.
            Self::Function(function) => FunctionSignature {
                name: function.name.clone(),
                qualified_name: function.qualified_name.clone(),
                generics: function.generics.clone(),
                params: function.params.clone(),
                varargs: false,
                ret_type: function.ret_type.clone(),
                where_clause: function.where_clause.clone(),
                effect: function.effect.clone(),
                is_async: function.is_async,
                is_unsafe: function.is_unsafe,
                is_prop: function.is_prop,
                span: function.span,
            }
            .render(),
            Self::Signature(signature) => signature.render(),
        }
    }
}

/// Builds structured identities for trait and impl declarations in the module and checks conformance.
pub(crate) fn validate_module_with_imported(
    module: &Module,
    imported_traits: &[TraitDecl],
    mut resolve_array_length: impl FnMut(&mut crate::parser::ast::TypeArrayLength),
    standard_type: impl Fn(&str) -> Option<String>,
    trait_identity: impl Fn(&str) -> Option<String>,
) -> (Vec<ImplIdentity>, Vec<ConformanceIssue>) {
    let module_path = module
        .header
        .as_ref()
        .map(|header| header.path.render())
        .unwrap_or_else(|| "<anonymous>".to_string());
    let mut traits = imported_traits
        .iter()
        .map(|trait_decl| (trait_decl.name.name.clone(), trait_decl))
        .collect::<BTreeMap<_, _>>();
    let local_declarations = module
        .decls
        .iter()
        .filter(|decl| matches!(decl.kind, DeclKind::Trait(_) | DeclKind::Impl(_)))
        .cloned()
        .map(|mut decl| {
            rewrite_declaration_array_lengths(&mut decl, &mut resolve_array_length);
            match &mut decl.kind {
                DeclKind::Trait(declaration) => {
                    embedded::qualify_trait_types(declaration, &standard_type);
                }
                DeclKind::Impl(declaration) => {
                    embedded::qualify_impl_types(declaration, &standard_type);
                }
                _ => {}
            }
            decl
        })
        .collect::<Vec<_>>();
    traits.extend(
        local_declarations
            .iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::Trait(trait_decl) => Some((trait_decl.name.name.clone(), trait_decl)),
                _ => None,
            }),
    );
    let mut identities = Vec::new();
    let mut issues = Vec::new();

    validate_supertrait_graph(module, &traits, &mut issues);
    for decl in &local_declarations {
        let DeclKind::Trait(declaration) = &decl.kind else {
            continue;
        };
        for item in &declaration.items {
            let TraitItemKind::Function { signature, .. } = &item.kind else {
                continue;
            };
            issues.extend(
                constants_in_defaults(declaration, signature)
                    .into_iter()
                    .map(|(name, span)| ConformanceIssue {
                        kind: ConformanceIssueKind::DefaultConstUnavailable(name),
                        trait_name: declaration.name.name.clone(),
                        item_name: Some(signature.name.name.clone()),
                        span,
                        related_span: Some(signature.span),
                    }),
            );
            issues.extend(
                unresolvable_self_defaults(signature).map(|span| ConformanceIssue {
                    kind: ConformanceIssueKind::DefaultSelfUnavailable,
                    trait_name: declaration.name.name.clone(),
                    item_name: Some(signature.name.name.clone()),
                    span,
                    related_span: Some(signature.span),
                }),
            );
        }
    }

    for decl in &local_declarations {
        let DeclKind::Impl(impl_decl) = &decl.kind else {
            continue;
        };
        let Some(trait_ref) = &impl_decl.trait_ref else {
            continue;
        };
        let trait_name = trait_ref.name.name.clone();
        let Some(trait_decl) = traits.get(&trait_name).copied() else {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::UnknownTrait,
                trait_name,
                item_name: None,
                span: trait_ref.span,
                related_span: None,
            });
            continue;
        };

        if trait_ref.args.len() != trait_decl.generics.len() {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::GenericArity {
                    expected: trait_decl.generics.len(),
                    actual: trait_ref.args.len(),
                },
                trait_name: trait_name.clone(),
                item_name: None,
                span: trait_ref.span,
                related_span: Some(trait_decl.span),
            });
            continue;
        }

        let identity = TraitIdentity::local(module_path.clone(), trait_name.clone());
        identities.push(ImplIdentity {
            head: TraitObligationKey {
                trait_ref: StructuredTraitRef {
                    identity,
                    arguments: trait_ref.args.iter().map(TypeAnnot::render).collect(),
                },
                target: impl_decl.target.render(),
            },
            definition_module: module_path.clone(),
            definition_span: impl_decl.span,
            requirements: Vec::new(),
        });
        validate_impl_items(trait_decl, impl_decl, &trait_identity, &mut issues);
    }
    (identities, issues)
}

/// 標準の関数が契約で要求する、宣言のない制約。これらの関数を呼ぶ汎用関数も `where` に書く。
const STANDARD_CONSTRAINTS: [&str; 7] = [
    "Debug", "Eq", "Floating", "Integer", "Numeric", "Ord", "Show",
];

/// Reports the traits named in `where` clauses that no visible declaration defines.
///
/// Items that default expansion copies from a trait of another module are skipped, because their
/// bounds use the names visible in that module.
pub(crate) fn unknown_bounds(
    module: &Module,
    known: impl Fn(&str) -> bool,
) -> Vec<ConformanceIssue> {
    let mut clauses = module
        .functions
        .iter()
        .map(|function| function.where_clause.as_slice())
        .collect::<Vec<_>>();
    for decl in &module.decls {
        match &decl.kind {
            DeclKind::Trait(declaration) => {
                clauses.extend(
                    declaration
                        .items
                        .iter()
                        .filter_map(|item| match &item.kind {
                            TraitItemKind::Function { signature, .. } => {
                                Some(signature.where_clause.as_slice())
                            }
                            _ => None,
                        }),
                );
            }
            DeclKind::Impl(declaration) => {
                clauses.push(&declaration.where_clause);
                clauses.extend(declaration.items.iter().filter_map(|item| match item {
                    ImplItem::Function(function)
                        if declaration.span.start <= function.span.start
                            && function.span.end <= declaration.span.end =>
                    {
                        Some(function.where_clause.as_slice())
                    }
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    let mut reported = BTreeSet::new();
    clauses
        .into_iter()
        .flatten()
        .filter_map(|predicate| match predicate {
            WherePredicate::TypeBound { bounds, .. } => Some(bounds),
            WherePredicate::Trait { .. } => None,
        })
        .flatten()
        .filter(|bound| {
            let name = bound.name.name.as_str();
            !STANDARD_CONSTRAINTS.contains(&name) && !known(name)
        })
        .filter(|bound| reported.insert((bound.span.start, bound.name.name.clone())))
        .map(|bound| ConformanceIssue {
            kind: ConformanceIssueKind::UnknownTrait,
            trait_name: bound.name.name.clone(),
            item_name: None,
            span: bound.span,
            related_span: None,
        })
        .collect()
}

fn validate_supertrait_graph(
    module: &Module,
    traits: &BTreeMap<String, &TraitDecl>,
    issues: &mut Vec<ConformanceIssue>,
) {
    let local_traits = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(trait_decl) => Some(trait_decl.name.name.as_str()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let edges = traits
        .iter()
        .map(|(name, declaration)| {
            let parents = declaration
                .where_clause
                .iter()
                .flat_map(|predicate| match predicate {
                    WherePredicate::TypeBound { bounds, .. } => bounds.iter().collect::<Vec<_>>(),
                    WherePredicate::Trait { trait_ref } => vec![trait_ref],
                })
                .collect::<Vec<_>>();
            (name.clone(), parents)
        })
        .collect::<BTreeMap<_, _>>();

    for name in &local_traits {
        let declaration = traits[*name];
        for parent in &edges[*name] {
            if !traits.contains_key(&parent.name.name) {
                issues.push(ConformanceIssue {
                    kind: ConformanceIssueKind::SupertraitUnknown,
                    trait_name: (*name).to_string(),
                    item_name: Some(parent.name.name.clone()),
                    span: parent.span,
                    related_span: Some(declaration.span),
                });
            }
        }
    }

    fn visit(
        current: &str,
        edges: &BTreeMap<String, Vec<&crate::parser::ast::TraitRef>>,
        visiting: &mut Vec<String>,
        completed: &mut BTreeSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(position) = visiting.iter().position(|name| name == current) {
            let mut cycle = visiting[position..].to_vec();
            cycle.push(current.to_string());
            return Some(cycle);
        }
        if completed.contains(current) {
            return None;
        }
        visiting.push(current.to_string());
        if let Some(parents) = edges.get(current) {
            for parent in parents {
                if edges.contains_key(&parent.name.name) {
                    if let Some(cycle) = visit(&parent.name.name, edges, visiting, completed) {
                        return Some(cycle);
                    }
                }
            }
        }
        visiting.pop();
        completed.insert(current.to_string());
        None
    }

    let mut completed = BTreeSet::new();
    let mut emitted = BTreeSet::new();
    for name in local_traits {
        let mut visiting = Vec::new();
        if let Some(cycle) = visit(name, &edges, &mut visiting, &mut completed) {
            let path = cycle.join(" -> ");
            if emitted.insert(path.clone()) {
                issues.push(ConformanceIssue {
                    kind: ConformanceIssueKind::SupertraitCycle { path },
                    trait_name: name.to_string(),
                    item_name: None,
                    span: traits[name].span,
                    related_span: None,
                });
            }
        }
    }
}

fn validate_impl_items(
    trait_decl: &TraitDecl,
    impl_decl: &crate::parser::ast::ImplDecl,
    trait_identity: &dyn Fn(&str) -> Option<String>,
    issues: &mut Vec<ConformanceIssue>,
) {
    let trait_name = trait_decl.name.name.clone();
    let mut contracts = BTreeMap::new();
    let mut const_contracts = BTreeMap::new();
    let mut associated_type_contracts = BTreeMap::new();
    for item in &trait_decl.items {
        match &item.kind {
            TraitItemKind::Function {
                signature,
                default_body,
            } => {
                contracts.insert(
                    signature.name.name.clone(),
                    MethodContract {
                        signature,
                        has_default: default_body.is_some(),
                        span: item.span,
                    },
                );
            }
            TraitItemKind::AssociatedType { name, default, .. } => {
                associated_type_contracts.insert(
                    name.name.clone(),
                    AssociatedTypeContract {
                        default: default.as_ref(),
                        span: item.span,
                    },
                );
            }
            TraitItemKind::AssociatedConst {
                comptime,
                name,
                type_annotation,
                default,
            } => {
                const_contracts.insert(
                    name.name.clone(),
                    ConstContract {
                        type_annotation,
                        comptime: *comptime,
                        has_default: default.is_some(),
                        span: item.span,
                    },
                );
            }
        }
    }

    let mut methods: BTreeMap<String, ImplMethod<'_>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut consts = BTreeMap::new();
    let mut seen_consts = BTreeSet::new();
    let mut associated_types = BTreeMap::new();
    let mut seen_associated_types = BTreeSet::new();
    for item in &impl_decl.items {
        let method = match item {
            ImplItem::Function(function) => Some(ImplMethod::Function(function)),
            ImplItem::Decl(decl) => match &decl.kind {
                DeclKind::Fn { signature } => Some(ImplMethod::Signature(signature)),
                DeclKind::Type { decl } => {
                    if !seen_associated_types.insert(decl.name.name.clone()) {
                        issues.push(ConformanceIssue {
                            kind: ConformanceIssueKind::DuplicateAssociatedType,
                            trait_name: trait_name.clone(),
                            item_name: Some(decl.name.name.clone()),
                            span: decl.span,
                            related_span: associated_types
                                .get(&decl.name.name)
                                .map(|(_, span): &(&TypeAnnot, Span)| *span),
                        });
                    } else if let Some(crate::parser::ast::TypeDeclBody::Alias { ty }) = &decl.body
                    {
                        associated_types.insert(decl.name.name.clone(), (ty, decl.span));
                    }
                    None
                }
                DeclKind::Const {
                    comptime,
                    name,
                    type_annotation,
                    ..
                } => {
                    if !seen_consts.insert(name.name.clone()) {
                        issues.push(ConformanceIssue {
                            kind: ConformanceIssueKind::DuplicateAssociatedConst,
                            trait_name: trait_name.clone(),
                            item_name: Some(name.name.clone()),
                            span: decl.span,
                            related_span: consts
                                .get(&name.name)
                                .map(|(_, _, span): &(&TypeAnnot, bool, Span)| *span),
                        });
                    } else {
                        consts.insert(name.name.clone(), (type_annotation, *comptime, decl.span));
                    }
                    None
                }
                _ => None,
            },
        };
        let Some(method) = method else { continue };
        let name = method.name().to_string();
        if !seen.insert(name.clone()) {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::DuplicateMethod,
                trait_name: trait_name.clone(),
                item_name: Some(name),
                span: method.span(),
                related_span: methods.get(method.name()).map(ImplMethod::span),
            });
            continue;
        }
        methods.insert(name, method);
    }

    let mut trait_substitution = trait_decl
        .generics
        .iter()
        .zip(
            impl_decl
                .trait_ref
                .as_ref()
                .into_iter()
                .flat_map(|reference| reference.args.iter()),
        )
        .map(|(generic, argument)| (generic.name.clone(), argument.render()))
        .collect::<HashMap<_, _>>();
    // `Self` and associated types mean the same thing on both sides of the contract. The trait's
    // type parameters are only substituted on the trait side: an impl may reuse their names.
    let mut impl_substitution =
        HashMap::from([("Self".to_string(), impl_decl.target.render())]);
    trait_substitution.extend(impl_substitution.clone());
    for (name, contract) in &associated_type_contracts {
        let selected = associated_types
            .get(name)
            .map(|(ty, _)| *ty)
            .or(contract.default);
        if let Some(selected) = selected {
            let selected = normalize_rendered_type(&selected.render(), &trait_substitution);
            // The parser spells `Self.Item` as `Self::Item`.
            let projection = format!("Self::{name}");
            trait_substitution.insert(name.clone(), selected.clone());
            trait_substitution.insert(projection.clone(), selected.clone());
            impl_substitution.insert(name.clone(), selected.clone());
            impl_substitution.insert(projection, selected);
        }
    }
    // `via(Trait<Args> for Self)::Item` names the same type as `Self.Item` inside this contract.
    let own_projections = impl_decl.trait_ref.as_ref().map(|reference| {
        let own = normalize_rendered_type(&reference.render(), &impl_substitution);
        let target = normalize_rendered_type(&impl_decl.target.render(), &impl_substitution);
        [
            format!("<{target}as{own}>::"),
            format!("via({own}for{target})::"),
        ]
    });

    for (name, contract) in &contracts {
        let Some(method) = methods.get(name) else {
            if !contract.has_default {
                issues.push(ConformanceIssue {
                    kind: ConformanceIssueKind::MissingMethod,
                    trait_name: trait_name.clone(),
                    item_name: Some(name.clone()),
                    span: impl_decl.span,
                    related_span: Some(contract.span),
                });
            }
            continue;
        };
        if let Some((expected, actual)) = signature_mismatch(
            contract.signature,
            method,
            &trait_substitution,
            &impl_substitution,
            own_projections
                .as_ref()
                .map_or(&[], |projections| projections),
            trait_identity,
        ) {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::SignatureMismatch { expected, actual },
                trait_name: trait_name.clone(),
                item_name: Some(name.clone()),
                span: method.span(),
                related_span: Some(contract.span),
            });
        }
        for (expected, actual) in contract.signature.params.iter().zip(method.params()) {
            if let Some(label) = &actual.external_label {
                let name = expected.call_name();
                if name.is_none_or(|name| name.name != label.name) {
                    issues.push(ConformanceIssue {
                        kind: ConformanceIssueKind::ArgumentLabelMismatch {
                            expected: name.map(|name| name.name.clone()),
                            actual: label.name.clone(),
                        },
                        trait_name: trait_name.clone(),
                        item_name: Some(method.name().to_owned()),
                        span: label.span,
                        related_span: Some(name.map_or(expected.span, |name| name.span)),
                    });
                }
            }
        }
    }
    for (name, method) in methods {
        if !contracts.contains_key(&name) {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::ExtraMethod,
                trait_name: trait_name.clone(),
                item_name: Some(name),
                span: method.span(),
                related_span: Some(trait_decl.span),
            });
        }
    }

    for (name, contract) in &const_contracts {
        let Some((actual_type, comptime, actual_span)) = consts.remove(name) else {
            if !contract.has_default {
                issues.push(ConformanceIssue {
                    kind: ConformanceIssueKind::MissingAssociatedConst,
                    trait_name: trait_name.clone(),
                    item_name: Some(name.clone()),
                    span: impl_decl.span,
                    related_span: Some(contract.span),
                });
            }
            continue;
        };
        if comptime != contract.comptime {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::AssociatedConstStageMismatch {
                    comptime: contract.comptime,
                },
                trait_name: trait_name.clone(),
                item_name: Some(name.clone()),
                span: actual_span,
                related_span: Some(contract.span),
            });
        }
        let expected =
            normalize_rendered_type(&contract.type_annotation.render(), &trait_substitution);
        let actual = normalize_rendered_type(&actual_type.render(), &impl_substitution);
        if expected != actual {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::AssociatedConstTypeMismatch { expected, actual },
                trait_name: trait_name.clone(),
                item_name: Some(name.clone()),
                span: actual_span,
                related_span: Some(contract.span),
            });
        }
    }
    for (name, (_, _, span)) in consts {
        issues.push(ConformanceIssue {
            kind: ConformanceIssueKind::ExtraAssociatedConst,
            trait_name: trait_name.clone(),
            item_name: Some(name),
            span,
            related_span: Some(trait_decl.span),
        });
    }

    for (name, contract) in &associated_type_contracts {
        if !associated_types.contains_key(name) && contract.default.is_none() {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::MissingAssociatedType,
                trait_name: trait_name.clone(),
                item_name: Some(name.clone()),
                span: impl_decl.span,
                related_span: Some(contract.span),
            });
        }
    }
    for (name, (_, span)) in associated_types {
        if !associated_type_contracts.contains_key(&name) {
            issues.push(ConformanceIssue {
                kind: ConformanceIssueKind::ExtraAssociatedType,
                trait_name: trait_name.clone(),
                item_name: Some(name),
                span,
                related_span: Some(trait_decl.span),
            });
        }
    }
}

fn signature_mismatch(
    expected: &FunctionSignature,
    actual: &ImplMethod<'_>,
    base_trait_substitution: &HashMap<String, String>,
    base_impl_substitution: &HashMap<String, String>,
    own_projections: &[String],
    trait_identity: &dyn Fn(&str) -> Option<String>,
) -> Option<(String, String)> {
    let mut trait_substitution = base_trait_substitution.clone();
    for (index, generic) in expected.generics.iter().enumerate() {
        trait_substitution.insert(generic.name.clone(), format!("$M{index}"));
    }
    let mut actual_substitution = base_impl_substitution.clone();
    for (index, name) in actual.generic_names().into_iter().enumerate() {
        actual_substitution.insert(name.to_string(), format!("$M{index}"));
    }
    // 項目の名前は選ばれた型に置き換わっているので、投影の前置きを外せばその型になる。
    let annotation = |annotation: Option<&TypeAnnot>, substitution: &HashMap<String, String>| {
        own_projections.iter().fold(
            normalize_annotation(annotation, substitution),
            |rendered, prefix| rendered.replace(prefix, ""),
        )
    };
    let expected_params = expected
        .params
        .iter()
        .map(|param| annotation(param.type_annotation.as_ref(), &trait_substitution))
        .collect::<Vec<_>>();
    let actual_params = actual
        .params()
        .iter()
        .map(|param| annotation(param.type_annotation.as_ref(), &actual_substitution))
        .collect::<Vec<_>>();
    let expected_return = annotation(expected.ret_type.as_ref(), &trait_substitution);
    let actual_return = annotation(actual.ret_type(), &actual_substitution);
    let expected_effect = normalize_effect(expected.effect.as_ref());
    let actual_effect = normalize_effect(actual.effect());
    let expected_where =
        normalize_where_clause(&expected.where_clause, &trait_substitution, trait_identity);
    let actual_where =
        normalize_where_clause(actual.where_clause(), &actual_substitution, trait_identity);
    let mismatch = expected.generics.len() != actual.generics_len()
        || expected_params != actual_params
        || expected_return != actual_return
        || expected.varargs != actual.varargs()
        || expected_effect != actual_effect
        || expected_where != actual_where
        || expected.is_async != actual.is_async()
        || expected.is_unsafe != actual.is_unsafe();
    mismatch.then(|| {
        let mut expected = expected.clone();
        for bound in predicate_bounds_mut(&mut expected.where_clause) {
            bound.name.name = display_bound_name(&bound.name.name).to_owned();
        }
        (expected.render(), actual.render())
    })
}

fn normalize_effect(effect: Option<&EffectAnnotation>) -> Vec<String> {
    let mut tags = effect
        .into_iter()
        .flat_map(|annotation| annotation.tags.iter())
        .map(|tag| normalize_effect_tag_name(&tag.name))
        .collect::<Vec<_>>();
    tags.sort();
    tags.dedup();
    tags
}

fn normalize_where_clause(
    predicates: &[WherePredicate],
    substitution: &HashMap<String, String>,
    trait_identity: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    // 同じトレイトを、宣言と実装が別の名前で書くことがある。
    let mut predicates = predicates.to_vec();
    for bound in predicate_bounds_mut(&mut predicates) {
        if let Some(identity) = trait_identity(&bound.name.name) {
            let mut hasher = DefaultHasher::new();
            identity.hash(&mut hasher);
            bound.name.name = format!("$B{:x}", hasher.finish());
        }
    }
    let mut normalized = predicates
        .iter()
        .map(|predicate| normalize_rendered_type(&predicate.render(), substitution))
        .collect::<Vec<_>>();
    normalized.sort();
    normalized
}

fn normalize_annotation(
    annotation: Option<&TypeAnnot>,
    substitution: &HashMap<String, String>,
) -> String {
    let Some(annotation) = annotation else {
        return "_".to_string();
    };
    normalize_rendered_type(annotation.render().as_str(), substitution)
}

fn normalize_rendered_type(rendered: &str, substitution: &HashMap<String, String>) -> String {
    let mut output = String::new();
    let mut token = String::new();
    let flush = |token: &mut String, output: &mut String| {
        if token.is_empty() {
            return;
        }
        if let Some(replacement) = substitution.get(token.as_str()) {
            output.extend(replacement.chars().filter(|ch| !ch.is_whitespace()));
        } else {
            // 標準の契約は型の内部表記で書かれるため、ソースの型名にそろえて比べる。
            output.push_str(
                reml_contracts::canonical_language_profile::builtin_type_source_name(token)
                    .unwrap_or(token),
            );
        }
        token.clear();
    };
    let mut chars = rendered.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_alphanumeric() || ch == '_' || ch == '\'' {
            token.push(ch);
        } else if ch == ':' && token == "Self" && chars.next_if_eq(&':').is_some() {
            // `Self::Item` is a single projection, not `Self` followed by `Item`.
            token.push_str("::");
        } else {
            flush(&mut token, &mut output);
            if !ch.is_whitespace() {
                output.push(ch);
            }
        }
    }
    flush(&mut token, &mut output);
    output
}
