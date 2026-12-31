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
        ("std.system.cli.flag", "reml_std_system_cli_flag"),
        ("std.system.cli.command", "reml_std_system_cli_command"),
        ("std.system.cli.dispatch", "reml_std_system_cli_dispatch"),
        ("std.system.cli.option", "reml_std_system_cli_option"),
        ("std.system.cli.parse", "reml_std_system_cli_parse"),
        (
            "std.system.cli.positional",
            "reml_std_system_cli_positional",
        ),
        (
            "std.system.cli.render_help",
            "reml_std_system_cli_render_help",
        ),
        (
            "std.system.cli.subcommand",
            "reml_std_system_cli_subcommand",
        ),
        ("std.system.env.cache_dir", "reml_std_system_env_cache_dir"),
        (
            "std.system.env.config_dir",
            "reml_std_system_env_config_dir",
        ),
        (
            "std.system.env.current_dir",
            "reml_std_system_env_current_dir",
        ),
        (
            "std.system.env.current_exe",
            "reml_std_system_env_current_exe",
        ),
        ("std.system.env.get", "reml_std_system_env_get"),
        ("std.system.env.home_dir", "reml_std_system_env_home_dir"),
        ("std.system.env.temp_dir", "reml_std_system_env_temp_dir"),
        ("std.system.process.arg", "reml_std_system_process_arg"),
        ("std.system.process.args", "reml_std_system_process_args"),
        (
            "std.system.process.command",
            "reml_std_system_process_command",
        ),
        ("std.system.process.cwd", "reml_std_system_process_cwd"),
        ("std.system.process.env", "reml_std_system_process_env"),
        (
            "std.system.process.output",
            "reml_std_system_process_output_v2",
        ),
        ("std.system.process.spawn", "reml_std_system_process_spawn"),
        ("std.system.process.stdio", "reml_std_system_process_stdio"),
        (
            "std.system.process.terminate",
            "reml_std_system_process_terminate_v3",
        ),
        (
            "std.system.process.try_wait",
            "reml_std_system_process_try_wait_v3",
        ),
        ("std.system.process.wait", "reml_std_system_process_wait_v3"),
        (
            "std.system.process.exit_code",
            "reml_std_system_process_exit_code_v1",
        ),
        (
            "std.system.process.exit_signal",
            "reml_std_system_process_exit_signal_v1",
        ),
        (
            "std.system.process.with_child",
            "reml_std_system_process_with_child_v1",
        ),
        (
            "std.system.terminal.is_terminal",
            "reml_std_system_terminal_is_terminal",
        ),
        (
            "std.system.terminal.read_secret",
            "reml_std_system_terminal_read_secret",
        ),
        ("std.system.terminal.size", "reml_std_system_terminal_size"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    assert_ne!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.cli.parse")),
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.flags.parse"))
    );
    assert_ne!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.env.get")),
        resolve_direct_symbol(StdApiId::from_canonical_path("std.system.environment.get"))
    );
}

#[test]
fn eleven_system_cli_direct_routes_resolve_from_generated_projection() {
    let routes = generated_v3_system::ROUTES
        .iter()
        .filter(|route| route.canonical_path.starts_with("std.system.cli."))
        .collect::<Vec<_>>();
    assert_eq!(routes.len(), 11);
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
