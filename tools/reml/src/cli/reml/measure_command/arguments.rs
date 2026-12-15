//! Preserves help precedence and the separators between control, run, and program arguments.
use super::super::fail;
use super::control;

pub(super) struct Arguments<'a> {
    pub control: control::Controls,
    pub run_args: &'a [String],
}

pub(super) fn parse(args: &[String]) -> Arguments<'_> {
    if args
        .iter()
        .any(|value| matches!(value.as_str(), "--help" | "-h"))
    {
        println!(
            "usage: reml measure --scenario NAME [--warmup N] [--samples N] [--expect-exit N] [--expect-stdout-sha256 HEX] [--report PATH] -- RUN_OPTIONS SOURCE [-- PROGRAM_ARGS]"
        );
        std::process::exit(0);
    }
    let separator = args
        .iter()
        .position(|value| value == "--")
        .unwrap_or_else(|| {
            fail("measurement.run_options_missing: separate run options with `--`".into())
        });
    let control = &args[..separator];
    let run_args = &args[separator + 1..];
    if run_args.is_empty() {
        fail("measurement.run_options_missing: run options and source are required".into());
    }
    if run_args
        .iter()
        .any(|value| matches!(value.as_str(), "--outcome" | "--outcome-contract-version"))
    {
        fail("measurement.run_options_conflict: outcome options are managed by measure".into());
    }
    Arguments {
        control: control::parse(control),
        run_args,
    }
}
