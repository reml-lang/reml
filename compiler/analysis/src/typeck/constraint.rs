//! Core data structures for type constraints and their solver.
//!
//! Represents type equality, capability, and implementation bounds and provides basic unification.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use smol_str::SmolStr;
use std::collections::HashSet;
use thiserror::Error;

/// Constraint-solving utilities for iterators.
pub mod iterator;

use super::types::{CapabilityContext, Type, TypeVariable};

/// A constraint in the type system.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Constraint, Type};
///
/// let constraint = Constraint::equal(
///     Type::builtin(BuiltinType::Int),
///     Type::builtin(BuiltinType::Int),
/// );
/// assert!(matches!(constraint, Constraint::Equal { .. }));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Constraint {
    /// An equality constraint between two types.
    Equal {
        /// The type on the left.
        left: Type,
        /// The type on the right.
        right: Type,
    },
    /// A capability requirement.
    HasCapability {
        /// The type subject to the requirement.
        ty: Type,
        /// The required capability.
        capability: SmolStr,
        /// Context such as the execution stage.
        context: CapabilityContext,
    },
    /// A required implementation bound.
    ImplBound {
        /// The type subject to the bound.
        ty: Type,
        /// The implementation name.
        implementation: SmolStr,
    },
}

impl Constraint {
    /// Creates an equality constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Constraint, Type};
    ///
    /// let constraint = Constraint::equal(
    ///     Type::builtin(BuiltinType::Bool),
    ///     Type::builtin(BuiltinType::Bool),
    /// );
    /// assert!(matches!(constraint, Constraint::Equal { .. }));
    /// ```
    pub fn equal(left: Type, right: Type) -> Self {
        Self::Equal { left, right }
    }

    /// Creates a capability constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Constraint, Type};
    ///
    /// let constraint = Constraint::has_capability(
    ///     Type::builtin(BuiltinType::Str),
    ///     "iterable",
    /// );
    /// assert!(matches!(constraint, Constraint::HasCapability { .. }));
    /// ```
    pub fn has_capability(ty: Type, capability: impl Into<SmolStr>) -> Self {
        Self::HasCapability {
            ty,
            capability: capability.into(),
            context: CapabilityContext::default(),
        }
    }

    /// Creates an implementation constraint.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Constraint, Type};
    ///
    /// let constraint = Constraint::impl_bound(
    ///     Type::builtin(BuiltinType::Int),
    ///     "Add",
    /// );
    /// assert!(matches!(constraint, Constraint::ImplBound { .. }));
    /// ```
    pub fn impl_bound(ty: Type, implementation: impl Into<SmolStr>) -> Self {
        Self::ImplBound {
            ty,
            implementation: implementation.into(),
        }
    }
}

/// A type substitution.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Substitution, Type, TypeVariable};
///
/// let variable = TypeVariable::new(0);
/// let mut substitution = Substitution::default();
/// substitution.insert(variable, Type::builtin(BuiltinType::Int));
/// let ty = substitution.apply(&Type::var(variable));
/// assert_eq!(ty.to_string(), "Int");
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct Substitution {
    /// The mapping from type variables to types.
    entries: IndexMap<TypeVariable, Type>,
}

impl Default for Substitution {
    /// Creates an empty substitution.
    fn default() -> Self {
        Self {
            entries: IndexMap::new(),
        }
    }
}

impl Substitution {
    /// Adds a binding to the substitution.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Substitution, Type, TypeVariable};
    ///
    /// let variable = TypeVariable::new(1);
    /// let mut substitution = Substitution::default();
    /// substitution.insert(variable, Type::builtin(BuiltinType::Float));
    /// assert!(substitution.get(&variable).is_some());
    /// ```
    pub fn insert(&mut self, variable: TypeVariable, ty: Type) {
        self.entries.insert(variable, ty);
    }

    /// Looks up a type variable's substitution.
    pub fn get(&self, variable: &TypeVariable) -> Option<&Type> {
        self.entries.get(variable)
    }

    /// Applies the substitution to a type.
    pub fn apply(&self, ty: &Type) -> Type {
        self.apply_with_visited(ty, &mut HashSet::new())
    }

