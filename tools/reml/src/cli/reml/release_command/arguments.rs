//! Parses two release values in the existing order of help, action, clock initialization, options, and input validation.
use super::super::{fail, take_value};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct Arguments {
    pub input: PathBuf,
    pub now: u64,
    pub policy: Option<PathBuf>,
    pub artifact: Option<PathBuf>,
}

pub(super) fn parse(args: &[String]) -> Arguments {
    if args
        .iter()
        .any(|value| matches!(value.as_str(), "--help" | "-h"))
    {
        println!("usage: reml release verify REQUEST.json [--policy POLICY.json --artifact PATH] [--now-epoch-seconds N] [--output json]");
        println!("       reml release kpi REQUEST.json");
        println!("       reml release performance REQUEST.json [--fail-on-performance] [--ci-summary PATH]");
        std::process::exit(0);
    }
    if args.first().map(String::as_str) != Some("verify") {
        fail("cli.command.unknown: expected `reml release verify`".into());
    }
    let mut input = None;
    let mut policy = None;
    let mut artifact = None;
    let mut now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--now-epoch-seconds" => {
                now = take_value(args, &mut index, "--now-epoch-seconds")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| {
                        fail("promotion.time.invalid: expected unsigned epoch seconds".into())
                    });
            }
            "--output" => {
                let value =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                if value != "json" {
                    fail(format!("promotion.output.invalid: {value}"));
                }
            }
            "--policy" => {
                policy = Some(
                    take_value(args, &mut index, "--policy")
                        .unwrap_or_else(|error| fail(error))
                        .into(),
                );
            }
            "--artifact" => {
                artifact = Some(
                    take_value(args, &mut index, "--artifact")
                        .unwrap_or_else(|error| fail(error))
                        .into(),
                );
            }
            option if option.starts_with('-') => {
                fail(format!("promotion.option.unknown: {option}"));
            }
            value if input.is_none() => input = Some(PathBuf::from(value)),
            value => fail(format!("promotion.input.unexpected: {value}")),
        }
        index += 1;
    }
    let input =
        input.unwrap_or_else(|| fail("promotion.input.missing: request path is required".into()));
    Arguments {
        input,
        now,
        policy,
        artifact,
    }
}
