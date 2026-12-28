//! `impl<T> Named for Pair<T> where T: Named` のような、条件付きの実装へ辞書を渡す。
//!
//! 実装のメソッドは、`where` の制約ごとに辞書を1つ受け取る。直接の呼び出しでは、型検査の証明に
//! 含まれる入れ子の証明から辞書を作る。実装そのものを辞書として渡すときは、入れ子の証明を付けた
//! 印を渡し、連結時に、入れ子の辞書を埋めた関数を作る。
//!
//! `fn hold<V>(self, other: V) where V: Named` のような、メソッド自身の制約の辞書もここで作る。
//! どの実装を呼ぶかは辞書で決まることがあるので、トレイトの宣言から同じ並びを求める。
use super::{
    build_generic_map, collect_dict_candidates, collect_where_requirements_with_map,
    dictionary_candidate, dictionary_value, forward_dictionary, immutable,
    implementation_reference, insert_generic, link_dictionary_impls, name_dict_params,
    normalize_impl_target_for_match, operator_traits, typed,
    typed_call_expr, typed_identifier, TraitIdentity, TraitImplIndex,
    TraitMethodImplIndex, TraitRequirement, TypeEnv, TypeVarGen, unique_requirements,
};
use crate::parser::ast::TraitItemKind;
use crate::span::Span;
use crate::typeck::dictionary_link;
use crate::typeck::traits::solve::ASSUMED_IMPL;
use std::{cell::RefCell, collections::HashMap};

#[derive(Debug, Default)]
pub(super) struct ConditionalImplementations {
    /// 条件付きの実装のメソッドが受け取る辞書。
    parameters: HashMap<String, Vec<typed::DictParam>>,
    /// 自身の `where` を持つメソッドの関数名と、辞書で選ぶ呼び出しの名前から、受け取る辞書。
    method_bounds: HashMap<String, Vec<typed::DictParam>>,
    /// メソッドの関数名から、条件付きの実装。
    methods: HashMap<String, String>,
    /// すべてのメソッドを載せた、実装ごとの証明。
    references: HashMap<String, typed::DictRef>,
    proofs: HashMap<typed::DictRefId, (Span, typed::TraitWitness)>,
    issued: RefCell<IssuedReferences>,
}

#[derive(Debug, Default)]
struct IssuedReferences {
    first: typed::DictRefId,
    ids: HashMap<String, typed::DictRefId>,
    references: Vec<typed::DictRef>,
    failures: Vec<UnavailableDictionary>,
}

/// 辞書を作れなかった呼び出し。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct UnavailableDictionary {
    pub(super) span: Span,
    pub(super) implementation: String,
}

/// 実行時の辞書を持たない、言語が用意した制約か。
fn is_marker(package: &str, module: &str, name: &str) -> bool {
    [
        TraitIdentity::local("language.prelude", "Copy"),
        TraitIdentity::local("language.prelude", "Integer"),
        immutable::identity(),
        immutable::collection_key_identity(),
        immutable::shareable_identity(),
        immutable::c_value_identity(),
    ]
    .iter()
    .any(|marker| {
        marker.definition_package == package
            && marker.module_path == module
            && marker.declaration_name == name
    })
}