    fn apply_with_visited(&self, ty: &Type, visited: &mut HashSet<TypeVariable>) -> Type {
        match ty {
            Type::Var(variable) => {
                let Some(bound) = self.get(variable) else {
                    return Type::Var(*variable);
                };
                if !visited.insert(*variable) {
                    return Type::Var(*variable);
                }
                let resolved = self.apply_with_visited(bound, visited);
                visited.remove(variable);
                resolved
            }
            Type::Builtin(_) | Type::Bound { .. } => ty.clone(),
            Type::Forall { arity, body } => {
                Type::forall(*arity, self.apply_with_visited(body, visited))
            }
            Type::Arrow {
                parameters,
                result,
                call_effects,
                requires_unsafe,
            } => {
                let parameters = parameters
                    .iter()
                    .map(|param| self.apply_with_visited(param, visited))
                    .collect::<Vec<_>>();
                let result = self.apply_with_visited(result, visited);
                Type::arrow_with_effects(parameters, result, call_effects.clone())
                    .with_call_safety(*requires_unsafe)
            }
            Type::App {
                constructor,
                arguments,
            } => {
                let arguments = arguments
                    .iter()
                    .map(|arg| self.apply_with_visited(arg, visited))
                    .collect();
                Type::app(constructor.clone(), arguments)
            }
            Type::Future {
                output,
                latent_effects,
            } => Type::Future {
                output: Box::new(self.apply(output)),
                latent_effects: latent_effects.clone(),
            },
            Type::ExecutionGraph(graph) => {
                let mut graph = graph.clone();
                graph.input = Box::new(self.apply_with_visited(&graph.input, visited));
                graph.output = Box::new(self.apply_with_visited(&graph.output, visited));
                Type::ExecutionGraph(graph)
            }
            Type::PlanBuilder(builder) => {
                let mut builder = builder.clone();
                builder.input = Box::new(self.apply_with_visited(&builder.input, visited));
                Type::PlanBuilder(builder)
            }
            Type::Record { fields } => Type::record(
                fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), self.apply_with_visited(ty, visited))),
            ),
            Type::FixedArray { element, length } => {
                Type::fixed_array(self.apply_with_visited(element, visited), *length)
            }
            Type::Slice { element } => Type::slice(self.apply_with_visited(element, visited)),
            Type::Ref { target, mutable } => {
                Type::reference(self.apply_with_visited(target, visited), *mutable)
            }
        }
    }

    /// Applies the substitution to an owned type, consuming the input.
    pub fn apply_unwrap(&self, ty: Type) -> Type {
        self.apply(&ty)
    }

    /// Merges another substitution into this one.
    pub fn merge(&mut self, other: Substitution) {
        for (variable, ty) in other.entries {
            self.entries.insert(variable, ty);
        }
    }
}

impl From<IndexMap<TypeVariable, Type>> for Substitution {
    /// Builds a substitution from an `IndexMap`.
    fn from(entries: IndexMap<TypeVariable, Type>) -> Self {
        Self { entries }
    }
}

/// A solver for type constraints.
///
/// # Notes
///
/// - The solver currently stores the substitutions found by unification.
#[derive(Debug, Clone)]
pub struct ConstraintSolver {
    substitution: Substitution,
    rigid_variables: HashSet<TypeVariable>,
}

impl ConstraintSolver {
    /// Creates a solver with no substitutions.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::ConstraintSolver;
    ///
    /// let solver = ConstraintSolver::new();
    /// assert!(solver.substitution().get(&reml_frontend::typeck::TypeVariable::new(0)).is_none());
    /// ```
    pub fn new() -> Self {
        Self {
            substitution: Substitution::default(),
            rigid_variables: HashSet::new(),
        }
    }

    /// 宣言で束縛した型変数を本体の推論から固定する。
    pub(super) fn add_rigid_variables(
        &mut self,
        variables: impl IntoIterator<Item = TypeVariable>,
    ) {
        self.rigid_variables.extend(variables);
    }

    /// 宣言した型パラメータの型変数か。
    pub(super) fn is_rigid(&self, variable: TypeVariable) -> bool {
        self.rigid_variables.contains(&variable)
    }

    /// Returns the current substitution.
    pub fn substitution(&self) -> &Substitution {
        &self.substitution
    }

