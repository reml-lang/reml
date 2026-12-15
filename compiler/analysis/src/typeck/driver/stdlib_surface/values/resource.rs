//! Registers resource limit bindings for `std.concurrency.resource`.

use super::*;

pub(in super::super::super) fn apply_internal_resource_limits(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}
