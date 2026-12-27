//! Selects a common arm type independently of inference, scope creation, and dictionary registration.
use super::super::super::{
    expand_type_aliases, expr_exits_control_flow, unify_with_span, BuiltinType, Constraint,
    ConstraintSolver, Expr, FunctionStats, InferState, Type, TypeEnv, TypecheckMetrics,
    TypecheckViolation, TypedExprDraft,
};

pub(super) struct ArmTypes {
    current: Option<Type>,
    had_violations: bool,
    candidates: Vec<(Type, bool)>,
}
struct ArmMergeState<'a> {
    env: &'a TypeEnv,
    solver: &'a mut ConstraintSolver,
    constraints: &'a mut Vec<Constraint>,
    stats: &'a mut FunctionStats,
    metrics: &'a mut TypecheckMetrics,
    violations: &'a mut Vec<TypecheckViolation>,
}
impl ArmTypes {
    pub(super) fn new() -> Self {
        Self {
            current: None,
            had_violations: false,
            candidates: Vec::new(),
        }
    }
    pub(super) fn current(&self, solver: &ConstraintSolver) -> Option<Type> {
        Some(solver.substitution().apply(self.current.as_ref()?))
    }
    /// 腕の整数リテラルを読み替えた後の型に置き換える。
    pub(super) fn replace(&mut self, ty: Type) {
        self.current = Some(ty);
    }
    pub(super) fn observe(
        &mut self,
        body: &Expr,
        result: &TypedExprDraft,
        had_violations: bool,
        state: &mut InferState<'_, '_>,
    ) {
        self.merge(
            body,
            result,
            had_violations,
            ArmMergeState {
                env: state.env,
                solver: state.solver,
                constraints: state.constraints,
                stats: state.stats,
                metrics: state.metrics,
                violations: state.violations,
            },
        );
    }
    fn merge(
        &mut self,
        body: &Expr,
        result: &TypedExprDraft,
        had_violations: bool,
        state: ArmMergeState<'_>,
    ) {
        if !expr_exits_control_flow(body) {
            self.candidates.push((result.ty.clone(), had_violations));
            if let Some(existing) = self.current.as_ref() {
                let resolved_existing = state.solver.substitution().apply(existing);
                let resolved_body = state.solver.substitution().apply(&result.ty);
                let existing_unknown_without_branch_violation = !self.had_violations
                    && matches!(resolved_existing, Type::Builtin(BuiltinType::Unknown));
                let body_unknown_without_branch_violation =
                    !had_violations && matches!(resolved_body, Type::Builtin(BuiltinType::Unknown));
                if expand_type_aliases(&resolved_existing, state.env, state.violations).is_never()
                    && !expand_type_aliases(&resolved_body, state.env, state.violations).is_never()
                {
                    self.current = Some(resolved_body);
                    self.had_violations = had_violations;
                    return;
                } else if existing_unknown_without_branch_violation
                    && !matches!(resolved_body, Type::Builtin(BuiltinType::Unknown))
                {
                    self.current = Some(resolved_body);
                    self.had_violations = false;
                    return;
                }
                if body_unknown_without_branch_violation
                    && !matches!(resolved_existing, Type::Builtin(BuiltinType::Unknown))
                {
                    return;
                }
                state.stats.constraints += 1;
                state.metrics.record_constraint("match.arm");
                state
                    .constraints
                    .push(Constraint::equal(existing.clone(), result.ty.clone()));
                state.metrics.record_unify_call();
                unify_with_span(
                    state.env,
                    state.solver,
                    existing.clone(),
                    result.ty.clone(),
                    body.span,
                    state.violations,
                );
                self.had_violations |= had_violations;
            } else {
                self.current = Some(result.ty.clone());
                self.had_violations = had_violations;
            }
        }
    }
    pub(super) fn resolve(&self, solver: &ConstraintSolver) -> Type {
        let mut resolved_arm_type = self
            .current
            .as_ref()
            .map(|ty| solver.substitution().apply(ty))
            .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
        if matches!(resolved_arm_type, Type::Builtin(BuiltinType::Unknown)) {
            let mut concrete_candidate = None;
            let mut fallback_conflict = false;
            for (candidate, had_violations) in self.candidates.iter() {
                if *had_violations {
                    continue;
                }
                let resolved = solver.substitution().apply(candidate);
                if matches!(resolved, Type::Builtin(BuiltinType::Unknown)) {
                    continue;
                }
                if let Some(existing) = concrete_candidate.as_ref() {
                    if *existing != resolved {
                        fallback_conflict = true;
                        break;
                    }
                } else {
                    concrete_candidate = Some(resolved);
                }
            }
            if fallback_conflict {
                resolved_arm_type
            } else {
                concrete_candidate.unwrap_or(resolved_arm_type)
            }
        } else {
            if self.candidates.iter().any(|(candidate, _)| {
                let resolved = solver.substitution().apply(candidate);
                !resolved.is_never() && resolved != resolved_arm_type
            }) {
                resolved_arm_type.forget_call_effects();
            }
            resolved_arm_type
        }
    }
}
