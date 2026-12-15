//! Parses destination, template, dry-run, and output in the existing default, help, and rejection order.
use super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) struct Arguments {
    pub destination: Option<PathBuf>,
    pub template: String,
    pub dry_run: bool,
    pub output: &'static str,
}

pub(super) fn parse(args: &[String]) -> Arguments {
    let mut destination = None;
    let mut template = "minimal".to_string();
    let mut dry_run = false;
    let mut output = "human";
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--template" => {
                template =
                    take_value(args, &mut index, "--template").unwrap_or_else(|error| fail(error))
            }
            "--dry-run" => dry_run = true,
            "--output" => {
                let value =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                output = match value.as_str() {
                    "human" => "human",
                    "json" => "json",
                    _ => fail("new.output.unsupported".into()),
                };
            }
            "--help" | "-h" => {
                println!(
                    "usage: reml new PATH [--template minimal|lite] [--dry-run] [--output human|json]"
                );
                std::process::exit(0);
            }
            value if value.starts_with('-') => fail(format!("new.option.unknown: {value}")),
            value if destination.is_none() => destination = Some(PathBuf::from(value)),
            value => fail(format!("new.argument.unexpected: {value}")),
        }
        index += 1;
    }
    Arguments {
        destination,
        template,
        dry_run,
        output,
    }
}
