//! Infers identifier expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    attach_std_api_id, constructor_type_from_binding, core_constructors, is_memory_layout_query,
    make_typed, warn_deprecated_alias, BuiltinType, Expr, ExprKind, FactoryLayoutDraft, Ident,
    Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::NameLookupState;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut NameLookupState<'_>,
) -> TypedExprDraft {
    let ExprKind::Identifier(ident) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    let env = state.env;
    let var_gen = &mut *state.var_gen;
    let solver = state.solver;
    let stats = &mut *state.stats;
    let metrics = &mut *state.metrics;
    let violations = &mut *state.violations;
    {
        let binding = env.lookup_source(ident.name.as_str());
        let mut canonical_constructor_name = None;
        let mut factory_layout = None;
        stats.record_local_reference(&ident.name, ident.span, binding);
        env.record_editor_local_reference(ident.span, binding);
        if let Some(value) =
            binding.and_then(|binding| super::super::comptime::reference(expr, binding))
        {
            return value;
        }
        if let Some(core) = binding
            .is_none()
            .then(|| core_constructors::bare(&ident.name))
            .flatten()
        {
            let ty = constructor_type_from_binding(core, var_gen, env, violations);
            return core_constructors::value(expr, core, solver.substitution().apply(&ty), false);
        }
        let mut ty = match binding {
            Some(binding) => {
                if !binding.imported {
                    warn_deprecated_alias(
                        violations,
                        ident.span,
                        &ident.name,
                        env.lookup_surface_metadata(&ident.name),
                    );
                }
                if binding.scheme.factory_layout_types.is_empty() {
                    binding.scheme.instantiate(var_gen)
                } else {
                    let (ty, _, substitution) =
                        binding.scheme.instantiate_with_substitution(var_gen);
                    factory_layout = Some(FactoryLayoutDraft::Instantiation(
                        binding.scheme.instantiate_factory_layouts(&substitution),
                    ));
                    ty
                }
            }
            None => match ident.name.as_str() {
                "format" => Type::arrow(
                    vec![Type::builtin(BuiltinType::Str)],
                    Type::builtin(BuiltinType::Str),
                ),
                other => {
                    if is_memory_layout_query(other) {
                        Type::builtin(BuiltinType::MemorySize)
                    } else if env.is_imported_namespace_alias(other) || other == "Reml" {
                        Type::builtin(BuiltinType::Unknown)
                    } else if let Some(binding) = env.lookup_type_constructor(other) {
                        env.record_editor_constructor_reference(ident.span, other, binding);
                        canonical_constructor_name = Some(binding.name.clone());
                        warn_deprecated_alias(
                            violations,
                            ident.span,
                            other,
                            env.lookup_type_constructor_surface(other),
                        );
                        let ty = constructor_type_from_binding(binding, var_gen, env, violations);
                        if matches!(ty, Type::Arrow { .. }) {
                            let newtype = env.lookup_type_decl(&binding.parent).is_some_and(|decl| {
                                matches!(decl.kind, super::super::TypeDeclKind::Newtype)
                            });
                            let ty = solver.substitution().apply(&ty);
                            return core_constructors::value(expr, binding, ty, newtype);
                        }
                        ty
                    } else if env.lookup_type_decl(other).is_some() {
                        Type::builtin(BuiltinType::Unknown)
                    } else {
                        violations.push(
                            TypecheckViolation::cfg_excluded_name(ident.span, other, env)
                                .unwrap_or_else(|| {
                                    TypecheckViolation::value_unresolved_ident(ident.span, other)
                                }),
                        );
                        stats.unresolved_identifiers += 1;
                        metrics.record_unresolved_identifier();
                        Type::builtin(BuiltinType::Unknown)
                    }
                }
            },
        };
        ty = solver.substitution().apply(&ty);
        let kind = super::extern_function_value(env, violations, &ident.name, ident.span, &mut ty)
            .unwrap_or_else(|| TypedExprKindDraft::Identifier {
                ident: Ident {
                    name: canonical_constructor_name.unwrap_or_else(|| ident.name.clone()),
                    span: ident.span,
                },
            });
        let mut value = attach_std_api_id(
            make_typed(expr, kind, ty, Vec::new()),
            env,
            ident.name.as_str(),
        );
        value.factory_layout = factory_layout;
        value
    }
}
