//! Preserve the original command decision and owned forwarding Vec through process exit.
use super::subsystem::run as run_internal_tool;

pub(super) fn run(args: &[String]) -> ! {
    if args
        .iter()
        .any(|value| matches!(value.as_str(), "--help" | "-h"))
    {
        println!("usage: reml lsp --stdio");
        std::process::exit(0);
    }
    if args != ["--stdio"] {
        eprintln!("lsp.transport.invalid: version 1 requires exactly `reml lsp --stdio`");
        std::process::exit(2);
    }
    run_internal_tool(
        "REML_CLI_FRONTEND",
        "reml_frontend",
        &["--lsp".into(), "--stdio".into()],
    )
}
