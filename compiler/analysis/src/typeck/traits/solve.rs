//! Solver that accepts an implementation only after recursively proving its requirements.

use std::cell::{Cell, RefCell};
use std::collections::{hash_map, BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::span::Span;
use crate::typeck::driver::operator_traits::{bound_result, is_operator_trait};
use crate::typeck::traits::model::{TraitIdentity, TraitObligationKey};
use crate::typeck::{ConstraintSolver, Type, TypeVariable};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TraitRequirement {
    pub(crate) trait_identity: TraitIdentity,
    pub(crate) target_ty: Type,
    pub(crate) arguments: Vec<Type>,
    #[allow(dead_code)]
    pub(crate) span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TraitImplEntry {
    pub(crate) impl_id: String,
    pub(crate) trait_identity: TraitIdentity,
    pub(crate) head_target: Type,
    pub(crate) head_arguments: Vec<Type>,
    pub(crate) generic_parameters: Vec<(String, TypeVariable)>,
    pub(crate) requirements: Vec<TraitRequirement>,
    /// `requirements` の先頭にある、メソッドが辞書を受け取る `where` の制約の数。
    pub(crate) dictionary_bounds: usize,
    pub(crate) associated_types: BTreeMap<String, Type>,
}

pub(crate) const TRAIT_SOLVER_MAX_MODULE_GOALS: usize = 262_144;
pub(crate) const TRAIT_SOLVER_MAX_MODULE_FUEL: usize = 2_097_152;

#[derive(Debug)]
pub(crate) struct TraitImplIndex {
    entries: HashMap<TraitObligationKey, Vec<TraitImplEntry>>,
    module_goals: Cell<usize>,
    module_fuel: Rc<Cell<usize>>,
    module_candidates: Cell<usize>,
    module_max_depth: Cell<usize>,
    module_cache_hits: Cell<usize>,
    cache: RefCell<HashMap<CanonicalTraitGoal, Vec<(String, TraitProof)>>>,
    module_goal_limit: usize,
    module_fuel_limit: usize,
}

impl TraitImplIndex {
    pub(crate) fn new() -> Self {
        Self {
            entries: HashMap::new(),
            module_goals: Cell::new(0),
            module_fuel: Rc::new(Cell::new(0)),
            module_candidates: Cell::new(0),
            module_max_depth: Cell::new(0),
            module_cache_hits: Cell::new(0),
            cache: RefCell::new(HashMap::new()),
            module_goal_limit: TRAIT_SOLVER_MAX_MODULE_GOALS,
            module_fuel_limit: TRAIT_SOLVER_MAX_MODULE_FUEL,
        }
    }

    pub(crate) fn with_module_fuel_counter(module_fuel: Rc<Cell<usize>>) -> Self {
        Self {
            module_fuel,
            ..Self::new()
        }
    }

    #[cfg(test)]
    fn with_module_limits(goals: usize, fuel: usize) -> Self {
        Self {
            module_goal_limit: goals,
            module_fuel_limit: fuel,
            ..Self::new()
        }
    }

    pub(crate) fn entry(
        &mut self,
        key: TraitObligationKey,
    ) -> hash_map::Entry<'_, TraitObligationKey, Vec<TraitImplEntry>> {
        self.entries.entry(key)
    }

    #[cfg(test)]
    pub(crate) fn insert(
        &mut self,
        key: TraitObligationKey,
        entries: Vec<TraitImplEntry>,
    ) -> Option<Vec<TraitImplEntry>> {
        self.entries.insert(key, entries)
    }

    pub(crate) fn iter(&self) -> hash_map::Iter<'_, TraitObligationKey, Vec<TraitImplEntry>> {
        self.entries.iter()
    }

    pub(crate) fn values(&self) -> hash_map::Values<'_, TraitObligationKey, Vec<TraitImplEntry>> {
        self.entries.values()
    }

    fn consume_module_goal(&self) -> bool {
        let next = self.module_goals.get().saturating_add(1);
        self.module_goals.set(next);
        next <= self.module_goal_limit
    }

    fn consume_module_fuel(&self, amount: usize) -> bool {
        let next = self.module_fuel.get().saturating_add(amount);
        self.module_fuel.set(next);
        next <= self.module_fuel_limit
    }

    pub(crate) fn telemetry(&self) -> TraitSolverTelemetry {
        TraitSolverTelemetry {
            goals: self.module_goals.get(),
            candidates: self.module_candidates.get(),
            fuel: self.module_fuel.get(),
            max_depth: self.module_max_depth.get(),
            cache_hits: self.module_cache_hits.get(),
            module_goals: self.module_goals.get(),
            module_fuel: self.module_fuel.get(),
        }
    }
}

pub(crate) const TRAIT_SOLVER_MAX_DEPTH: usize = 64;
pub(crate) const TRAIT_SOLVER_MAX_CANDIDATES: usize = 4_096;
pub(crate) const TRAIT_SOLVER_MAX_GOALS: usize = 16_384;
pub(crate) const TRAIT_SOLVER_MAX_FUEL: usize = 131_072;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TraitSolverLimits {
    pub(crate) depth: usize,
    pub(crate) candidates: usize,
    pub(crate) goals: usize,
    pub(crate) fuel: usize,
}

