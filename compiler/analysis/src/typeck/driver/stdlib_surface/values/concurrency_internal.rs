//! Registers concurrency payload, timeout, and cancellation token helpers.

use super::*;

pub(in super::super::super) fn apply_async_internal_helpers(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let int_ty = Type::builtin(BuiltinType::Int);
    let str_ty = Type::builtin(BuiltinType::Str);
    let unit_ty = Type::builtin(BuiltinType::Unit);
    let tuple2_int = Type::app("Tuple", vec![int_ty.clone(), int_ty.clone()]);
    let tuple3_int = Type::app(
        "Tuple",
        vec![int_ty.clone(), int_ty.clone(), int_ty.clone()],
    );
    let duration_ty = Type::app("Duration", Vec::new());

    registry.register_poly(
        "base.runtime.async.sleep_ms_payload",
        Vec::new(),
        Type::arrow(vec![int_ty.clone()], tuple2_int.clone()),
    )?;
    registry.register_poly(
        "base.runtime.async.wait_io_ms_payload",
        Vec::new(),
        Type::arrow(vec![int_ty.clone()], tuple2_int),
    )?;
    registry.register_poly(
        "base.runtime.async.sleep_ms_cancelable_payload",
        Vec::new(),
        Type::arrow(vec![int_ty.clone(), int_ty.clone()], tuple3_int.clone()),
    )?;
    registry.register_poly(
        "base.runtime.async.cancel_after_ms_payload",
        Vec::new(),
        Type::arrow(vec![int_ty.clone(), int_ty.clone()], tuple3_int),
    )?;

    let t_future = registry.next_type_var();
    let t_origin = registry.next_type_var();
    registry.register_poly(
        "base.runtime.async.timeout_payload",
        vec![t_future, t_origin],
        Type::arrow(
            vec![Type::var(t_future), int_ty.clone(), Type::var(t_origin)],
            Type::app(
                "Tuple",
                vec![
                    int_ty.clone(),
                    Type::var(t_future),
                    int_ty.clone(),
                    Type::var(t_origin),
                ],
            ),
        ),
    )?;
    registry.register_poly(
        "base.runtime.async.timeout",
        vec![t_future],
        Type::arrow(
            vec![Type::var(t_future), duration_ty],
            Type::app(
                "Tuple",
                vec![int_ty.clone(), Type::var(t_future), int_ty.clone(), str_ty],
            ),
        ),
    )?;
    registry.register_poly(
        "base.runtime.async.cancel_token_new",
        Vec::new(),
        Type::arrow(Vec::new(), int_ty.clone()),
    )?;
    registry.register_poly(
        "base.runtime.async.cancel_token_free",
        Vec::new(),
        Type::arrow(vec![int_ty.clone()], unit_ty.clone()),
    )?;
    registry.register_poly(
        "base.runtime.async.cancel_token_cancel",
        Vec::new(),
        Type::arrow(vec![int_ty], unit_ty),
    )
}
