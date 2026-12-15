//! Registers compatibility value bindings for `std.data.json`.

use super::*;

pub(in super::super::super) fn apply_std_data_json(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let json_ty = Type::app("Json", Vec::new());
    let list_of = |ty| Type::app("List", vec![ty]);
    let map_of = |key, value| Type::app("Map", vec![key, value]);
    let option_of = |ty| Type::app("Option", vec![ty]);

    registry.register_poly(
        "std.encode.json.null",
        Vec::new(),
        Type::arrow(Vec::new(), json_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.json.string",
        Vec::new(),
        Type::arrow(vec![str_ty.clone()], json_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.json.bool",
        Vec::new(),
        Type::arrow(vec![bool_ty], json_ty.clone()),
    )?;

    let number = registry.next_type_var();
    let number_ty = Type::var(number);
    let mut number_scheme = Scheme::simple(Type::arrow(vec![number_ty.clone()], json_ty.clone()))
        .with_constraint("Numeric", number_ty);
    number_scheme.quantifiers = vec![number];
    registry.register("std.encode.json.number", number_scheme)?;
    registry.register_poly(
        "std.encode.json.array",
        Vec::new(),
        Type::arrow(vec![list_of(json_ty.clone())], json_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.json.object",
        Vec::new(),
        Type::arrow(
            vec![map_of(str_ty.clone(), json_ty.clone())],
            json_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.encode.json.stringify",
        Vec::new(),
        Type::arrow(vec![option_of(json_ty)], str_ty),
    )
}