impl Default for TraitSolverLimits {
    fn default() -> Self {
        Self {
            depth: TRAIT_SOLVER_MAX_DEPTH,
            candidates: TRAIT_SOLVER_MAX_CANDIDATES,
            goals: TRAIT_SOLVER_MAX_GOALS,
            fuel: TRAIT_SOLVER_MAX_FUEL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TraitResourceLimit {
    Depth,
    Candidates,
    Goals,
    Fuel,
    ModuleGoals,
    ModuleFuel,
}

impl TraitResourceLimit {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Depth => "depth",
            Self::Candidates => "candidates",
            Self::Goals => "goals",
            Self::Fuel => "fuel",
            Self::ModuleGoals => "module_goals",
            Self::ModuleFuel => "module_fuel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TraitSolveFailure {
    Cycle,
    Overflow,
    ResourceLimit(TraitResourceLimit),
}

impl TraitSolveFailure {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Cycle => "typeclass.solver.cycle",
            Self::Overflow => "typeclass.solver.overflow",
            Self::ResourceLimit(_) => "typeclass.solver.resource_limit",
        }
    }

    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Cycle => "cycle",
            Self::Overflow => "overflow",
            Self::ResourceLimit(limit) => limit.label(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedTraitImpl<'a> {
    pub(crate) entry: &'a TraitImplEntry,
    pub(crate) proof: TraitProof,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TraitProof {
    pub(crate) trait_identity: TraitIdentity,
    pub(crate) impl_id: String,
    pub(crate) self_type: String,
    pub(crate) explicit_arguments: Vec<String>,
    pub(crate) substitution: Vec<(String, String)>,
    pub(crate) nested: Vec<TraitProof>,
    pub(crate) associated_types: BTreeMap<String, Type>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TraitSolveOutcome<'a> {
    pub(crate) candidates: Vec<ResolvedTraitImpl<'a>>,
    pub(crate) failures: BTreeSet<TraitSolveFailure>,
    pub(crate) telemetry: TraitSolverTelemetry,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TraitSolverTelemetry {
    pub(crate) goals: usize,
    pub(crate) candidates: usize,
    pub(crate) fuel: usize,
    pub(crate) max_depth: usize,
    pub(crate) cache_hits: usize,
    pub(crate) module_goals: usize,
    pub(crate) module_fuel: usize,
}

/// 呼び出し側の `where` が満たす、入れ子の制約の証明。
pub(crate) const ASSUMED_IMPL: &str = "where";

/// 呼び出し側の `where` の制約。
#[derive(Debug, Clone)]
pub(crate) struct AssumedBound {
    pub(crate) trait_identity: TraitIdentity,
    pub(crate) target: Type,
    pub(crate) arguments: Vec<Type>,
}

pub(crate) type BuiltinGoal<'a> = dyn Fn(&TraitIdentity, &Type) -> Option<bool> + 'a;

struct TraitSolverState<'a> {
    goals: usize,
    candidates: usize,
    fuel: usize,
    fresh_seed: u32,
    failures: BTreeSet<TraitSolveFailure>,
    limits: TraitSolverLimits,
    max_depth: usize,
    cache_hits: usize,
    prove_builtin: &'a BuiltinGoal<'a>,
    assumptions: &'a [AssumedBound],
    builtin_checks: usize,
}

#[derive(Debug, Clone, Copy)]
struct TraitGoalAncestor<'a> {
    trait_identity: &'a TraitIdentity,
    target: &'a Type,
    arguments: &'a [Type],
    parent: Option<&'a TraitGoalAncestor<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CanonicalTraitGoal {
    trait_identity: TraitIdentity,
    target: String,
    arguments: Vec<String>,
}

fn consume_fuel(
    state: &mut TraitSolverState<'_>,
    trait_impl_index: &TraitImplIndex,
    amount: usize,
) -> bool {
    if !trait_impl_index.consume_module_fuel(amount) {
        state.failures.insert(TraitSolveFailure::ResourceLimit(
            TraitResourceLimit::ModuleFuel,
        ));
        return false;
    }
    state.fuel = state.fuel.saturating_add(amount);
    if state.fuel > state.limits.fuel {
        state
            .failures
            .insert(TraitSolveFailure::ResourceLimit(TraitResourceLimit::Fuel));
        false
    } else {
        true
    }
}

/// Unifies a structured type goal with a generic impl head and recursively proves the requirements.
pub(crate) fn resolve_typed_requirement_entries<'a>(
    trait_identity: &TraitIdentity,
    target: &Type,
    arguments: Option<&[Type]>,
    trait_impl_index: &'a TraitImplIndex,
    prove_builtin: &BuiltinGoal<'_>,
) -> TraitSolveOutcome<'a> {
    resolve_typed_requirement_entries_in(
        trait_identity,
        target,
        arguments,
        trait_impl_index,
        prove_builtin,
        &[],
    )
}

