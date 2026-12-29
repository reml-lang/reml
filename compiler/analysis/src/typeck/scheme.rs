//! Type scheme representation and instantiation.
//!
//! Combines quantified variables with a constrained type and provides generalization and instantiation.

use std::collections::BTreeSet;

use super::constraint::Substitution;
use super::traits::model::TraitObligation;
use super::types::{Type, TypeVarGen, TypeVariable};
use indexmap::IndexMap;
use reml_analysis_model::effect_row::FutureCallableContract;
use reml_mir::MirAllocationSummary;
use serde::{Deserialize, Serialize};
use smol_str::SmolStr;

/// Identifier for a named constraint.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::ConstraintName;
/// use smol_str::SmolStr;
///
/// let name: ConstraintName = SmolStr::new("iterable");
/// assert_eq!(name.as_str(), "iterable");
/// ```
pub type ConstraintName = SmolStr;

/// A type scheme with quantified variables and constraints.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Scheme, Type};
///
/// let scheme = Scheme::simple(Type::builtin(BuiltinType::Int));
/// assert_eq!(scheme.ty.to_string(), "Int");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scheme {
    /// The quantified variables.
    pub quantifiers: Vec<TypeVariable>,
    /// ローカル束縛を利用するときに具体化する、生成関数の型引数。
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) factory_layout_types: Vec<Option<Type>>,
    /// Types keyed by constraint name.
    pub constraints: IndexMap<ConstraintName, Type>,
    /// User-defined trait obligations to prove at the call site.
    pub(crate) trait_obligations: Vec<TraitObligation>,
    /// The canonical effect row propagated by a call.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub effects: BTreeSet<String>,
    /// 呼び出し先に効果を確定できない経路があるかを、ソース集合の検査で伝播する。
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) unresolved_effects: bool,
    #[serde(default, skip_serializing_if = "FutureCallableContract::is_empty")]
    pub(crate) future_contract: FutureCallableContract,
    /// The versioned allocation summary propagated across import and call boundaries.
    #[serde(default)]
    pub allocation_summary: MirAllocationSummary,
    /// The body type.
    pub ty: Type,
}

impl Scheme {
    /// 構造値の要素に、元の束縛が量化した型変数を引き継ぐ。
    pub(crate) fn project(&self, ty: Type) -> Self {
        let mut projected = self.clone();
        let mut variables = ty.free_type_variables();
        for constraint in self.constraints.values() {
            variables.extend(constraint.free_type_variables());
        }
        for obligation in &self.trait_obligations {
            variables.extend(obligation.target_ty.free_type_variables());
            for argument in &obligation.arguments {
                variables.extend(argument.free_type_variables());
            }
            for associated in obligation.associated_types.values() {
                variables.extend(associated.free_type_variables());
            }
        }
        projected
            .quantifiers
            .retain(|variable| variables.contains(variable));
        projected.ty = ty;
        projected
    }

    /// Creates a simple scheme with no constraints.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Scheme, Type};
    ///
    /// let scheme = Scheme::simple(Type::builtin(BuiltinType::Unit));
    /// assert!(scheme.constraints.is_empty());
    /// ```
    pub fn simple(ty: Type) -> Self {
        let effects = ty.call_effects().into_iter().flatten().cloned().collect();
        Self {
            quantifiers: Vec::new(),
            factory_layout_types: Vec::new(),
            constraints: IndexMap::new(),
            trait_obligations: Vec::new(),
            effects,
            unresolved_effects: false,
            future_contract: Default::default(),
            allocation_summary: MirAllocationSummary::Unknown,
            ty,
        }
    }

    /// Generalizes a type into a scheme using the current simplified procedure.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Scheme, Type};
    ///
    /// let scheme = Scheme::generalize(Type::builtin(BuiltinType::Bool));
    /// assert!(scheme.quantifiers.is_empty());
    /// ```
    pub fn generalize(ty: Type) -> Self {
        Self::simple(ty)
    }

    /// Returns the scheme with an additional constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Scheme, Type};
    ///
    /// let scheme = Scheme::simple(Type::builtin(BuiltinType::Int))
    ///     .with_constraint("iterable", Type::builtin(BuiltinType::Int));
    /// assert!(scheme.constraints.contains_key("iterable"));
    /// ```
    pub fn with_constraint(mut self, name: impl Into<ConstraintName>, ty: Type) -> Self {
        self.constraints.insert(name.into(), ty);
        self
    }

    /// Attaches the effect row to propagate at the call site.
    pub fn with_effects(mut self, effects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.set_effects(
            effects.into_iter().map(Into::into).collect(),
            self.unresolved_effects,
        );
        self
    }

    pub(crate) fn set_effects(&mut self, effects: BTreeSet<String>, unresolved: bool) {
        self.ty
            .set_call_effects((!unresolved).then(|| effects.iter().cloned().collect()));
        self.effects = effects;
        self.unresolved_effects = unresolved;
    }

