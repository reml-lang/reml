//! Registers the prelude value bindings for `Option` and `Result`.

use super::*;

pub(in super::super::super) fn apply_prelude_option_result_early(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    registry.register_poly_with_effects(
        "panic",
        Vec::new(),
        Type::arrow(vec![str_ty.clone()], Type::app("Never", Vec::new())),
        ["panic"],
    )?;

    registry.register_poly_with_effects(
        "assert",
        Vec::new(),
        Type::arrow(vec![bool_ty.clone()], unit.clone()),
        ["panic"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Option.is_some",
        vec![t],
        Type::arrow(vec![option_of(Type::var(t))], bool_ty.clone()),
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Option.is_none",
        vec![t],
        Type::arrow(vec![option_of(Type::var(t))], bool_ty),
    )?;

    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly(
        "Option.match",
        vec![t, u],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(vec![Type::var(t)], Type::var(u)),
                Type::arrow(Vec::new(), Type::var(u)),
            ],
            Type::var(u),
        ),
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Option.tap_some",
        vec![t],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(vec![Type::var(t)], unit),
            ],
            option_of(Type::var(t)),
        ),
    )?;

    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly_prelude_alias(
        "Option.and_then",
        "base.builtin.option.and_then",
        vec![t, u],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(vec![Type::var(t)], option_of(Type::var(u))),
            ],
            option_of(Type::var(u)),
        ),
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Option.unwrap_or",
        vec![t],
        Type::arrow(vec![option_of(Type::var(t)), Type::var(t)], Type::var(t)),
    )?;

    let t = registry.next_type_var();
    registry.register_poly_with_effects(
        "Option.expect",
        vec![t],
        Type::arrow(vec![option_of(Type::var(t)), str_ty.clone()], Type::var(t)),
        ["panic"],
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Option.unwrap_or_else",
        vec![t],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(Vec::new(), Type::var(t)),
            ],
            Type::var(t),
        ),
    )?;

    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly(
        "Option.map",
        vec![t, u],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(vec![Type::var(t)], Type::var(u)),
            ],
            option_of(Type::var(u)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Option.ok_or",
        vec![t, e],
        Type::arrow(
            vec![
                option_of(Type::var(t)),
                Type::arrow(Vec::new(), Type::var(e)),
            ],
            result_of(Type::var(t), Type::var(e)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.ok",
        vec![t, e],
        Type::arrow(vec![Type::var(t)], result_of(Type::var(t), Type::var(e))),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.err",
        vec![t, e],
        Type::arrow(vec![Type::var(e)], result_of(Type::var(t), Type::var(e))),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    let f = registry.next_type_var();
    registry.register_poly_prelude_alias(
        "Result.map_err",
        "base.builtin.result.map_error",
        vec![t, e, f],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(e)], Type::var(f)),
            ],
            result_of(Type::var(t), Type::var(f)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    let f = registry.next_type_var();
    registry.register_poly(
        "Result.or_else",
        vec![t, e, f],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(e)], result_of(Type::var(t), Type::var(f))),
            ],
            result_of(Type::var(t), Type::var(f)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.unwrap_or",
        vec![t, e],
        Type::arrow(
            vec![result_of(Type::var(t), Type::var(e)), Type::var(t)],
            Type::var(t),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly_with_effects(
        "Result.expect",
        vec![t, e],
        Type::arrow(
            vec![result_of(Type::var(t), Type::var(e)), str_ty],
            Type::var(t),
        ),
        ["panic"],
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.to_option",
        vec![t, e],
        Type::arrow(
            vec![result_of(Type::var(t), Type::var(e))],
            option_of(Type::var(t)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.from_option",
        vec![t, e],
        Type::arrow(
            vec![option_of(Type::var(t)), Type::var(e)],
            result_of(Type::var(t), Type::var(e)),
        ),
    )
}

pub(in super::super::super) fn apply_prelude_result_late(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.is_ok",
        vec![t, e],
        Type::arrow(vec![result_of(Type::var(t), Type::var(e))], bool_ty.clone()),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.is_err",
        vec![t, e],
        Type::arrow(vec![result_of(Type::var(t), Type::var(e))], bool_ty),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.unwrap_or_else",
        vec![t, e],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(e)], Type::var(t)),
            ],
            Type::var(t),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly(
        "Result.match",
        vec![t, e, u],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(t)], Type::var(u)),
                Type::arrow(vec![Type::var(e)], Type::var(u)),
            ],
            Type::var(u),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.tap_ok",
        vec![t, e],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(t)], unit.clone()),
            ],
            result_of(Type::var(t), Type::var(e)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    registry.register_poly(
        "Result.tap_err",
        vec![t, e],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(e)], unit),
            ],
            result_of(Type::var(t), Type::var(e)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly(
        "Result.map",
        vec![t, e, u],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(t)], Type::var(u)),
            ],
            result_of(Type::var(u), Type::var(e)),
        ),
    )?;

    let t = registry.next_type_var();
    let e = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly_prelude_alias(
        "Result.and_then",
        "base.builtin.result.and_then",
        vec![t, e, u],
        Type::arrow(
            vec![
                result_of(Type::var(t), Type::var(e)),
                Type::arrow(vec![Type::var(t)], result_of(Type::var(u), Type::var(e))),
            ],
            result_of(Type::var(u), Type::var(e)),
        ),
    )
}

pub(in super::super::super) fn apply_prelude_parse_int(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    registry.register(
        "parse_int",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            Type::app("Result", vec![Type::builtin(BuiltinType::Int), str_ty]),
        )),
    )
}

/// Registers `embedded_dsl` and the `EmbeddedMode` values.
pub(in super::super::super) fn apply_prelude_embedded_dsl(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let mode = Type::app("EmbeddedMode", Vec::new());
    for name in ["ParallelSafe", "SequentialOnly", "Exclusive"] {
        registry.register_poly(&format!("EmbeddedMode::{name}"), Vec::new(), mode.clone())?;
    }
    let str_ty = Type::builtin(BuiltinType::Str);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let output = registry.next_type_var();
    registry.register_poly(
        "embedded_dsl",
        vec![output],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                str_ty,
                parser_of(Type::var(output)),
                mode,
            ],
            parser_of(Type::app("EmbeddedNode", vec![Type::var(output)])),
        ),
    )
}
