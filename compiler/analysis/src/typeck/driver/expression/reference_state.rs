//! Borrows only the mutable state needed to infer simple name references.
use super::super::{
    ConstraintSolver, FunctionStats, InferState, TypeEnv, TypeVarGen, TypecheckMetrics,
    TypecheckViolation,
};

pub(in crate::typeck::driver) struct NameLookupState<'a> {
    pub(super) env: &'a TypeEnv,
    pub(super) var_gen: &'a mut TypeVarGen,
    pub(super) solver: &'a ConstraintSolver,
    pub(super) stats: &'a mut FunctionStats,
    pub(super) metrics: &'a mut TypecheckMetrics,
    pub(super) violations: &'a mut Vec<TypecheckViolation>,
}

impl<'a> NameLookupState<'a> {
    pub(in crate::typeck::driver) fn borrow(state: &'a mut InferState<'_, '_>) -> Self {
        Self {
            env: state.env,
            var_gen: state.var_gen,
            solver: state.solver,
            stats: state.stats,
            metrics: state.metrics,
            violations: state.violations,
        }
    }
}