    pub(crate) fn merge_effect_summary(&mut self, effects: &[String], unresolved: bool) -> bool {
        let merged = self
            .effects
            .iter()
            .chain(effects)
            .cloned()
            .collect::<BTreeSet<_>>();
        let unresolved = self.unresolved_effects || unresolved;
        let changed = merged != self.effects || unresolved != self.unresolved_effects;
        self.set_effects(merged, unresolved);
        changed
    }

    pub(crate) fn update_future_contract(&mut self, contract: &FutureCallableContract) -> bool {
        let changed = self.future_contract != *contract;
        self.ty.set_future_result_effects(contract.result.clone());
        self.future_contract.clone_from(contract);
        changed
    }

    /// 既存の束縛が型外の効果メタデータを持つ場合も、照合に必要な既知の効果を得る。
    pub(crate) fn call_effects(&self) -> impl Iterator<Item = &String> {
        let typed = self.ty.call_effects();
        typed
            .into_iter()
            .flatten()
            .chain(self.effects.iter().filter(move |_| typed.is_none()))
    }

    /// Attaches the allocation summary to propagate at the call site.
    pub fn with_allocation_summary(mut self, summary: MirAllocationSummary) -> Self {
        self.allocation_summary = summary;
        self
    }

    /// Instantiates the quantified variables and returns the resulting type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Scheme, Type, TypeVarGen};
    ///
    /// let scheme = Scheme::simple(Type::builtin(BuiltinType::Str));
    /// let mut generator = TypeVarGen::default();
    /// let ty = scheme.instantiate(&mut generator);
    /// assert_eq!(ty.to_string(), "Str");
    /// ```
    pub fn instantiate(&self, generator: &mut TypeVarGen) -> Type {
        self.instantiate_with_trait_obligations(generator).0
    }

    /// Applies the same quantified variable substitution to the body type and trait obligations.
    pub(crate) fn instantiate_with_trait_obligations(
        &self,
        generator: &mut TypeVarGen,
    ) -> (Type, Vec<TraitObligation>) {
        let (ty, obligations, _) = self.instantiate_with_substitution(generator);
        (ty, obligations)
    }

    /// 型変数の割当を返し、呼び出しの型とレイアウトに同じ割当を適用できるようにする。
    pub(crate) fn instantiate_with_substitution(
        &self,
        generator: &mut TypeVarGen,
    ) -> (Type, Vec<TraitObligation>, Substitution) {
        let mut substitution = Substitution::default();
        let mut ty = self.ty.clone();
        if self.unresolved_effects {
            ty.set_call_effects(None);
        } else if ty.call_effects().is_none() && !self.effects.is_empty() {
            ty.set_call_effects(Some(self.effects.iter().cloned().collect()));
        }
        if self.quantifiers.is_empty() {
            return (ty, self.trait_obligations.clone(), substitution);
        }
        for quantifier in &self.quantifiers {
            substitution.insert(*quantifier, Type::var(generator.next_type_var()));
        }
        let ty = substitution.apply_unwrap(ty);
        let obligations = self
            .trait_obligations
            .iter()
            .map(|obligation| obligation.map_types(|ty| substitution.apply(ty)))
            .collect();
        (ty, obligations, substitution)
    }

    pub(crate) fn instantiate_factory_layouts(
        &self,
        substitution: &Substitution,
    ) -> Vec<Option<Type>> {
        self.factory_layout_types
            .iter()
            .map(|ty| ty.as_ref().map(|ty| substitution.apply(ty)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::{BuiltinType, ExecutionGraphCaptureContract};

    #[test]
    fn scheme_instantiation_keeps_execution_graph_effects_latent() {
        let input = TypeVariable::new(70);
        let output = TypeVariable::new(71);
        let mut ty = Type::execution_graph(Type::var(input), Type::var(output));
        let Type::ExecutionGraph(contract) = &mut ty else {
            unreachable!("execution graph carrier")
        };
        contract
            .latent_effects
            .extend(["async".into(), "io.read".into()]);
        contract.capture = ExecutionGraphCaptureContract::NonSerializable;
        let scheme = Scheme {
            quantifiers: vec![input, output],
            factory_layout_types: Vec::new(),
            constraints: IndexMap::new(),
            trait_obligations: Vec::new(),
            effects: BTreeSet::new(),
            unresolved_effects: false,
            future_contract: Default::default(),
            allocation_summary: MirAllocationSummary::Unknown,
            ty,
        };
        let instantiated = scheme.instantiate(&mut TypeVarGen::default());
        let Type::ExecutionGraph(contract) = instantiated else {
            panic!("carrier must survive Scheme instantiation")
        };
        assert!(matches!(*contract.input, Type::Var(_)));
        assert!(matches!(*contract.output, Type::Var(_)));
        assert_eq!(contract.latent_effects.len(), 2);
        assert_eq!(
            contract.capture,
            ExecutionGraphCaptureContract::NonSerializable
        );
        assert!(scheme.effects.is_empty());
        assert_ne!(*contract.input, Type::builtin(BuiltinType::Unknown));
    }
}