/// 条件付きの実装のメソッドが受け取る辞書を、`where` の順に並べる。
///
/// 組み込みの演算だけに番号を付ける。ほかの実装の番号は連結時に決まるので、どのモジュールから
/// 呼んでも同じ形になる。
pub(super) fn parameters(
    requirements: &[TraitRequirement],
    implementations: &TraitImplIndex,
    methods: &TraitMethodImplIndex,
    env: &TypeEnv,
) -> Vec<typed::DictParam> {
    let mut parameters = requirements
        .iter()
        .filter(|requirement| {
            let identity = &requirement.trait_identity;
            !is_marker(
                &identity.definition_package,
                &identity.module_path,
                &identity.declaration_name,
            )
        })
        .map(|requirement| {
            let arguments = requirement
                .arguments
                .iter()
                .map(|argument| (*argument != requirement.target_ty).then(|| argument.clone()))
                .collect::<Vec<_>>();
            let mut candidates = collect_dict_candidates(
                &requirement.trait_identity,
                &requirement.target_ty,
                &arguments,
                implementations,
                methods,
                env,
            );
            candidates.retain(|candidate| {
                operator_traits::builtin_impl(&candidate.impl_identity).is_some()
            });
            for (tag, candidate) in candidates.iter_mut().enumerate() {
                candidate.tag = tag as i64;
            }
            let label = |ty: &super::Type| normalize_impl_target_for_match(&ty.label());
            typed::DictParam {
                schema_version: 1,
                trait_package: Some(requirement.trait_identity.definition_package.clone()),
                trait_module: requirement.trait_identity.module_path.clone(),
                name: format!("__dict__{}", requirement.trait_identity.declaration_name),
                trait_name: requirement.trait_identity.declaration_name.clone(),
                trait_arguments: requirement.arguments.iter().map(label).collect(),
                target_ty: label(&requirement.target_ty),
                impl_candidates: candidates,
                param_index: 0,
                open: true,
            }
        })
        .collect::<Vec<_>>();
    name_dict_params(&mut parameters);
    parameters
}

impl ConditionalImplementations {
    pub(super) fn collect(
        implementations: &TraitImplIndex,
        methods: &TraitMethodImplIndex,
        references: &[typed::DictRef],
        aliases: &HashMap<String, String>,
        env: &TypeEnv,
    ) -> Self {
        let mut collected = Self::default();
        for entry in implementations.values().flatten() {
            let bounds = &entry.requirements[..entry.dictionary_bounds];
            let parameters = parameters(bounds, implementations, methods, env);
            if !parameters.is_empty() {
                collected
                    .parameters
                    .insert(entry.impl_id.clone(), parameters);
            }
        }
        collected.collect_method_bounds(implementations, methods, env);
        if collected.parameters.is_empty() && collected.method_bounds.is_empty() {
            return collected;
        }
        for method in methods.values().flat_map(HashMap::values).flatten() {
            if method.item_kind == "method" && collected.parameters.contains_key(&method.impl_id) {
                collected
                    .methods
                    .insert(method.function_name.clone(), method.impl_id.clone());
            }
        }
        for entry in implementations.values().flatten() {
            let reference = implementation_reference(0, entry, methods);
            if let Some(alias) = aliases.get(&entry.impl_id) {
                collected
                    .references
                    .insert(alias.clone(), reference.clone());
                if let Some(parameters) = collected.parameters.get(&entry.impl_id).cloned() {
                    collected.parameters.insert(alias.clone(), parameters);
                }
            }
            collected
                .references
                .insert(entry.impl_id.clone(), reference);
        }
        collected.proofs = references
            .iter()
            .filter_map(|reference| {
                Some((reference.id, (reference.span, reference.witness.clone()?)))
            })
            .collect();
        collected
    }

    fn collect_method_bounds(
        &mut self,
        implementations: &TraitImplIndex,
        methods: &TraitMethodImplIndex,
        env: &TypeEnv,
    ) {
        for (identity, declaration) in env.trait_declarations() {
            for item in &declaration.items {
                let TraitItemKind::Function { signature, .. } = &item.kind else {
                    continue;
                };
                if signature.where_clause.is_empty() {
                    continue;
                }
                let mut var_gen = TypeVarGen::default();
                let mut generics = build_generic_map(&declaration.generics, &mut var_gen);
                for name in signature
                    .generics
                    .iter()
                    .map(|generic| generic.name.as_str())
                {
                    insert_generic(&mut generics, name, &mut var_gen);
                }
                insert_generic(&mut generics, "Self", &mut var_gen);
                let requirements = unique_requirements(collect_where_requirements_with_map(
                    &signature.where_clause,
                    Some(&generics),
                    env,
                    &mut Vec::new(),
                ));
                let parameters = parameters(&requirements, implementations, methods, env);
                if parameters.is_empty() {
                    continue;
                }
                let template = dictionary_link::DispatchTemplate {
                    identity: [
                        identity.definition_package.clone(),
                        identity.module_path.clone(),
                        identity.declaration_name.clone(),
                    ],
                    method: signature.name.name.clone(),
                    operator: false,
                };
                let functions = methods
                    .iter()
                    .filter(|(key, _)| {
                        key.trait_identity == *identity && key.method_name == template.method
                    })
                    .flat_map(|(_, targets)| targets.values().flatten())
                    .filter(|method| method.item_kind == "method")
                    .map(|method| method.function_name.clone());
                for function in functions.chain([template.symbol()]) {
                    self.method_bounds.insert(function, parameters.clone());
                }
            }
        }
    }

