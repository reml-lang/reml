//! Registers value bindings for `std.interop.c.raw`.

use super::*;

pub(in super::super::super) fn apply_std_interop_c_raw(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let int_ty = Type::builtin(BuiltinType::Int);
    let uint_ty = Type::builtin(BuiltinType::UInt);
    let str_ty = Type::builtin(BuiltinType::Str);
    let unsafe_error_ty = Type::app("UnsafeError", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let ptr_of = |ty| Type::app("Ptr", vec![ty]);
    let mut_ptr_of = |ty| Type::app("MutPtr", vec![ty]);
    let unsafe_arrow = |parameters, result| Type::arrow(parameters, result).with_call_safety(true);

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.addr_of",
        vec![t],
        Type::arrow(vec![Type::var(t)], ptr_of(Type::var(t))),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.require_non_null",
        vec![t],
        Type::arrow(
            vec![ptr_of(Type::var(t))],
            result_of(
                Type::app("NonNullPtr", vec![Type::var(t)]),
                unsafe_error_ty.clone(),
            ),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.span_from_raw_parts",
        vec![t],
        unsafe_arrow(
            vec![ptr_of(Type::var(t)), uint_ty.clone()],
            result_of(
                Type::app("Span", vec![Type::var(t)]),
                unsafe_error_ty.clone(),
            ),
        ),
        ["unsafe"],
    )?;
    let t = registry.next_type_var();
    let span_ty = Type::app("Span", vec![Type::var(t)]);
    registry.register_poly_with_effects(
        "std.interop.c.raw.span_split_at",
        vec![t],
        Type::arrow(
            vec![span_ty.clone(), uint_ty.clone()],
            result_of(
                Type::app("Tuple", vec![span_ty.clone(), span_ty.clone()]),
                unsafe_error_ty.clone(),
            ),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.debug_repr",
        vec![t],
        Type::arrow(vec![ptr_of(Type::var(t))], str_ty),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.check_alignment",
        vec![t],
        Type::arrow(vec![ptr_of(Type::var(t))], bool_ty),
        ["unsafe"],
    )?;

    registry.register_poly_with_effects(
        "std.interop.c.raw.bounds_check",
        Vec::new(),
        Type::arrow(
            vec![
                ptr_of(uint_ty.clone()),
                int_ty.clone(),
                Type::app("Tuple", vec![uint_ty.clone(), uint_ty.clone()]),
            ],
            result_of(unit.clone(), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.read",
        vec![t],
        unsafe_arrow(
            vec![ptr_of(Type::var(t))],
            result_of(Type::var(t), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.read_unaligned",
        vec![t],
        unsafe_arrow(
            vec![ptr_of(Type::var(t))],
            result_of(Type::var(t), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.write",
        vec![t],
        unsafe_arrow(
            vec![mut_ptr_of(Type::var(t)), Type::var(t)],
            result_of(unit.clone(), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.write_unaligned",
        vec![t],
        unsafe_arrow(
            vec![mut_ptr_of(Type::var(t)), Type::var(t)],
            result_of(unit.clone(), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.copy_to",
        vec![t],
        unsafe_arrow(
            vec![
                ptr_of(Type::var(t)),
                mut_ptr_of(Type::var(t)),
                uint_ty.clone(),
            ],
            result_of(unit.clone(), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.copy_nonoverlapping",
        vec![t],
        unsafe_arrow(
            vec![
                ptr_of(Type::var(t)),
                mut_ptr_of(Type::var(t)),
                uint_ty.clone(),
            ],
            result_of(unit.clone(), unsafe_error_ty.clone()),
        ),
        ["unsafe"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.interop.c.raw.fill",
        vec![t],
        unsafe_arrow(
            vec![mut_ptr_of(Type::var(t)), Type::var(t), uint_ty],
            result_of(unit, unsafe_error_ty),
        ),
        ["unsafe"],
    )
}
