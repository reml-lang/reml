//! Registers value bindings for `std.system.config`.

use super::*;

pub(in super::super::super) fn apply_std_system_environment(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let path_ty = Type::app("Path", Vec::new());
    let env_error_ty = Type::app("EnvError", Vec::new());
    let result_of = |ok| Type::app("Result", vec![ok, env_error_ty.clone()]);
    for name in ["std.system.env.cache_dir", "std.system.env.config_dir"] {
        registry.register(
            name,
            Scheme::simple(Type::arrow(
                vec![str_ty.clone()],
                result_of(path_ty.clone()),
            ))
            .with_effects(["runtime"]),
        )?;
    }
    for name in ["std.system.env.current_dir", "std.system.env.current_exe"] {
        registry.register(
            name,
            Scheme::simple(Type::arrow(Vec::new(), result_of(path_ty.clone())))
                .with_effects(["runtime"]),
        )?;
    }
    registry.register(
        "std.system.env.get",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(Type::app("Option", vec![str_ty.clone()])),
        ))
        .with_effects(["runtime"]),
    )?;
    registry.register(
        "std.system.env.home_dir",
        Scheme::simple(Type::arrow(
            Vec::new(),
            result_of(Type::app("Option", vec![path_ty.clone()])),
        ))
        .with_effects(["runtime"]),
    )?;
    registry.register(
        "std.system.env.temp_dir",
        Scheme::simple(Type::arrow(Vec::new(), result_of(path_ty))).with_effects(["runtime"]),
    )?;
    let command_ty = Type::app("Command", Vec::new());
    registry.register_poly(
        "std.system.process.arg",
        Vec::new(),
        Type::arrow(vec![command_ty.clone(), str_ty.clone()], command_ty),
    )?;
    let command_ty = Type::app("Command", Vec::new());
    registry.register_poly(
        "std.system.process.args",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone(), Type::app("Iter", vec![str_ty.clone()])],
            command_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.system.process.command",
        Vec::new(),
        Type::arrow(vec![Type::app("Path", Vec::new())], command_ty.clone()),
    )?;
    registry.register_poly(
        "std.system.process.cwd",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone(), Type::app("Path", Vec::new())],
            command_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.system.process.env",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone(), str_ty.clone(), str_ty.clone()],
            command_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.system.process.stdio",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone(), Type::app("StdioOptions", Vec::new())],
            command_ty.clone(),
        ),
    )?;
    for (path, result) in [
        (
            "std.system.process.exit_code",
            Type::builtin(BuiltinType::UInt),
        ),
        (
            "std.system.process.exit_signal",
            Type::app("Signal", Vec::new()),
        ),
    ] {
        registry.register_poly(
            path,
            Vec::new(),
            Type::arrow(
                vec![Type::app("ExitStatus", Vec::new())],
                Type::app("Option", vec![result]),
            ),
        )?;
    }
    registry.register_poly_with_effects(
        "std.system.process.output",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone(), Type::app("OutputOptions", Vec::new())],
            Type::app(
                "Result",
                vec![
                    Type::app("ProcessOutput", Vec::new()),
                    Type::app("ProcessError", Vec::new()),
                ],
            ),
        ),
        ["process", "io.blocking"],
    )?;
    registry.register_poly_with_effects(
        "std.system.process.spawn",
        Vec::new(),
        Type::arrow(
            vec![command_ty.clone()],
            Type::app(
                "Result",
                vec![
                    Type::app("Child", Vec::new()),
                    Type::app("ProcessError", Vec::new()),
                ],
            ),
        ),
        ["process"],
    )?;
    registry.register_poly_with_effects(
        "std.system.process.terminate",
        Vec::new(),
        Type::arrow(
            vec![
                Type::app("Child", Vec::new()),
                Type::app("Duration", Vec::new()),
            ],
            Type::app(
                "Result",
                vec![
                    Type::app("ExitStatus", Vec::new()),
                    Type::app("ProcessError", Vec::new()),
                ],
            ),
        ),
        ["process"],
    )?;
    registry.register_poly_with_effects(
        "std.system.process.try_wait",
        Vec::new(),
        Type::arrow(
            vec![Type::app("Child", Vec::new())],
            Type::app(
                "Result",
                vec![
                    Type::app("Option", vec![Type::app("ExitStatus", Vec::new())]),
                    Type::app("ProcessError", Vec::new()),
                ],
            ),
        ),
        ["process"],
    )?;
    registry.register_poly_with_effects(
        "std.system.process.wait",
        Vec::new(),
        Type::arrow(
            vec![
                Type::app("Child", Vec::new()),
                Type::app("Option", vec![Type::app("Deadline", Vec::new())]),
            ],
            Type::app(
                "Result",
                vec![
                    Type::app("ExitStatus", Vec::new()),
                    Type::app("ProcessError", Vec::new()),
                ],
            ),
        ),
        ["process", "io.blocking"],
    )?;
    let success = registry.next_type_var();
    let failure = registry.next_type_var();
    let result = |ok, err| Type::app("Result", vec![ok, err]);
    let body = Type::arrow(
        vec![Type::app("Child", Vec::new())],
        result(Type::var(success), Type::var(failure)),
    );
    registry.register_poly_with_effects(
        "std.system.process.with_child",
        vec![success, failure],
        Type::arrow(
            vec![
                command_ty,
                Type::app("Duration", vec![]),
                Type::app("Duration", vec![]),
                body,
            ],
            result(
                Type::var(success),
                Type::app("ChildScopeError", vec![Type::var(failure)]),
            ),
        ),
        ["process", "io.blocking"],
    )?;
    let standard_stream_ty = Type::app("StandardStream", Vec::new());
    registry.register_poly_with_effects(
        "std.system.terminal.is_terminal",
        Vec::new(),
        Type::arrow(
            vec![standard_stream_ty.clone()],
            Type::builtin(BuiltinType::Bool),
        ),
        ["runtime"],
    )?;
    registry.register_poly_with_effects(
        "std.system.terminal.read_secret",
        Vec::new(),
        Type::arrow(
            vec![Type::builtin(BuiltinType::Str)],
            Type::app(
                "Result",
                vec![
                    Type::app("SecretText", Vec::new()),
                    Type::app("TerminalError", Vec::new()),
                ],
            ),
        ),
        ["io", "security"],
    )?;
    registry.register_poly_with_effects(
        "std.system.terminal.size",
        Vec::new(),
        Type::arrow(
            vec![standard_stream_ty],
            Type::app(
                "Result",
                vec![
                    Type::app("TerminalSize", Vec::new()),
                    Type::app("TerminalError", Vec::new()),
                ],
            ),
        ),
        ["runtime"],
    )
}