    /// Unifies two types.
    ///
    /// # Errors
    ///
    /// Returns a `ConstraintSolverError` if the types differ or the occurs check fails.
    pub fn unify(&mut self, left: Type, right: Type) -> Result<(), ConstraintSolverError> {
        let left = self.substitution.apply(&left);
        let right = self.substitution.apply(&right);
        match (left, right) {
            (Type::Var(variable), ty) => self.bind_variable(variable, ty),
            (ty, Type::Var(variable)) => self.bind_variable(variable, ty),
            (left @ Type::Bound { .. }, right @ Type::Bound { .. }) if left == right => Ok(()),
            (
                Type::Forall {
                    arity: left,
                    body: first,
                },
                Type::Forall {
                    arity: right,
                    body: second,
                },
            ) if left == right => self.unify(*first, *second),
            (Type::Builtin(left_builtin), Type::Builtin(right_builtin))
                if left_builtin == right_builtin =>
            {
                Ok(())
            }
            (
                Type::Arrow {
                    parameters: left_params,
                    result: left_result,
                    call_effects: left_effects,
                    requires_unsafe: left_safety,
                },
                Type::Arrow {
                    parameters: right_params,
                    result: right_result,
                    call_effects: right_effects,
                    requires_unsafe: right_safety,
                },
            ) => {
                if left_params.len() != right_params.len() || left_safety != right_safety {
                    return Err(ConstraintSolverError::Mismatch(
                        Type::Arrow {
                            parameters: left_params,
                            result: left_result,
                            call_effects: left_effects,
                            requires_unsafe: left_safety,
                        },
                        Type::Arrow {
                            parameters: right_params,
                            result: right_result,
                            call_effects: right_effects,
                            requires_unsafe: right_safety,
                        },
                    ));
                }
                for (left_param, right_param) in
                    left_params.into_iter().zip(right_params.into_iter())
                {
                    self.unify(left_param, right_param)?;
                }
                self.unify(*left_result, *right_result)
            }
            (Type::Record { fields: left }, Type::Record { fields: right }) => {
                if !left.keys().eq(right.keys()) {
                    return Err(ConstraintSolverError::Mismatch(
                        Type::Record { fields: left },
                        Type::Record { fields: right },
                    ));
                }
                for ((_, left), (_, right)) in left.into_iter().zip(right) {
                    self.unify(left, right)?;
                }
                Ok(())
            }
            (
                Type::App {
                    constructor: left_ctor,
                    arguments: left_arguments,
                },
                Type::App {
                    constructor: right_ctor,
                    arguments: right_arguments,
                },
            ) => {
                if left_ctor != right_ctor || left_arguments.len() != right_arguments.len() {
                    return Err(ConstraintSolverError::Mismatch(
                        Type::App {
                            constructor: left_ctor,
                            arguments: left_arguments,
                        },
                        Type::App {
                            constructor: right_ctor,
                            arguments: right_arguments,
                        },
                    ));
                }
                for (left_arg, right_arg) in
                    left_arguments.into_iter().zip(right_arguments.into_iter())
                {
                    self.unify(left_arg, right_arg)?;
                }
                Ok(())
            }
            (Type::Future { output: left, .. }, Type::Future { output: right, .. }) => {
                self.unify(*left, *right)
            }
            (Type::ExecutionGraph(left), Type::ExecutionGraph(right)) => {
                self.unify(*left.input, *right.input)?;
                self.unify(*left.output, *right.output)
            }
            (Type::PlanBuilder(left), Type::PlanBuilder(right)) => {
                self.unify(*left.input, *right.input)
            }
            (
                Type::FixedArray {
                    element: left,
                    length: left_len,
                },
                Type::FixedArray {
                    element: right,
                    length: right_len,
                },
            ) if left_len == right_len => self.unify(*left, *right),
            (
                Type::App {
                    constructor,
                    mut arguments,
                },
                Type::Slice { element },
            )
            | (
                Type::Slice { element },
                Type::App {
                    constructor,
                    mut arguments,
                },
            ) if constructor.as_str() == "Array" && arguments.len() == 1 => {
                let element_ty = arguments.pop().expect("Array expects 1 type argument");
                self.unify(element_ty, *element)
            }
            (Type::Slice { element: left }, Type::Slice { element: right }) => {
                self.unify(*left, *right)
            }
            (
                Type::Ref {
                    target: left_target,
                    mutable: left_mutable,
                },
                Type::Ref {
                    target: right_target,
                    mutable: right_mutable,
                },
            ) => {
                if left_mutable != right_mutable {
                    return Err(ConstraintSolverError::Mismatch(
                        Type::Ref {
                            target: left_target,
                            mutable: left_mutable,
                        },
                        Type::Ref {
                            target: right_target,
                            mutable: right_mutable,
                        },
                    ));
                }
                self.unify(*left_target, *right_target)
            }
            (left, right) => Err(ConstraintSolverError::Mismatch(left, right)),
        }
    }

