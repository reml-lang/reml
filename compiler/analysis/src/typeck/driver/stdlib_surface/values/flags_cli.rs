//! Registers value bindings for the typed CLI.

use super::*;

pub(in super::super::super) fn apply_std_system_cli(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let cli_error_ty = Type::app("CliError", Vec::new());
    // ExitCode and ValueDecoder are source aliases. The frontend expands them at registration
    // and unifies them as the underlying Int or function type.
    let exit_code_ty = Type::builtin(BuiltinType::Int);
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());

    registry.register(
        "argv",
        Scheme::simple(Type::arrow(Vec::new(), list_of(str_ty.clone()))).with_effects(["runtime"]),
    )?;

    registry.register_poly(
        "std.system.cli.flag",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), str_ty.clone()],
            Type::app("ArgDecoder", vec![bool_ty.clone()]),
        ),
    )?;
    let command_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.command",
        vec![command_value],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                Type::app("ArgDecoder", vec![Type::var(command_value)]),
            ],
            Type::app("CliCommand", vec![Type::var(command_value)]),
        ),
    )?;
    let parse_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.parse",
        vec![parse_value],
        Type::arrow(
            vec![
                Type::app("CliCommand", vec![Type::var(parse_value)]),
                list_of(str_ty.clone()),
            ],
            result_of(Type::var(parse_value), cli_error_ty.clone()),
        ),
    )?;
    let option_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.option",
        vec![option_value],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                Type::arrow(
                    vec![str_ty.clone()],
                    result_of(Type::var(option_value), cli_error_ty.clone()),
                ),
            ],
            Type::app("ArgDecoder", vec![option_of(Type::var(option_value))]),
        ),
    )?;
    let positional_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.positional",
        vec![positional_value],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                Type::arrow(
                    vec![str_ty.clone()],
                    result_of(Type::var(positional_value), cli_error_ty.clone()),
                ),
            ],
            Type::app("ArgDecoder", vec![Type::var(positional_value)]),
        ),
    )?;
    let subcommand_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.subcommand",
        vec![subcommand_value],
        Type::arrow(
            vec![
                str_ty.clone(),
                Type::app("CliCommand", vec![Type::var(subcommand_value)]),
            ],
            Type::app("ArgDecoder", vec![Type::var(subcommand_value)]),
        ),
    )?;
    let render_value = registry.next_type_var();
    registry.register_poly(
        "std.system.cli.render_help",
        vec![render_value],
        Type::arrow(
            vec![
                Type::app("CliCommand", vec![Type::var(render_value)]),
                Type::builtin(BuiltinType::UInt),
            ],
            str_ty.clone(),
        ),
    )?;
    let dispatch_value = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.system.cli.dispatch",
        vec![dispatch_value],
        Type::arrow(
            vec![
                Type::app("CliCommand", vec![Type::var(dispatch_value)]),
                Type::arrow(
                    vec![Type::var(dispatch_value)],
                    result_of(exit_code_ty.clone(), diagnostic_ty),
                ),
            ],
            exit_code_ty,
        ),
        ["process"],
    )
}
