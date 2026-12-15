//! Own the original forwarded Vec then report String through every terminating route.
mod arguments;
mod reporting;
mod sarif;
use super::fail;
use super::subsystem::run as run_internal_tool;

pub(super) fn run(args: &[String]) -> ! {
    if args.is_empty() {
        fail("check.input.missing: source path is required".into());
    }
    let (mut forwarded, report) = arguments::parse(args);
    match report.as_deref() {
        None => run_internal_tool("REML_CLI_FRONTEND", "reml_frontend", &forwarded),
        Some("sarif") => reporting::sarif(&mut forwarded),
        Some(value) => fail(format!("check.report.unsupported: {value}")),
    }
}
