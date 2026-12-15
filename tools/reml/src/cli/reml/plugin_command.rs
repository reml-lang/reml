//! Preserve the original command decision and owned forwarding Vec through process exit.
use super::{print_command_help, subsystem::run as run_internal_tool};

pub(super) fn run(args: &[String]) -> ! {
    let Some(subcommand) = args.first().map(String::as_str) else {
        eprintln!("cli.command.usage_invalid: plugin requires install|verify|dry-run");
        std::process::exit(2);
    };
    let help_shown = match (subcommand, args.get(1).map(String::as_str)) {
        ("--help" | "-h", _) => print_command_help("plugin"),
        (command, Some("--help" | "-h")) => print_command_help(&format!("plugin {command}")),
        _ => false,
    };
    if help_shown {
        std::process::exit(0);
    }
    match subcommand {
        "install" | "verify" | "dry-run" => {
            let mut forwarded = vec!["plugin".into()];
            forwarded.extend_from_slice(args);
            run_internal_tool("REML_CLI_FRONTEND", "reml_frontend", &forwarded)
        }
        "status" | "revoke" => {
            eprintln!("cli.command.unavailable: reml plugin {subcommand} is planned");
            std::process::exit(1);
        }
        _ => {
            eprintln!("cli.command.unknown: reml plugin {subcommand}");
            std::process::exit(2);
        }
    }
}