    /// 自身の `where` を持つメソッドと、受け取る辞書。
    pub(super) fn method_bounds(&self) -> impl Iterator<Item = (&str, &[typed::DictParam])> {
        self.method_bounds
            .iter()
            .map(|(method, parameters)| (method.as_str(), parameters.as_slice()))
    }

    pub(super) fn methods(&self) -> impl Iterator<Item = (&str, &str, &[typed::DictParam])> {
        self.methods.iter().map(|(method, implementation)| {
            (
                method.as_str(),
                implementation.as_str(),
                self.parameters[implementation].as_slice(),
            )
        })
    }

    /// 条件付きの実装は、入れ子の辞書によって別の関数になるので、番号の表から外す。
    ///
    /// 実装のメソッドは連結時の番号の辞書を受け取り、ほかの関数へ渡すので、渡される側も受け取れるようにする。
    pub(super) fn open(&self, parameter: &mut typed::DictParam) {
        parameter.open |= self
            .parameters
            .values()
            .chain(self.method_bounds.values())
            .flatten()
            .any(|received| {
                received.trait_module == parameter.trait_module
                    && received.trait_name == parameter.trait_name
            });
        let provides = self.parameters.keys().any(|implementation| {
            self.references
                .get(implementation)
                .and_then(|reference| reference.witness.as_ref())
                .is_some_and(|witness| proves(witness, parameter))
        });
        if provides {
            parameter.open = true;
            parameter
                .impl_candidates
                .retain(|candidate| !self.parameters.contains_key(&candidate.impl_identity));
        }
    }

    pub(super) fn contains(&self, implementation: &str) -> bool {
        self.parameters.contains_key(implementation)
    }

    /// 条件付きの実装で `parameter` を満たす証明から、渡す辞書を作る。
    pub(super) fn dictionary(
        &self,
        span: Span,
        parameter: &typed::DictParam,
        proof: typed::DictRefId,
        forwarded: &[typed::DictParam],
    ) -> Option<typed::TypedExpr> {
        let (_, witness) = self.proofs.get(&proof)?;
        if !self.contains(&witness.impl_identity) || !proves(witness, parameter) {
            return None;
        }
        let dictionary = self.placeholder(span, witness, forwarded);
        if dictionary.is_none() {
            self.fail(span, &witness.impl_identity);
        }
        dictionary
    }

    /// 条件付きの実装のメソッドを直接呼ぶときに渡す辞書。
    pub(super) fn arguments(
        &self,
        span: Span,
        implementation: &str,
        proofs: &[typed::DictRefId],
        forwarded: &[typed::DictParam],
    ) -> Option<Vec<typed::TypedExpr>> {
        let parameters = self.parameters.get(implementation)?;
        // 引数の中の呼び出しの証明も式に集まるので、この呼び出しの位置の証明を先に使う。
        let (_, witness) = proofs
            .iter()
            .filter_map(|id| Some((id, self.proofs.get(id)?)))
            .filter(|(_, (_, witness))| witness.impl_identity == implementation)
            .max_by_key(|(id, (at, _))| (*at == span, **id))
            .map(|(_, proof)| proof)?;
        let nested = nested_witnesses(witness, parameters)?;
        parameters
            .iter()
            .zip(nested)
            .map(|(parameter, witness)| self.argument(span, parameter, witness, forwarded))
            .collect()
    }

