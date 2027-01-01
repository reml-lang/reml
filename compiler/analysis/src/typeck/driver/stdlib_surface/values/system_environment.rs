//! Registers value bindings for `argv`, `std.system.env`, `std.system.process`, and `std.system.terminal`.

use super::*;

pub(in super::super::super) fn apply_std_system_environment(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    registry.register(
        "argv",
        Scheme::simple(Type::arrow(
            Vec::new(),
            Type::app("List", vec![str_ty.clone()]),
        ))
        .with_effects(["process"]),
    )?;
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
