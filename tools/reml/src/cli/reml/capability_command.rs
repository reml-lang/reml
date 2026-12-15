//! Select the original capability subsystem, owning each Vec through process exit.
mod arguments;
use super::subsystem::run as run_internal_tool;

pub(super) fn run(args: &[String]) -> ! {
    let Some(subcommand) = args.first().map(String::as_str) else {
        eprintln!("cli.command.usage_invalid: capability requires list|describe");
        std::process::exit(2);
    };
    match subcommand {
        "list" => {
            let forwarded = arguments::list(args);
            run_internal_tool("REML_CLI_CAPABILITY", "reml_capability", &forwarded)
        }
        "describe" => {
            let forwarded = arguments::describe(args);
            run_internal_tool("REML_CLI_FRONTEND", "reml_frontend", &forwarded)
        }
        _ => {
            eprintln!("cli.command.unknown: reml capability {subcommand}");
            std::process::exit(2);
        }
    }
}