/// `resolve_typed_requirement_entries` と同じ証明を、呼び出し側の制約も使って行う。
pub(crate) fn resolve_typed_requirement_entries_in<'a>(
    trait_identity: &TraitIdentity,
    target: &Type,
    arguments: Option<&[Type]>,
    trait_impl_index: &'a TraitImplIndex,
    prove_builtin: &BuiltinGoal<'_>,
    assumptions: &[AssumedBound],
) -> TraitSolveOutcome<'a> {
    resolve_typed_requirement_entries_with_limits(
        trait_identity,
        target,
        arguments,
        trait_impl_index,
        TraitSolverLimits::default(),
        prove_builtin,
        assumptions,
    )
}

fn resolve_typed_requirement_entries_with_limits<'a>(
    trait_identity: &TraitIdentity,
    target: &Type,
    arguments: Option<&[Type]>,
    trait_impl_index: &'a TraitImplIndex,
    limits: TraitSolverLimits,
    prove_builtin: &BuiltinGoal<'_>,
    assumptions: &[AssumedBound],
) -> TraitSolveOutcome<'a> {
    let mut state = TraitSolverState {
        goals: 0,
        candidates: 0,
        fuel: 0,
        fresh_seed: 0,
        failures: BTreeSet::new(),
        limits,
        max_depth: 0,
        cache_hits: 0,
        prove_builtin,
        assumptions,
        builtin_checks: 0,
    };
    let candidates = resolve_typed_goal(
        trait_identity,
        target,
        arguments,
        trait_impl_index,
        &mut state,
        0,
        None,
    );
    trait_impl_index.module_candidates.set(
        trait_impl_index
            .module_candidates
            .get()
            .saturating_add(state.candidates),
    );
    trait_impl_index
        .module_max_depth
        .set(trait_impl_index.module_max_depth.get().max(state.max_depth));
    trait_impl_index.module_cache_hits.set(
        trait_impl_index
            .module_cache_hits
            .get()
            .saturating_add(state.cache_hits),
    );
    let outcome = TraitSolveOutcome {
        candidates,
        failures: state.failures,
        telemetry: TraitSolverTelemetry {
            goals: state.goals,
            candidates: state.candidates,
            fuel: state.fuel,
            max_depth: state.max_depth,
            cache_hits: state.cache_hits,
            module_goals: trait_impl_index.module_goals.get(),
            module_fuel: trait_impl_index.module_fuel.get(),
        },
    };
    debug_assert!(outcome.telemetry.module_goals >= outcome.telemetry.goals);
    debug_assert!(outcome.telemetry.module_fuel >= outcome.telemetry.fuel);
    outcome
}