    /// Adds a binding for a type variable.
    fn bind_variable(
        &mut self,
        variable: TypeVariable,
        ty: Type,
    ) -> Result<(), ConstraintSolverError> {
        let placeholder = Type::Var(variable);
        if ty == placeholder {
            return Ok(());
        }
        if ty.has_open_binder() {
            return Err(ConstraintSolverError::Mismatch(placeholder, ty));
        }
        if self.rigid_variables.contains(&variable) {
            if let Type::Var(inferred) = ty {
                if !self.rigid_variables.contains(&inferred) {
                    self.substitution.insert(inferred, placeholder);
                    return Ok(());
                }
            }
            return Err(ConstraintSolverError::Mismatch(placeholder, ty));
        }
        if ty.contains_variable(&variable) {
            return Err(ConstraintSolverError::Occurs(variable, ty));
        }
        self.substitution.insert(variable, ty);
        Ok(())
    }

    /// Returns the substitution accumulated so far as the solution.
    ///
    /// # Notes
    ///
    /// - The current implementation returns its accumulated substitution without evaluating the constraint list.
    pub fn solve(
        &self,
        _constraints: &[Constraint],
    ) -> Result<Substitution, ConstraintSolverError> {
        Ok(self.substitution.clone())
    }
}

impl Default for ConstraintSolver {
    /// Creates a solver with no substitutions.
    fn default() -> Self {
        Self::new()
    }
}

/// An error from the constraint solver.
#[derive(Debug, Error)]
pub enum ConstraintSolverError {
    /// An unimplemented operation was requested.
    #[error("constraint solver の実装が完了していません: {0}")]
    NotImplemented(String),
    /// The types could not be unified.
    #[error("{0} と {1} は一致しません")]
    Mismatch(Type, Type),
    /// The occurs check failed.
    #[error("型変数 {0} が {1} に出現するため unify できません")]
    Occurs(TypeVariable, Type),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::{
        BuiltinType, ExecutionGraphCaptureContract, Scheme, StageId, StageRequirement, TypeVarGen,
    };
    use std::collections::BTreeSet;

    #[test]
    fn instantiation_and_substitution_preserve_callable_effects() {
        let var = TypeVariable::new(17);
        let value_type = Type::arrow(
            vec![Type::record([("value".into(), Type::var(var))])],
            Type::var(var),
        );
        let mut scheme = Scheme::simple(value_type).with_effects(["panic", "io"]);
        scheme.quantifiers.push(var);
        let mut variables = TypeVarGen::default();
        let instantiated = scheme.instantiate(&mut variables);
        let concrete = Type::builtin(BuiltinType::Int);
        let mut solver = ConstraintSolver::new();
        solver
            .unify(
                instantiated.clone(),
                Type::arrow(
                    vec![Type::record([("value".into(), concrete.clone())])],
                    concrete,
                ),
            )
            .unwrap();
        let resolved = solver.substitution().apply(&instantiated);
        assert_eq!(resolved.free_type_variables().len(), 0);
        assert_eq!(resolved.call_effects().unwrap(), ["io", "panic"]);
        scheme.set_effects(BTreeSet::from(["io".into()]), true);
        assert!(scheme.instantiate(&mut variables).call_effects().is_none());
    }

    #[test]
    fn unify_matches_record_labels_and_substitutes_field_types() {
        let variable = TypeVariable::new(17);
        let mut solver = ConstraintSolver::default();
        let generic = Type::record([
            ("z".into(), Type::var(variable)),
            ("a".into(), Type::builtin(BuiltinType::Bool)),
        ]);
        let concrete = Type::record([
            ("a".into(), Type::builtin(BuiltinType::Bool)),
            ("z".into(), Type::builtin(BuiltinType::Int)),
        ]);
        solver.unify(generic.clone(), concrete.clone()).unwrap();
        assert_eq!(solver.substitution().apply(&generic), concrete);
        assert!(solver
            .unify(
                concrete,
                Type::record([
                    ("a".into(), Type::builtin(BuiltinType::Bool)),
                    ("other".into(), Type::builtin(BuiltinType::Int)),
                ])
            )
            .is_err());
    }