pub(in super::super::super) fn apply_std_system_config_profile(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    registry.register_poly(
        "std.system.config.compatibility_profile",
        Vec::new(),
        Type::arrow(
            vec![Type::builtin(BuiltinType::Str)],
            Type::app(
                "Result",
                vec![
                    Type::app("ConfigCompatibility", Vec::new()),
                    Type::app("Diagnostic", Vec::new()),
                ],
            ),
        ),
    )
}

pub(in super::super::super) fn apply_std_system_config_runtime(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let config_compat = Type::app("ConfigCompatibility", Vec::new());
    let config_format = Type::app("ConfigFormat", Vec::new());
    let diagnostic = Type::app("Diagnostic", Vec::new());
    let change_set = Type::app("ChangeSet", Vec::new());
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    registry.register_poly(
        "std.system.config.compatibility_profile_for_stage",
        Vec::new(),
        Type::arrow(
            vec![config_format.clone(), Type::app("Stage", Vec::new())],
            config_compat.clone(),
        ),
    )?;
    let canonical = "std.system.config.config_compatibility.default";
    let scheme = Scheme::simple(Type::arrow(Vec::new(), config_compat.clone()));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias(
        "std.system.config.ConfigCompatibility.default",
        canonical,
        scheme,
    )?;
    let canonical = "std.system.config.config_compatibility.stable";
    let scheme = Scheme::simple(Type::arrow(vec![config_format], config_compat.clone()));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias(
        "std.system.config.ConfigCompatibility.stable",
        canonical,
        scheme,
    )?;
    registry.register_poly(
        "std.system.config.resolve_compat",
        Vec::new(),
        Type::arrow(
            vec![Type::app("ResolveCompatOptions", Vec::new())],
            Type::app("ResolvedConfigCompatibility", Vec::new()),
        ),
    )?;
    registry.register_poly(
        "std.system.config.with_compat",
        Vec::new(),
        Type::arrow(
            vec![Type::app("RunConfig", Vec::new()), config_compat],
            Type::app("RunConfig", Vec::new()),
        ),
    )?;

    let load = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.system.config.load",
        vec![load],
        Type::arrow(
            vec![
                Type::app("Path", Vec::new()),
                Type::app("Schema", vec![Type::var(load)]),
            ],
            result_of(Type::var(load), diagnostic.clone()),
        ),
        ["io", "config"],
    )?;

    let stream_value = registry.next_type_var();
    let stream_reader = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.system.config.parse_yaml_stream",
        vec![stream_value, stream_reader],
        Type::arrow(
            vec![
                Type::app("BufferedReader", vec![Type::var(stream_reader)]),
                Type::app("Schema", vec![Type::var(stream_value)]),
            ],
            result_of(Type::var(stream_value), diagnostic.clone()),
        ),
        ["io", "io_blocking", "config"],
    )?;

    let validate = registry.next_type_var();
    registry.register_poly(
        "std.system.config.validate",
        vec![validate],
        Type::arrow(
            vec![
                Type::var(validate),
                Type::app("Schema", vec![Type::var(validate)]),
            ],
            result_of(unit.clone(), diagnostic.clone()),
        ),
    )?;

    let compare = registry.next_type_var();
    registry.register_poly(
        "std.system.config.compare",
        vec![compare],
        Type::arrow(
            vec![
                Type::var(compare),
                Type::var(compare),
                Type::app("Schema", vec![Type::var(compare)]),
            ],
            result_of(
                Type::app("ConfigComparison", vec![Type::var(compare)]),
                diagnostic.clone(),
            ),
        ),
    )?;

    let apply = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.system.config.apply_diff",
        vec![apply],
        Type::arrow(
            vec![
                Type::var(apply),
                Type::app("ConfigPatch", vec![Type::var(apply)]),
                Type::app("Schema", vec![Type::var(apply)]),
            ],
            result_of(Type::var(apply), diagnostic.clone()),
        ),
        ["config"],
    )?;

    let json = Type::app("Json", Vec::new());
    let text = Type::builtin(BuiltinType::Str);
    for (path, output) in [
        ("std.system.config.encode_patch", text.clone()),
        ("std.system.config.patch_changes", change_set),
    ] {
        let value = registry.next_type_var();
        let encoder = Type::arrow(
            vec![Type::var(value)],
            result_of(json.clone(), diagnostic.clone()),
        );
        registry.register_poly(
            path,
            vec![value],
            Type::arrow(
                vec![Type::app("ConfigPatch", vec![Type::var(value)]), encoder],
                result_of(output, diagnostic.clone()),
            ),
        )?;
    }
    let value = registry.next_type_var();
    let encoder = Type::arrow(
        vec![Type::var(value)],
        result_of(json.clone(), diagnostic.clone()),
    );
    let decoder = Type::arrow(vec![json], result_of(Type::var(value), diagnostic.clone()));
    registry.register_poly(
        "std.system.config.decode_patch",
        vec![value],
        Type::arrow(
            vec![
                text,
                Type::app("Schema", vec![Type::var(value)]),
                decoder,
                encoder,
            ],
            result_of(Type::app("ConfigPatch", vec![Type::var(value)]), diagnostic),
        ),
    )
}