fn resolve_typed_goal<'a>(
    trait_identity: &TraitIdentity,
    target: &Type,
    arguments: Option<&[Type]>,
    trait_impl_index: &'a TraitImplIndex,
    state: &mut TraitSolverState<'_>,
    depth: usize,
    ancestor: Option<&TraitGoalAncestor<'_>>,
) -> Vec<ResolvedTraitImpl<'a>> {
    state.max_depth = state.max_depth.max(depth + 1);
    if depth >= state.limits.depth {
        state
            .failures
            .insert(TraitSolveFailure::ResourceLimit(TraitResourceLimit::Depth));
        return Vec::new();
    }
    if !trait_impl_index.consume_module_goal() {
        state.failures.insert(TraitSolveFailure::ResourceLimit(
            TraitResourceLimit::ModuleGoals,
        ));
        return Vec::new();
    }
    state.goals += 1;
    if state.goals > state.limits.goals {
        state
            .failures
            .insert(TraitSolveFailure::ResourceLimit(TraitResourceLimit::Goals));
        return Vec::new();
    }
    let goal_arguments = arguments.unwrap_or_default();
    if ancestor_chain_contains(ancestor, |candidate| {
        candidate.trait_identity == trait_identity
            && candidate.target == target
            && candidate.arguments == goal_arguments
    }) {
        state.failures.insert(TraitSolveFailure::Cycle);
        return Vec::new();
    }
    let canonical_goal = CanonicalTraitGoal {
        trait_identity: trait_identity.clone(),
        target: target.label(),
        arguments: goal_arguments.iter().map(Type::label).collect(),
    };
    if let Some(cached) = trait_impl_index
        .cache
        .borrow()
        .get(&canonical_goal)
        .cloned()
    {
        state.cache_hits = state.cache_hits.saturating_add(1);
        let entries = trait_impl_index
            .values()
            .flatten()
            .filter(|entry| entry.trait_identity == *trait_identity)
            .collect::<Vec<_>>();
        return cached
            .into_iter()
            .filter_map(|(impl_id, proof)| {
                entries
                    .iter()
                    .copied()
                    .find(|entry| entry.impl_id == impl_id)
                    .map(|entry| ResolvedTraitImpl { entry, proof })
            })
            .collect();
    }
    if ancestor_chain_contains(ancestor, |candidate| {
        candidate.trait_identity == trait_identity
            && goal_strictly_contains(
                target,
                goal_arguments,
                candidate.target,
                candidate.arguments,
            )
    }) {
        state.failures.insert(TraitSolveFailure::Overflow);
        return Vec::new();
    }
    let current = TraitGoalAncestor {
        trait_identity,
        target,
        arguments: goal_arguments,
        parent: ancestor,
    };

    let mut entries = trait_impl_index
        .values()
        .flatten()
        .filter(|entry| entry.trait_identity == *trait_identity)
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.impl_id.cmp(&right.impl_id));
    let mut resolved = Vec::new();
    let builtin_checks_before = state.builtin_checks;
    for entry in entries {
        state.candidates += 1;
        if state.candidates > state.limits.candidates {
            state.failures.insert(TraitSolveFailure::ResourceLimit(
                TraitResourceLimit::Candidates,
            ));
            break;
        }
        // D009 charges one fuel unit to assemble a candidate.
        if !consume_fuel(state, trait_impl_index, 1) {
            break;
        }
        let fresh_base = 0x8000_0000u32.saturating_add(state.fresh_seed.saturating_mul(256));
        state.fresh_seed = state.fresh_seed.saturating_add(1);
        let (head_target, head_arguments, requirements, renames) = freshen_entry(entry, fresh_base);
        let mut solver = ConstraintSolver::new();
        // D009 charges two fuel units for head unification, whether it succeeds or fails.
        if !consume_fuel(state, trait_impl_index, 2) {
            break;
        }
        if solver.unify(head_target, target.clone()).is_err() {
            continue;
        }
        if let Some(goal_arguments) = arguments {
            if goal_arguments.len() != head_arguments.len() {
                continue;
            }
            if head_arguments
                .iter()
                .cloned()
                .zip(goal_arguments.iter().cloned())
                .any(|(head, goal)| solver.unify(head, goal).is_err())
            {
                continue;
            }
        }
        let mut requirements_satisfied = true;
        let mut nested_proofs = Vec::new();
        for requirement in requirements {
            // D009 charges four fuel units to create a nested goal.
            if !consume_fuel(state, trait_impl_index, 4) {
                requirements_satisfied = false;
                break;
            }
            let nested_target = solver.substitution().apply(&requirement.target_ty);
            if let Some(proven) = (state.prove_builtin)(&requirement.trait_identity, &nested_target)
            {
                state.builtin_checks += 1;
                if !proven {
                    requirements_satisfied = false;
                    break;
                }
                // A structural marker has no runtime dictionary.
                continue;
            }
            let nested_arguments = requirement
                .arguments
                .iter()
                .map(|argument| solver.substitution().apply(argument))
                .collect::<Vec<_>>();
            if !nested_target.free_type_variables().is_empty() {
                let assumed = state.assumptions.iter().any(|bound| {
                    bound.trait_identity == requirement.trait_identity
                        && solver.substitution().apply(&bound.target) == nested_target
                        && bound.arguments.len() == nested_arguments.len()
                        && bound
                            .arguments
                            .iter()
                            .zip(&nested_arguments)
                            .all(|(bound, goal)| solver.substitution().apply(bound) == *goal)
                });
                if assumed {
                    // 呼び出し側の制約に依存する証明は、共有しない。
                    state.builtin_checks += 1;
                    nested_proofs.push(TraitProof {
                        trait_identity: requirement.trait_identity.clone(),
                        impl_id: ASSUMED_IMPL.into(),
                        self_type: nested_target.label(),
                        explicit_arguments: nested_arguments.iter().map(Type::label).collect(),
                        substitution: Vec::new(),
                        nested: Vec::new(),
                        associated_types: BTreeMap::new(),
                    });
                    continue;
                }
                // 型変数を中に含む型は、その実装の制約をさらに調べる。
                if state.assumptions.is_empty() || matches!(nested_target, Type::Var(_)) {
                    requirements_satisfied = false;
                    break;
                }
            }
            let nested = resolve_typed_goal(
                &requirement.trait_identity,
                &nested_target,
                Some(nested_arguments.as_slice()),
                trait_impl_index,
                state,
                depth + 1,
                Some(&current),
            );
            if nested.len() != 1 {
                requirements_satisfied = false;
                break;
            }
            // 演算子の制約は、結果が制約の定める型になる実装だけが満たす。
            let output = solver
                .substitution()
                .apply(bound_result(&requirement.target_ty, &requirement.arguments));
            if operator_output_differs(&nested[0].proof, &output) {
                requirements_satisfied = false;
                break;
            }
            nested_proofs.push(nested[0].proof.clone());
        }
        if requirements_satisfied {
            let substitution = entry
                .generic_parameters
                .iter()
                .filter_map(|(name, variable)| {
                    let fresh = renames.get(&variable.id())?;
                    Some((
                        name.clone(),
                        solver.substitution().apply(&Type::var(*fresh)).label(),
                    ))
                })
                .collect();
            let associated_types = entry
                .associated_types
                .iter()
                .map(|(item, value)| {
                    (
                        item.clone(),
                        solver
                            .substitution()
                            .apply(&rename_type_variables(value, &renames)),
                    )
                })
                .collect();
            resolved.push(ResolvedTraitImpl {
                entry,
                proof: TraitProof {
                    trait_identity: trait_identity.clone(),
                    impl_id: entry.impl_id.clone(),
                    self_type: target.label(),
                    explicit_arguments: head_arguments
                        .iter()
                        .map(|argument| solver.substitution().apply(argument).label())
                        .collect(),
                    substitution,
                    nested: nested_proofs,
                    associated_types,
                },
            });
        }
    }
    // Built-in proofs can depend on the bounds in the caller's scope.
    if !resolved.is_empty() && builtin_checks_before == state.builtin_checks {
        trait_impl_index.cache.borrow_mut().insert(
            canonical_goal,
            resolved
                .iter()
                .map(|candidate| (candidate.entry.impl_id.clone(), candidate.proof.clone()))
                .collect(),
        );
    }
    resolved
}

