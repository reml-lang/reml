//! Tests system route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn system_signal_profile_resolves_six_versioned_symbols_and_unique_release() {
    for (path, symbol) in [
        (
            "profile.system.signal.cancellation",
            "reml_profile_system_signal_cancellation_v1",
        ),
        (
            "profile.system.signal.close",
            "reml_profile_system_signal_close_v1",
        ),
        (
            "profile.system.signal.receive",
            "reml_profile_system_signal_receive_v1",
        ),
        (
            "profile.system.signal.restore",
            "reml_profile_system_signal_restore_v1",
        ),
        (
            "profile.system.signal.subscribe",
            "reml_profile_system_signal_subscribe_v1",
        ),
        (
            "profile.system.signal.termination",
            "reml_profile_system_signal_termination_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for ty in [
        "profile.system.SignalSubscription",
        "Result<SignalSubscription, SignalError>",
    ] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert_eq!(lifecycle.clone_strategy, "forbidden");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_profile_system_value_release_v1")
        );
    }
}

#[test]
fn retired_cli_and_environment_routes_are_absent() {
    for path in [
        "std.system.flags.builder",
        "std.system.flags.parse",
        "std.system.flags.get_flag",
        "std.system.flags.get_arg",
        "std.system.flags.cli_builder.flag",
        "std.system.flags.cli_builder.arg",
        "std.system.flags.cli_builder.build",
        "std.system.flags.cli_builder.command",
        "std.system.environment.get",
    ] {
        assert!(
            resolve(StdApiId::from_canonical_path(path)).is_none(),
            "{path}"
        );
        assert!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)).is_none(),
            "{path}"
        );
    }
}

#[test]
fn canonical_cli_environment_and_process_direct_routes_resolve_v3_symbols() {
    for (path, symbol) in [
        ("std.cli.flag", "reml_std_cli_flag"),
        ("std.cli.command", "reml_std_cli_command"),
        ("std.cli.option", "reml_std_cli_option"),
        ("std.cli.parse", "reml_std_cli_parse"),
        ("std.cli.positional", "reml_std_cli_positional"),
        ("std.cli.render_help", "reml_std_cli_render_help"),
        ("std.cli.subcommand", "reml_std_cli_subcommand"),
        ("std.os.env.cache_dir", "reml_std_system_env_cache_dir"),
        ("std.os.env.config_dir", "reml_std_system_env_config_dir"),
        ("std.os.env.current_dir", "reml_std_system_env_current_dir"),
        ("std.os.env.current_exe", "reml_std_system_env_current_exe"),
        ("std.os.env.get", "reml_std_system_env_get"),
        ("std.os.env.home_dir", "reml_std_system_env_home_dir"),
        ("std.os.env.temp_dir", "reml_std_system_env_temp_dir"),
        ("std.os.process.arg", "reml_std_system_process_arg"),
        ("std.os.process.args", "reml_std_system_process_args"),
        ("std.os.process.command", "reml_std_system_process_command"),
        ("std.os.process.cwd", "reml_std_system_process_cwd"),
        ("std.os.process.env", "reml_std_system_process_env"),
        ("std.os.process.output", "reml_std_system_process_output_v2"),
        ("std.os.process.detach", "reml_std_system_process_detach_v1"),
        ("std.os.process.kill", "reml_std_system_process_kill_v1"),
        ("std.os.process.spawn", "reml_std_system_process_spawn_v2"),
        (
            "std.os.process.spawn_piped",
            "reml_std_system_process_spawn_piped_v1",
        ),
        (
            "std.os.process.wait_output",
            "reml_std_system_process_wait_output_v1",
        ),
        ("std.os.process.stdio", "reml_std_system_process_stdio"),
        (
            "std.os.process.terminate",
            "reml_std_system_process_terminate_v3",
        ),
        (
            "std.os.process.try_wait",
            "reml_std_system_process_try_wait_v3",
        ),
        ("std.os.process.wait", "reml_std_system_process_wait_v3"),
        (
            "std.os.process.exit_code",
            "reml_std_system_process_exit_code_v1",
        ),
        (
            "std.os.process.exit_signal",
            "reml_std_system_process_exit_signal_v1",
        ),
        (
            "std.os.process.with_child",
            "reml_std_system_process_with_child_v1",
        ),
        (
            "std.os.terminal.is_terminal",
            "reml_std_system_terminal_is_terminal",
        ),
        (
            "std.os.terminal.read_secret",
            "reml_std_system_terminal_read_secret",
        ),
        ("std.os.terminal.size", "reml_std_system_terminal_size"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    assert_ne!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.cli.parse")),
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.flags.parse"))
    );
    assert_ne!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.os.env.get")),
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.environment.get"))
    );
}

#[test]
fn cli_direct_routes_resolve_from_generated_projection() {
    let routes = generated_v3_cli::ROUTES
        .iter()
        .filter(|route| route.canonical_path.starts_with("std.cli."))
        .collect::<Vec<_>>();
    assert_eq!(routes.len(), 10);
    for route in routes {
        assert_eq!(route.route, "direct_native", "{}", route.canonical_path);
        assert!(route.abi_key.is_some(), "{}", route.canonical_path);
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
}