    /// `proof` が指す証明から、`parameter` に渡す辞書を作る。
    pub(super) fn proven(
        &self,
        span: Span,
        parameter: &typed::DictParam,
        proof: typed::DictRefId,
        forwarded: &[typed::DictParam],
    ) -> Option<typed::TypedExpr> {
        let (_, witness) = self.proofs.get(&proof)?;
        self.argument(span, parameter, witness, forwarded)
    }

    fn argument(
        &self,
        span: Span,
        parameter: &typed::DictParam,
        witness: &typed::TraitWitness,
        forwarded: &[typed::DictParam],
    ) -> Option<typed::TypedExpr> {
        if witness.impl_identity != ASSUMED_IMPL {
            return match dictionary_candidate(parameter, Some(&witness.impl_identity)) {
                Some(candidate) => Some(dictionary_value(span, candidate)),
                None => self.placeholder(span, witness, forwarded),
            };
        }
        let label = |ty: &String| normalize_impl_target_for_match(ty);
        let arguments = witness.explicit_args.iter().map(label).collect::<Vec<_>>();
        self.forward(
            span,
            parameter,
            &label(&witness.self_type),
            &arguments,
            forwarded,
        )
    }

    /// 呼び出し側が受け取った、`target` の辞書を渡す。
    pub(super) fn forward(
        &self,
        span: Span,
        parameter: &typed::DictParam,
        target: &str,
        arguments: &[String],
        forwarded: &[typed::DictParam],
    ) -> Option<typed::TypedExpr> {
        let forwarded = forwarded.iter().find(|provided| {
            provided.trait_module == parameter.trait_module
                && provided.trait_name == parameter.trait_name
                && provided
                    .trait_package
                    .as_ref()
                    .zip(parameter.trait_package.as_ref())
                    .is_none_or(|(provided, required)| provided == required)
                && provided.target_ty == target
                && provided.trait_arguments == arguments
        })?;
        let mut required = parameter.clone();
        for provided in &forwarded.impl_candidates {
            if dictionary_candidate(&required, Some(&provided.impl_identity)).is_some() {
                continue;
            }
            let reference = self.references.get(&provided.impl_identity)?;
            let mut candidate = provided.clone();
            candidate.external = Some(self.issue(reference.witness.clone()?));
            required.impl_candidates.push(candidate);
        }
        forward_dictionary(span, &required, forwarded)
    }

    /// 連結時に番号を付ける辞書。
    ///
    /// 呼び出し側から受け取る辞書が証明の入れ子にあるときは、その辞書から組み立てる呼び出しにする。
    fn placeholder(
        &self,
        span: Span,
        witness: &typed::TraitWitness,
        forwarded: &[typed::DictParam],
    ) -> Option<typed::TypedExpr> {
        let mut holes = Vec::new();
        let witness = self.complete(span, witness, forwarded, &mut holes)?;
        let candidate = typed::DictImplCandidate {
            impl_identity: witness.impl_identity.clone(),
            target_ty: witness.self_type.clone(),
            explicit_arguments: Vec::new(),
            tag: -1,
            methods: Vec::new(),
            collect_error_audit: false,
            external: Some(self.issue(witness)),
        };
        let value = dictionary_value(span, &candidate);
        if holes.is_empty() {
            return Some(value);
        }
        let types = vec!["Int"; holes.len() + 1].join(", ");
        let callee = typed_identifier(
            span,
            dictionary_link::COMPOSITION.into(),
            format!("({types}) -> Int"),
        );
        let arguments = std::iter::once(value).chain(holes).collect();
        Some(typed_call_expr(span, "Int".into(), callee, arguments))
    }

