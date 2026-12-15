//! Infers module path expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    attach_std_api_id, constructor_type_from_binding, make_typed, module_path_last_segment,
    warn_deprecated_alias, BuiltinType, Expr, ExprKind, Ident, Type, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};
use super::NameLookupState;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut NameLookupState<'_>,
) -> TypedExprDraft {
    let ExprKind::ModulePath(path) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    let env = state.env;
    let var_gen = &mut *state.var_gen;
    let solver = state.solver;
    let stats = &mut *state.stats;
    let metrics = &mut *state.metrics;
    let violations = &mut *state.violations;
    {
        let name = path.render();
        let constructor_binding = env.lookup_type_constructor(name.as_str()).or_else(|| {
            module_path_last_segment(path)
                .and_then(|segment| env.lookup_type_constructor(segment.name.as_str()))
        });
        let canonical_constructor_name = constructor_binding.map(|binding| binding.name.clone());
        let mut ty = match env.lookup_source(name.as_str()) {
            Some(binding) => {
                if let Some(value) = super::super::comptime::reference(expr, binding) {
                    return value;
                }
                if !binding.imported {
                    warn_deprecated_alias(
                        violations,
                        expr.span,
                        &name,
                        env.lookup_surface_metadata(&name),
                    );
                }
                binding.scheme.instantiate(var_gen)
            }
            None => {
                let tail = module_path_last_segment(path).map(|segment| segment.name.as_str());
                match tail {
                    Some("Some") => {
                        let t = var_gen.fresh_type();
                        Type::arrow(vec![t.clone()], Type::app("Option", vec![t]))
                    }
                    Some("None") => {
                        let t = var_gen.fresh_type();
                        Type::app("Option", vec![t])
                    }
                    Some("format") => Type::arrow(
                        vec![Type::builtin(BuiltinType::Str)],
                        Type::builtin(BuiltinType::Str),
                    ),
                    Some("Ok") => {
                        let ok_ty = var_gen.fresh_type();
                        let err_ty = var_gen.fresh_type();
                        Type::arrow(
                            vec![ok_ty.clone()],
                            Type::app("Result", vec![ok_ty, err_ty]),
                        )
                    }
                    Some("Err") => {
                        let ok_ty = var_gen.fresh_type();
                        let err_ty = var_gen.fresh_type();
                        Type::arrow(
                            vec![err_ty.clone()],
                            Type::app("Result", vec![ok_ty, err_ty]),
                        )
                    }
                    Some(other) => {
                        if let Some(binding) = constructor_binding {
                            env.record_editor_constructor_reference(expr.span, &name, binding);
                            warn_deprecated_alias(
                                violations,
                                expr.span,
                                &name,
                                env.lookup_type_constructor_surface(&name),
                            );
                            constructor_type_from_binding(binding, var_gen, env, violations)
                        } else {
                            violations
                                .push(TypecheckViolation::value_unresolved_ident(expr.span, other));
                            stats.unresolved_identifiers += 1;
                            metrics.record_unresolved_identifier();
                            Type::builtin(BuiltinType::Unknown)
                        }
                    }
                    None => {
                        violations.push(TypecheckViolation::value_unresolved_ident(
                            expr.span,
                            name.as_str(),
                        ));
                        stats.unresolved_identifiers += 1;
                        metrics.record_unresolved_identifier();
                        Type::builtin(BuiltinType::Unknown)
                    }
                }
            }
        };
        ty = solver.substitution().apply(&ty);
        let kind = super::extern_function_value(env, violations, &name, expr.span, &mut ty)
            .unwrap_or_else(|| TypedExprKindDraft::Identifier {
                ident: Ident {
                    name: canonical_constructor_name.unwrap_or_else(|| name.clone()),
                    span: expr.span,
                },
            });
        let typed = make_typed(expr, kind, ty, Vec::new());
        attach_std_api_id(typed, env, name.as_str())
    }
}
