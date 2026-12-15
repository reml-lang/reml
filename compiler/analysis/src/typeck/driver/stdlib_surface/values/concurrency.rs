//! Registers value bindings for the `std.concurrency` family.

use super::*;

pub(in super::super::super) fn apply_std_concurrency_actor_early(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_actor_late(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_stream(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_task_future(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_task_spawn(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_task_restart(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super::super) fn apply_std_concurrency_task_scope(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}