    /// 入れ子の証明にも、すべてのメソッドを載せる。
    ///
    /// 呼び出し側から受け取る辞書は `holes` に加え、証明にはその番号を付ける。
    fn complete(
        &self,
        span: Span,
        witness: &typed::TraitWitness,
        forwarded: &[typed::DictParam],
        holes: &mut Vec<typed::TypedExpr>,
    ) -> Option<typed::TraitWitness> {
        let mut completed = self
            .references
            .get(&witness.impl_identity)?
            .witness
            .clone()?;
        completed.self_type.clone_from(&witness.self_type);
        let Some(parameters) = self.parameters.get(&witness.impl_identity) else {
            return Some(completed);
        };
        completed.nested_witnesses = nested_witnesses(witness, parameters)?
            .into_iter()
            .zip(parameters)
            .map(|(nested, parameter)| {
                if nested.impl_identity == ASSUMED_IMPL {
                    let value = self.argument(span, parameter, nested, forwarded)?;
                    let written = format!("{value:?}");
                    let hole = holes
                        .iter()
                        .position(|hole| format!("{hole:?}") == written)
                        .unwrap_or_else(|| {
                            holes.push(value);
                            holes.len() - 1
                        });
                    return Some(marked(nested, dictionary_link::HOLE, hole.to_string()));
                }
                let known = dictionary_candidate(parameter, Some(&nested.impl_identity));
                let Some(candidate) = known else {
                    return self.complete(span, nested, forwarded, holes);
                };
                let tag = candidate.tag.to_string();
                Some(marked(nested, dictionary_link::KNOWN_TAG, tag))
            })
            .collect::<Option<_>>()?;
        Some(completed)
    }

    fn issue(&self, witness: typed::TraitWitness) -> typed::DictRefId {
        let mut issued = self.issued.borrow_mut();
        let key = format!("{witness:?}");
        if let Some(id) = issued.ids.get(&key) {
            return *id;
        }
        let id = issued.first + issued.references.len();
        issued.ids.insert(key, id);
        issued.references.push(typed::DictRef {
            id,
            impl_id: witness.impl_identity.clone(),
            span: Span::default(),
            requirements: Vec::new(),
            ty: witness.self_type.clone(),
            witness: Some(witness),
        });
        id
    }

    pub(super) fn number_from(&self, first: typed::DictRefId) {
        self.issued.borrow_mut().first = first;
    }

    pub(super) fn fail(&self, span: Span, implementation: &str) {
        let mut issued = self.issued.borrow_mut();
        let failure = UnavailableDictionary {
            span,
            implementation: implementation.to_owned(),
        };
        if !issued.failures.contains(&failure) {
            issued.failures.push(failure);
        }
    }

    /// 書き換えで使った証明と、辞書を作れなかった呼び出しを取り出す。
    pub(super) fn take(&self) -> (Vec<typed::DictRef>, Vec<UnavailableDictionary>) {
        let mut issued = self.issued.borrow_mut();
        (
            std::mem::take(&mut issued.references),
            std::mem::take(&mut issued.failures),
        )
    }

    pub(super) fn link(&self, parameters: &mut [typed::DictParam], aliases: &HashMap<String, String>) {
        link_dictionary_impls(parameters, aliases);
        for parameter in parameters {
            self.open(parameter);
        }
    }
}

/// 連結時の番号の決め方を書いた証明。
fn marked(witness: &typed::TraitWitness, mark: &str, value: String) -> typed::TraitWitness {
    let mut witness = witness.clone();
    witness.const_slots = vec![typed::TraitWitnessSlot {
        id: mark.into(),
        name: mark.into(),
        implementation: value,
    }];
    witness
}

fn proves(witness: &typed::TraitWitness, parameter: &typed::DictParam) -> bool {
    witness.trait_module_path == parameter.trait_module
        && witness.trait_declaration_name == parameter.trait_name
        && parameter
            .trait_package
            .as_ref()
            .is_none_or(|package| *package == witness.trait_definition_package)
}

/// `where` の辞書に対応する入れ子の証明。トレイトの宣言から来た証明は、その後に並ぶ。
fn nested_witnesses<'a>(
    witness: &'a typed::TraitWitness,
    parameters: &[typed::DictParam],
) -> Option<Vec<&'a typed::TraitWitness>> {
    let nested = witness
        .nested_witnesses
        .iter()
        .filter(|nested| {
            !is_marker(
                &nested.trait_definition_package,
                &nested.trait_module_path,
                &nested.trait_declaration_name,
            )
        })
        .take(parameters.len())
        .collect::<Vec<_>>();
    (nested.len() == parameters.len()
        && nested
            .iter()
            .zip(parameters)
            .all(|(nested, parameter)| proves(nested, parameter)))
    .then_some(nested)
}
