//! Parses the four architecture options and preserves the existing help and rejection order.
use super::super::{fail, take_value};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct Arguments {
    pub policy_path: PathBuf,
    pub root: PathBuf,
    pub output: &'static str,
    pub now: u64,
}

pub(super) fn parse(args: &[String]) -> Arguments {
    if args
        .iter()
        .any(|value| matches!(value.as_str(), "--help" | "-h"))
    {
        println!(
            "usage: reml architecture check --policy POLICY.json [--output human|json] [--now-epoch-seconds N] PROJECT_ROOT"
        );
        std::process::exit(0);
    }
    if args.first().map(String::as_str) != Some("check") {
        fail("cli.command.unknown: expected `reml architecture check`".into());
    }
    let mut policy_path = None;
    let mut output = "human";
    let mut now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut root = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--policy" => {
                policy_path = Some(
                    take_value(args, &mut index, "--policy").unwrap_or_else(|error| fail(error)),
                );
            }
            "--output" => {
                output = match take_value(args, &mut index, "--output")
                    .unwrap_or_else(|error| fail(error))
                    .as_str()
                {
                    "human" => "human",
                    "json" => "json",
                    value => fail(format!("architecture.output.invalid: {value}")),
                };
            }
            "--now-epoch-seconds" => {
                now = take_value(args, &mut index, "--now-epoch-seconds")
                    .unwrap_or_else(|error| fail(error))
                    .parse::<u64>()
                    .unwrap_or_else(|_| {
                        fail("architecture.time.invalid: expected unsigned epoch seconds".into())
                    });
            }
            option if option.starts_with('-') => {
                fail(format!("architecture.option.unknown: {option}"));
            }
            value if root.is_none() => root = Some(PathBuf::from(value)),
            value => fail(format!("architecture.input.unexpected: {value}")),
        }
        index += 1;
    }
    let policy_path = policy_path
        .map(PathBuf::from)
        .unwrap_or_else(|| fail("architecture.policy.missing: --policy is required".into()));
    let root =
        root.unwrap_or_else(|| fail("architecture.input.missing: project root is required".into()));
    Arguments {
        policy_path,
        root,
        output,
        now,
    }
}