    #[test]
    fn unification_treats_never_as_distinct_from_inhabited_types() {
        let mut solver = ConstraintSolver::default();
        assert!(solver
            .unify(
                Type::app("Never", Vec::new()),
                Type::builtin(BuiltinType::Int)
            )
            .is_err());
        assert!(solver
            .unify(
                Type::builtin(BuiltinType::Str),
                Type::app("Never", Vec::new())
            )
            .is_err());
    }

    #[test]
    fn occurs_check_rejects_cycles_through_record_fields() {
        let variable = TypeVariable::new(17);
        let mut solver = ConstraintSolver::default();
        assert!(matches!(
            solver.unify(
                Type::var(variable),
                Type::record([("nested".into(), Type::var(variable)),])
            ),
            Err(ConstraintSolverError::Occurs(_, _))
        ));
    }

    #[test]
    fn substitution_resolves_chained_type_variables() {
        let first = TypeVariable::new(1);
        let second = TypeVariable::new(2);
        let mut substitution = Substitution::default();
        substitution.insert(first, Type::var(second));
        substitution.insert(second, Type::builtin(BuiltinType::Int));

        assert_eq!(
            substitution.apply(&Type::var(first)),
            Type::builtin(BuiltinType::Int)
        );
    }

    #[test]
    fn solver_rejects_rebinding_a_resolved_type_variable() {
        let container = TypeVariable::new(1);
        let element = TypeVariable::new(2);
        let mut solver = ConstraintSolver::new();
        solver
            .unify(
                Type::var(container),
                Type::app("List", vec![Type::var(element)]),
            )
            .expect("container binding");
        solver
            .unify(Type::var(element), Type::builtin(BuiltinType::Int))
            .expect("element binding");

        assert!(matches!(
            solver.unify(
                Type::var(container),
                Type::app("List", vec![Type::builtin(BuiltinType::Str)])
            ),
            Err(ConstraintSolverError::Mismatch(_, _))
        ));
    }

    #[test]
    fn substitution_preserves_execution_graph_latent_contracts() {
        let input = TypeVariable::new(41);
        let output = TypeVariable::new(42);
        let mut graph = Type::execution_graph(Type::var(input), Type::var(output));
        let Type::ExecutionGraph(contract) = &mut graph else {
            unreachable!("execution graph carrier")
        };
        contract.latent_effects.insert("io.read".into());
        contract
            .required_capabilities
            .insert("io".into(), StageRequirement::AtLeast(StageId::stable()));
        contract.capture = ExecutionGraphCaptureContract::SingleUse;

        let mut substitution = Substitution::default();
        substitution.insert(input, Type::builtin(BuiltinType::Bytes));
        substitution.insert(output, Type::builtin(BuiltinType::Int));
        let resolved = substitution.apply(&graph);
        let Type::ExecutionGraph(contract) = resolved else {
            panic!("carrier must survive substitution")
        };
        assert_eq!(*contract.input, Type::builtin(BuiltinType::Bytes));
        assert_eq!(*contract.output, Type::builtin(BuiltinType::Int));
        assert_eq!(
            contract.latent_effects,
            ["io.read".into()].into_iter().collect()
        );
        assert_eq!(contract.capture, ExecutionGraphCaptureContract::SingleUse);
        assert_eq!(
            contract.required_capabilities["io"].base_stage(),
            &StageId::stable()
        );
    }

    #[test]
    fn execution_graph_unification_matches_visible_types_without_activating_latent_contracts() {
        let mut left = Type::execution_graph(
            Type::builtin(BuiltinType::Unit),
            Type::builtin(BuiltinType::Int),
        );
        let right = left.clone();
        let Type::ExecutionGraph(contract) = &mut left else {
            unreachable!("execution graph carrier")
        };
        contract.latent_effects.insert("io.write".into());
        ConstraintSolver::new()
            .unify(left, right)
            .expect("潜在契約はplan APIが合成し、通常単一化では効果を発火しない");
    }
}
