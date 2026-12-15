//! Registers the compatibility binding for `std.parse.span.empty`.

use super::*;

pub(in super::super::super) fn apply_std_parse_span_empty(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    registry.register_poly(
        "std.parse.span.empty",
        Vec::new(),
        Type::arrow(Vec::new(), Type::app("Span", Vec::new())),
    )
}
