//! Dispatches language subcommands and prints usage.
mod migrate;
mod profile;
use super::fail;

pub(super) fn run(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("profile") => profile::run(&args[1..]),
        Some("migrate") => migrate::run(&args[1..]),
        Some("--help" | "-h") | None => println!(
            "usage: reml language profile [--compact]\n       reml language migrate [--report json] <source>"
        ),
        Some(command) => fail(format!("cli.language.command_unknown: {command}")),
    }
}
