//! Preserve the root command routes and help precedence.
use super::{
    add_command, print_command_help, root_help, run_add_command, run_architecture_command,
    run_cache_command, run_capability_command, run_check_command, run_commands_command,
    run_completion_command, run_engine_command, run_format_command, run_language_command,
    run_lsp_command, run_measure_command, run_new_command, run_plugin_command, run_publish_command,
    run_registry_command, run_release_command, run_target_command, run_test_command,
    run_toolchain_command, run_version_command,
};

pub(super) fn handled(args: &[String]) -> bool {
    root_requests(args) || development_tools(args) || project_tools(args) || inspection(args)
}

fn root_requests(args: &[String]) -> bool {
    if args.is_empty()
        || matches!(
            args.first().map(String::as_str),
            Some("--help" | "-h" | "help")
        )
    {
        print!("{}", root_help());
        return true;
    }
    if matches!(
        args.first().map(String::as_str),
        Some("--version" | "-V" | "version")
    ) {
        run_version_command(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("commands") {
        run_commands_command(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("completion") {
        run_completion_command(&args[1..]);
        return true;
    }
    false
}

fn development_tools(args: &[String]) -> bool {
    if args.first().map(String::as_str) == Some("debug") {
        match &args[1..] {
            [option] if option == "--dap" => crate::mir_dap::run_stdio(),
            [] => println!("使用法 reml debug --dap"),
            [option] if matches!(option.as_str(), "--help" | "-h") => {
                println!("使用法 reml debug --dap")
            }
            _ => super::fail("使用法 reml debug --dap".into()),
        }
        return true;
    }
    if args.first().map(String::as_str) == Some("profile") {
        super::profile_command::run(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("plugin") {
        run_plugin_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("capability") {
        run_capability_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("fmt") {
        run_format_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("lsp") {
        run_lsp_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("check") {
        run_check_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("schedule") {
        super::schedule_command::run(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("language") {
        run_language_command(&args[1..]);
        return true;
    }
    false
}

fn project_tools(args: &[String]) -> bool {
    if args.first().map(String::as_str) == Some("export-c") {
        super::export_c_command::run(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("architecture") {
        run_architecture_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("measure") {
        run_measure_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("release") {
        run_release_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("test") {
        run_test_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("new") {
        run_new_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("add") {
        run_add_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("update") {
        add_command::run(&args[1..], "update");
    }
    if args.first().map(String::as_str) == Some("target") {
        run_target_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("toolchain") {
        run_toolchain_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("registry") {
        run_registry_command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("publish") {
        run_publish_command(&args[1..]);
    }
    false
}

fn inspection(args: &[String]) -> bool {
    if args
        .get(1)
        .is_some_and(|value| matches!(value.as_str(), "--help" | "-h"))
        && print_command_help(&args[0])
    {
        return true;
    }
    if args.first().map(String::as_str) == Some("engine") {
        run_engine_command(&args[1..]);
        return true;
    }
    if args.first().map(String::as_str) == Some("cache") {
        run_cache_command(&args[1..]);
        return true;
    }
    false
}
