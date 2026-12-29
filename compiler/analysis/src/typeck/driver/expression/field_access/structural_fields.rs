//! Builds built-in method types and constraints for ordinary fields independently of recursion, dictionary, and loop state.
use super::super::super::{
    lookup_type_decl_with_qualified_fallback, unify_with_span, BuiltinType, Constraint,
    ConstraintSolver, FunctionStats, Ident, Type, TypeDeclKind, TypeEnv, TypeVarGen,
    TypecheckMetrics, TypecheckViolation, TypedExprDraft,
};
pub(super) struct StructuralFieldState<'a> {
    pub(super) env: &'a TypeEnv,
    pub(super) var_gen: &'a mut TypeVarGen,
    pub(super) solver: &'a mut ConstraintSolver,
    pub(super) constraints: &'a mut Vec<Constraint>,
    pub(super) stats: &'a mut FunctionStats,
    pub(super) metrics: &'a mut TypecheckMetrics,
    pub(super) violations: &'a mut Vec<TypecheckViolation>,
}
pub(super) fn result_type(
    field: &Ident,
    target_result: &TypedExprDraft,
    target_ty: Type,
    state: StructuralFieldState<'_>,
) -> Type {
    let StructuralFieldState {
        env,
        var_gen,
        solver,
        constraints,
        stats,
        metrics,
        violations,
    } = state;
    // 関数の値には欄も組込みのメソッドもない。
    let referent = super::super::super::pattern_referent(&target_ty);
    if matches!(referent, Type::Arrow { .. } | Type::Forall { .. }) {
        violations.push(TypecheckViolation::value_unknown_member(
            field.span,
            &referent.source_display().to_string(),
            &field.name,
        ));
        return var_gen.fresh_type();
    }
    let unit = Type::builtin(BuiltinType::Unit);
    let int_ty = Type::builtin(BuiltinType::Int);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    match field.name.as_str() {
        "to_string" => Type::arrow(vec![], Type::builtin(BuiltinType::Str)),
        "len" => match target_ty {
            Type::Builtin(BuiltinType::Str) => Type::arrow(vec![], int_ty),
            _ => {
                let elem = var_gen.fresh_type();
                let array_ty = Type::slice(elem);
                stats.constraints += 1;
                metrics.record_constraint("method.len.array");
                constraints.push(Constraint::equal(
                    target_result.ty.clone(),
                    array_ty.clone(),
                ));
                metrics.record_unify_call();
                unify_with_span(
                    env,
                    solver,
                    array_ty.clone(),
                    target_result.ty.clone(),
                    target_result.span,
                    violations,
                );
                Type::arrow(vec![], int_ty)
            }
        },
        "is_empty" => {
            let bool_ty = Type::builtin(BuiltinType::Bool);
            match target_ty {
                Type::Builtin(BuiltinType::Str) => Type::arrow(vec![], bool_ty),
                _ => {
                    let elem = var_gen.fresh_type();
                    let array_ty = Type::slice(elem);
                    stats.constraints += 1;
                    metrics.record_constraint("method.is_empty.array");
                    constraints.push(Constraint::equal(
                        target_result.ty.clone(),
                        array_ty.clone(),
                    ));
                    metrics.record_unify_call();
                    unify_with_span(
                        env,
                        solver,
                        array_ty.clone(),
                        target_result.ty.clone(),
                        target_result.span,
                        violations,
                    );
                    Type::arrow(vec![], bool_ty)
                }
            }
        }
        "with_space" => {
            let elem = var_gen.fresh_type();
            let parser_ty = parser_of(elem.clone());
            stats.constraints += 1;
            metrics.record_constraint("method.with_space.parse");
            constraints.push(Constraint::equal(
                target_result.ty.clone(),
                parser_ty.clone(),
            ));
            metrics.record_unify_call();
            unify_with_span(
                env,
                solver,
                parser_ty.clone(),
                target_result.ty.clone(),
                target_result.span,
                violations,
            );
            Type::arrow(vec![parser_of(unit.clone())], parser_ty)
        }
        "space_id" => {
            let parser_ty = parser_of(unit.clone());
            stats.constraints += 1;
            metrics.record_constraint("method.space_id.parse");
            constraints.push(Constraint::equal(
                target_result.ty.clone(),
                parser_ty.clone(),
            ));
            metrics.record_unify_call();
            unify_with_span(
                env,
                solver,
                parser_ty,
                target_result.ty.clone(),
                target_result.span,
                violations,
            );
            Type::arrow(vec![], Type::app("ParserId", vec![]))
        }
        "starts_with" => {
            if matches!(target_ty, Type::Builtin(BuiltinType::Str)) {
                Type::arrow(
                    vec![Type::builtin(BuiltinType::Str)],
                    Type::builtin(BuiltinType::Bool),
                )
            } else {
                var_gen.fresh_type()
            }
        }
        "push" => {
            let elem = var_gen.fresh_type();
            let array_ty = Type::slice(elem.clone());
            stats.constraints += 1;
            metrics.record_constraint("method.push.array");
            constraints.push(Constraint::equal(
                target_result.ty.clone(),
                array_ty.clone(),
            ));
            metrics.record_unify_call();
            unify_with_span(
                env,
                solver,
                array_ty.clone(),
                target_result.ty.clone(),
                target_result.span,
                violations,
            );
            Type::arrow(vec![elem], Type::builtin(BuiltinType::Unit))
        }
        "pop" => {
            let elem = var_gen.fresh_type();
            let array_ty = Type::slice(elem.clone());
            stats.constraints += 1;
            metrics.record_constraint("method.pop.array");
            constraints.push(Constraint::equal(
                target_result.ty.clone(),
                array_ty.clone(),
            ));
            metrics.record_unify_call();
            unify_with_span(
                env,
                solver,
                array_ty.clone(),
                target_result.ty.clone(),
                target_result.span,
                violations,
            );
            Type::arrow(vec![], Type::app("Option", vec![elem]))
        }
        _ if matches!(target_ty, Type::Builtin(ty) if ty != BuiltinType::Unknown) => {
            violations.push(TypecheckViolation::value_unknown_member(
                field.span,
                &target_ty.source_display().to_string(),
                &field.name,
            ));
            var_gen.fresh_type()
        }
        _ => {
            // 組込みの集合・選択型にはフィールドがない。未知の名前をここで拒否する。
            let storage = super::super::super::pattern_referent(&target_ty);
            let fieldless = match storage {
                Type::FixedArray { .. } | Type::Slice { .. } => true,
                Type::App { constructor, .. } => {
                    matches!(
                        constructor.as_str(),
                        "List" | "Option" | "Result" | "Map" | "Set"
                    ) || lookup_type_decl_with_qualified_fallback(env, constructor)
                        // An opaque type publishes operations, never its fields.
                        // Parser combinators are resolved as methods after this step.
                        .is_some_and(|binding| {
                            binding.kind == TypeDeclKind::Opaque && binding.name != "Parser"
                        })
                }
                _ => false,
            };
            if fieldless {
                violations.push(TypecheckViolation::value_unknown_member(
                    field.span,
                    &storage.source_display().to_string(),
                    &field.name,
                ));
            }
            var_gen.fresh_type()
        }
    }
}
