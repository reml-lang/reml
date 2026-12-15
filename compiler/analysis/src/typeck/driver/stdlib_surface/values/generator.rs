//! Registers the prelude binding for `Generator.from_fn`.

use super::*;

pub(in super::super::super) fn apply_prelude_generator_from_fn(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let generator_of = |ty| Type::app("Generator", vec![ty]);

    let t = registry.next_type_var();
    registry.register_poly(
        "Generator.from_fn",
        vec![t],
        Type::arrow(
            vec![Type::arrow(Vec::new(), option_of(Type::var(t)))],
            generator_of(Type::var(t)),
        ),
    )
}