fn operator_output_differs(proof: &TraitProof, output: &Type) -> bool {
    is_operator_trait(&proof.trait_identity) && proof.associated_types.get("Output") != Some(output)
}

fn ancestor_chain_contains(
    mut ancestor: Option<&TraitGoalAncestor<'_>>,
    predicate: impl Fn(&TraitGoalAncestor<'_>) -> bool,
) -> bool {
    while let Some(candidate) = ancestor {
        if predicate(candidate) {
            return true;
        }
        ancestor = candidate.parent;
    }
    false
}

fn goal_strictly_contains(
    target: &Type,
    arguments: &[Type],
    ancestor_target: &Type,
    ancestor_arguments: &[Type],
) -> bool {
    let current_size = type_size(target) + arguments.iter().map(type_size).sum::<usize>();
    let ancestor_size =
        type_size(ancestor_target) + ancestor_arguments.iter().map(type_size).sum::<usize>();
    if current_size <= ancestor_size {
        return false;
    }
    type_contains(target, ancestor_target)
        || arguments
            .iter()
            .any(|argument| type_contains(argument, ancestor_target))
        || (!ancestor_arguments.is_empty()
            && ancestor_arguments.iter().all(|ancestor_argument| {
                type_contains(target, ancestor_argument)
                    || arguments
                        .iter()
                        .any(|argument| type_contains(argument, ancestor_argument))
            }))
}

fn type_size(ty: &Type) -> usize {
    match ty {
        Type::Var(_) | Type::Builtin(_) | Type::Bound { .. } => 1,
        Type::Forall { body, .. } => 1 + type_size(body),
        Type::Arrow {
            parameters, result, ..
        } => 1 + parameters.iter().map(type_size).sum::<usize>() + type_size(result),
        Type::App { arguments, .. } => 1 + arguments.iter().map(type_size).sum::<usize>(),
        Type::ExecutionGraph(graph) => 1 + type_size(&graph.input) + type_size(&graph.output),
        Type::Future { output, .. } => 1 + type_size(output),
        Type::PlanBuilder(builder) => 1 + type_size(&builder.input),
        Type::Record { fields } => 1 + fields.values().map(type_size).sum::<usize>(),
        Type::Slice { element } | Type::FixedArray { element, .. } => 1 + type_size(element),
        Type::Ref { target, .. } => 1 + type_size(target),
    }
}

fn type_contains(haystack: &Type, needle: &Type) -> bool {
    if haystack == needle {
        return true;
    }
    match haystack {
        Type::Var(_) | Type::Builtin(_) | Type::Bound { .. } => false,
        Type::Forall { body, .. } => type_contains(body, needle),
        Type::Arrow {
            parameters, result, ..
        } => {
            parameters
                .iter()
                .any(|parameter| type_contains(parameter, needle))
                || type_contains(result, needle)
        }
        Type::App { arguments, .. } => arguments
            .iter()
            .any(|argument| type_contains(argument, needle)),
        Type::ExecutionGraph(graph) => {
            type_contains(&graph.input, needle) || type_contains(&graph.output, needle)
        }
        Type::Future { output, .. } => type_contains(output, needle),
        Type::PlanBuilder(builder) => type_contains(&builder.input, needle),
        Type::Record { fields } => fields.values().any(|ty| type_contains(ty, needle)),
        Type::Slice { element } | Type::FixedArray { element, .. } => {
            type_contains(element, needle)
        }
        Type::Ref { target, .. } => type_contains(target, needle),
    }
}

pub(crate) fn impl_head_intersection(
    left: &TraitImplEntry,
    right: &TraitImplEntry,
) -> Option<(Type, Vec<Type>)> {
    if left.trait_identity != right.trait_identity
        || left.head_arguments.len() != right.head_arguments.len()
    {
        return None;
    }
    let (left, left_arguments, _, left_variables) = freshen_entry(left, 0);
    let (right, right_arguments, _, _) = freshen_entry(right, left_variables.len() as u32);
    let mut solver = ConstraintSolver::new();
    solver.unify(left.clone(), right).ok()?;
    for (left, right) in left_arguments.iter().cloned().zip(right_arguments) {
        solver.unify(left, right).ok()?;
    }
    let substitution = solver.substitution();
    Some((
        substitution.apply(&left),
        left_arguments
            .iter()
            .map(|ty| substitution.apply(ty))
            .collect(),
    ))
}

fn freshen_entry(
    entry: &TraitImplEntry,
    fresh_base: u32,
) -> (
    Type,
    Vec<Type>,
    Vec<TraitRequirement>,
    HashMap<u32, TypeVariable>,
) {
    let mut variables = BTreeSet::new();
    variables.extend(
        entry
            .head_target
            .free_type_variables()
            .into_iter()
            .map(|variable| variable.id()),
    );
    for argument in &entry.head_arguments {
        variables.extend(
            argument
                .free_type_variables()
                .into_iter()
                .map(|variable| variable.id()),
        );
    }
    for value in entry.associated_types.values() {
        variables.extend(value.free_type_variables().into_iter().map(|var| var.id()));
    }
    for requirement in &entry.requirements {
        variables.extend(
            requirement
                .target_ty
                .free_type_variables()
                .into_iter()
                .map(|variable| variable.id()),
        );
        for argument in &requirement.arguments {
            variables.extend(
                argument
                    .free_type_variables()
                    .into_iter()
                    .map(|variable| variable.id()),
            );
        }
    }
    let renames = variables
        .into_iter()
        .enumerate()
        .map(|(index, variable)| {
            (
                variable,
                TypeVariable::new(fresh_base.saturating_add(index as u32)),
            )
        })
        .collect::<HashMap<_, _>>();
    let rename = |ty: &Type| rename_type_variables(ty, &renames);
    let target = rename(&entry.head_target);
    let arguments = entry.head_arguments.iter().map(rename).collect();
    let requirements = entry
        .requirements
        .iter()
        .map(|requirement| TraitRequirement {
            trait_identity: requirement.trait_identity.clone(),
            target_ty: rename(&requirement.target_ty),
            arguments: requirement.arguments.iter().map(rename).collect(),
            span: requirement.span,
        })
        .collect();
    (target, arguments, requirements, renames)
}

fn rename_type_variables(ty: &Type, renames: &HashMap<u32, TypeVariable>) -> Type {
    match ty {
        Type::Var(variable) => renames
            .get(&variable.id())
            .copied()
            .map(Type::var)
            .unwrap_or_else(|| ty.clone()),
        Type::Builtin(_) | Type::Bound { .. } => ty.clone(),
        Type::Forall { arity, body } => Type::forall(*arity, rename_type_variables(body, renames)),
        Type::Arrow {
            parameters,
            result,
            call_effects,
            requires_unsafe,
        } => Type::arrow_with_effects(
            parameters
                .iter()
                .map(|parameter| rename_type_variables(parameter, renames))
                .collect(),
            rename_type_variables(result, renames),
            call_effects.clone(),
        ).with_call_safety(*requires_unsafe),
        Type::App {
            constructor,
            arguments,
        } => Type::app(
            constructor.clone(),
            arguments
                .iter()
                .map(|argument| rename_type_variables(argument, renames))
                .collect(),
        ),
        Type::ExecutionGraph(graph) => {
            let mut renamed = graph.clone();
            renamed.input = Box::new(rename_type_variables(&graph.input, renames));
            renamed.output = Box::new(rename_type_variables(&graph.output, renames));
            Type::ExecutionGraph(renamed)
        }
        Type::PlanBuilder(builder) => {
            let mut renamed = builder.clone();
            renamed.input = Box::new(rename_type_variables(&builder.input, renames));
            Type::PlanBuilder(renamed)
        }
        Type::Future {
            output,
            latent_effects,
        } => Type::Future {
            output: Box::new(rename_type_variables(output, renames)),
            latent_effects: latent_effects.clone(),
        },
        Type::Record { fields } => Type::record(
            fields
                .iter()
                .map(|(name, ty)| (name.clone(), rename_type_variables(ty, renames))),
        ),
        Type::Slice { element } => Type::slice(rename_type_variables(element, renames)),
        Type::FixedArray { element, length } => {
            Type::fixed_array(rename_type_variables(element, renames), *length)
        }
        Type::Ref { target, mutable } => {
            Type::reference(rename_type_variables(target, renames), *mutable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::traits::model::{StructuredTraitRef, TraitIdentity};
    use crate::typeck::BuiltinType;

    const NO_BUILTIN: &BuiltinGoal<'static> = &|_, _| None;

    fn key() -> TraitObligationKey {
        TraitObligationKey {
            trait_ref: StructuredTraitRef {
                identity: TraitIdentity::local("test", "Show"),
                arguments: vec!["i64".to_string()],
            },
            target: "i64".to_string(),
        }
    }

    fn entry(id: &str) -> TraitImplEntry {
        let int = Type::builtin(BuiltinType::Int);
        TraitImplEntry {
            impl_id: id.to_string(),
            trait_identity: TraitIdentity::local("test", "Show"),
            head_target: int.clone(),
            head_arguments: vec![int],
            generic_parameters: Vec::new(),
            associated_types: Default::default(),
            requirements: Vec::new(),
            dictionary_bounds: 0,
        }
    }

    fn generic_entry(id: &str) -> TraitImplEntry {
        let variable = TypeVariable::new(0);
        TraitImplEntry {
            impl_id: id.to_string(),
            trait_identity: TraitIdentity::local("test", "Show"),
            head_target: Type::var(variable),
            head_arguments: vec![Type::var(variable)],
            generic_parameters: vec![("$g0".to_string(), variable)],
            associated_types: Default::default(),
            requirements: Vec::new(),
            dictionary_bounds: 0,
        }
    }

    fn entry_with_identity_and_argument(
        id: &str,
        identity: TraitIdentity,
        argument: Type,
    ) -> TraitImplEntry {
        let int = Type::builtin(BuiltinType::Int);
        TraitImplEntry {
            impl_id: id.to_string(),
            trait_identity: identity,
            head_target: int,
            head_arguments: vec![argument],
            generic_parameters: Vec::new(),
            associated_types: Default::default(),
            requirements: Vec::new(),
            dictionary_bounds: 0,
        }
    }

    #[test]
    fn full_trait_identity_and_explicit_arguments_select_candidates() {
        let local = TraitIdentity::imported("pkg-a@1", "convert", "Convert");
        let foreign = TraitIdentity::imported("pkg-b@1", "convert", "Convert");
        let int = Type::builtin(BuiltinType::Int);
        let bool_ty = Type::builtin(BuiltinType::Bool);
        let mut index = TraitImplIndex::new();
        index.insert(
            key(),
            vec![
                entry_with_identity_and_argument("local-int", local.clone(), int.clone()),
                entry_with_identity_and_argument("local-bool", local.clone(), bool_ty.clone()),
                entry_with_identity_and_argument("foreign-int", foreign.clone(), int.clone()),
            ],
        );

        let outcome = resolve_typed_requirement_entries(
            &local,
            &int,
            Some(std::slice::from_ref(&bool_ty)),
            &index,
            NO_BUILTIN,
        );
        assert_eq!(outcome.candidates.len(), 1);
        assert_eq!(outcome.candidates[0].entry.impl_id, "local-bool");
        assert_eq!(outcome.candidates[0].proof.trait_identity, local);
        assert_eq!(outcome.candidates[0].proof.explicit_arguments, vec!["Bool"]);
    }

    #[test]
    fn resource_limits_share_a_stable_code_and_preserve_the_reason() {
        let mut index = TraitImplIndex::new();
        index.insert(key(), vec![entry("Show::a"), entry("Show::b")]);
        let int = Type::builtin(BuiltinType::Int);

        let candidate = resolve_typed_requirement_entries_with_limits(
            &TraitIdentity::local("test", "Show"),
            &int,
            None,
            &index,
            TraitSolverLimits {
                candidates: 1,
                ..TraitSolverLimits::default()
            },
            NO_BUILTIN,
            &[],
        );
        assert!(candidate
            .failures
            .contains(&TraitSolveFailure::ResourceLimit(
                TraitResourceLimit::Candidates
            )));

        let goal = resolve_typed_requirement_entries_with_limits(
            &TraitIdentity::local("test", "Show"),
            &int,
            None,
            &index,
            TraitSolverLimits {
                goals: 0,
                ..TraitSolverLimits::default()
            },
            NO_BUILTIN,
            &[],
        );
        assert!(goal
            .failures
            .contains(&TraitSolveFailure::ResourceLimit(TraitResourceLimit::Goals)));

        let mut fuel_index = TraitImplIndex::new();
        fuel_index.insert(key(), vec![entry("Show::a"), entry("Show::b")]);
        let fuel = resolve_typed_requirement_entries_with_limits(
            &TraitIdentity::local("test", "Show"),
            &int,
            None,
            &fuel_index,
            TraitSolverLimits {
                fuel: 0,
                ..TraitSolverLimits::default()
            },
            NO_BUILTIN,
            &[],
        );
        assert!(fuel
            .failures
            .contains(&TraitSolveFailure::ResourceLimit(TraitResourceLimit::Fuel)));
        for outcome in [&candidate, &goal, &fuel] {
            assert!(outcome
                .failures
                .iter()
                .all(|failure| failure.code() == "typeclass.solver.resource_limit"));
        }
    }

    #[test]
    fn module_goal_and_fuel_limits_accumulate_across_roots() {
        let int = Type::builtin(BuiltinType::Int);
        let mut goal_index = TraitImplIndex::with_module_limits(1, usize::MAX);
        goal_index.insert(key(), vec![entry("Show::i64")]);
        assert_eq!(
            resolve_typed_requirement_entries(
                &TraitIdentity::local("test", "Show"),
                &int,
                None,
                &goal_index,
                NO_BUILTIN,
            )
            .candidates
            .len(),
            1
        );
        assert!(resolve_typed_requirement_entries(
            &TraitIdentity::local("test", "Show"),
            &int,
            None,
            &goal_index,
            NO_BUILTIN,
        )
        .failures
        .contains(&TraitSolveFailure::ResourceLimit(
            TraitResourceLimit::ModuleGoals
        )));

        let mut fuel_index = TraitImplIndex::with_module_limits(usize::MAX, 2);
        fuel_index.insert(key(), vec![entry("Show::i64")]);
        assert!(resolve_typed_requirement_entries(
            &TraitIdentity::local("test", "Show"),
            &int,
            None,
            &fuel_index,
            NO_BUILTIN,
        )
        .failures
        .contains(&TraitSolveFailure::ResourceLimit(
            TraitResourceLimit::ModuleFuel
        )));
    }

    #[test]
    fn repeated_canonical_goal_hits_the_environment_cache() {
        let int = Type::builtin(BuiltinType::Int);
        let mut index = TraitImplIndex::new();
        index.insert(key(), vec![entry("Show::i64")]);
        let identity = TraitIdentity::local("test", "Show");
        let first = resolve_typed_requirement_entries(&identity, &int, None, &index, NO_BUILTIN);
        let second = resolve_typed_requirement_entries(&identity, &int, None, &index, NO_BUILTIN);
        assert_eq!(first.candidates.len(), 1);
        assert_eq!(first.telemetry.cache_hits, 0);
        assert_eq!(second.candidates.len(), 1);
        assert_eq!(second.telemetry.cache_hits, 1);
        assert_eq!(second.telemetry.candidates, 0);
        assert_eq!(index.telemetry().cache_hits, 1);
    }

    #[test]
    fn cache_keeps_builtin_requirements_scoped_to_each_query() {
        let int = Type::builtin(BuiltinType::Int);
        let identity = TraitIdentity::local("test", "Show");
        let marker = TraitIdentity::local("test", "Marker");
        let mut conditional = entry("Show::conditional");
        conditional.requirements.push(TraitRequirement {
            trait_identity: marker.clone(),
            target_ty: int.clone(),
            arguments: vec![int.clone()],
            span: Span::default(),
        });
        let mut index = TraitImplIndex::new();
        index.insert(key(), vec![entry("Show::unconditional"), conditional]);
        for (in_scope, expected) in [(false, 1), (true, 2), (false, 1)] {
            let prove_builtin = |goal: &TraitIdentity, target: &Type| {
                assert_eq!(target, &int);
                (*goal == marker).then_some(in_scope)
            };
            let outcome =
                resolve_typed_requirement_entries(&identity, &int, None, &index, &prove_builtin);
            assert_eq!(outcome.candidates.len(), expected);
            assert_eq!(outcome.telemetry.cache_hits, 0);
            assert!(outcome
                .candidates
                .iter()
                .all(|candidate| candidate.proof.nested.is_empty()));
        }
    }

    #[test]
    fn bounded_randomized_candidate_order_is_deterministic() {
        let int = Type::builtin(BuiltinType::Int);
        let expected = vec!["Show::$g0".to_string(), "Show::i64".to_string()];
        let mut seed = 0x5eed_u64;
        for _ in 0..128 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let mut entries = vec![generic_entry("Show::$g0"), entry("Show::i64")];
            if seed & 1 == 1 {
                entries.reverse();
            }
            let mut index = TraitImplIndex::new();
            index.insert(key(), entries);
            let outcome = resolve_typed_requirement_entries(
                &TraitIdentity::local("test", "Show"),
                &int,
                None,
                &index,
                NO_BUILTIN,
            );
            let ids = outcome
                .candidates
                .iter()
                .map(|candidate| candidate.entry.impl_id.clone())
                .collect::<Vec<_>>();
            assert_eq!(ids, expected);
            assert!(outcome.failures.is_empty());
        }
    }

    #[test]
    fn thousand_impl_hundred_goal_corpus_reports_bounded_telemetry() {
        use std::time::Instant;

        let identity = TraitIdentity::local("perf", "Bench");
        let mut index = TraitImplIndex::new();
        let entries = (0..1_000)
            .map(|candidate| {
                let target = Type::app(format!("T{candidate}"), Vec::new());
                entry_with_identity_and_argument(
                    format!("Bench::{candidate}").as_str(),
                    identity.clone(),
                    target,
                )
            })
            .collect::<Vec<_>>();
        index.insert(key(), entries);
        let self_ty = Type::builtin(BuiltinType::Int);
        let started = Instant::now();
        for goal in 0..100 {
            let argument = Type::app(format!("T{}", goal * 10), Vec::new());
            let outcome = resolve_typed_requirement_entries(
                &identity,
                &self_ty,
                Some(std::slice::from_ref(&argument)),
                &index,
                NO_BUILTIN,
            );
            assert_eq!(outcome.candidates.len(), 1);
            assert_eq!(outcome.telemetry.goals, 1);
            assert_eq!(outcome.telemetry.candidates, 1_000);
            assert_eq!(outcome.telemetry.fuel, 3_000);
            assert_eq!(outcome.telemetry.max_depth, 1);
            assert_eq!(outcome.telemetry.cache_hits, 0);
        }
        assert!(
            started.elapsed().as_secs_f64() < 2.0,
            "1,000 visible impl / 100 root goals exceeded the D010 2.0s ceiling"
        );
    }
}
