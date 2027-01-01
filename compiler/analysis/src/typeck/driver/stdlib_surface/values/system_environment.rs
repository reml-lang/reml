//! Registers the value binding for `argv`.

use super::*;

pub(in super::super::super) fn apply_std_argv(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    registry.register(
        "argv",
        Scheme::simple(Type::arrow(
            Vec::new(),
            Type::app("List", vec![Type::builtin(BuiltinType::Str)]),
        ))
        .with_effects(["process"]),
    )
}
