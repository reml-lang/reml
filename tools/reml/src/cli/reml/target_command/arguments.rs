//! Parses six target values, borrows the action, and preserves help, option, and current directory initialization order.
use super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) struct Arguments<'a> {
    pub action: &'a str,
    pub value: Option<String>,
    pub workspace: PathBuf,
    pub output: &'static str,
    pub canonical_target: String,
    pub output_path: Option<PathBuf>,
    pub target_json: Option<String>,
}

pub(super) fn parse(args: &[String]) -> Arguments<'_> {
    let Some(action) = args.first().map(String::as_str) else {
        fail("target.action.missing".into());
    };
    if matches!(action, "--help" | "-h") {
        println!("usage: reml target list|show|scaffold|validate|sync [OPTIONS]");
        std::process::exit(0);
    }
    let mut value = None;
    let mut workspace = std::env::current_dir().unwrap_or_else(|error| fail(error.to_string()));
    let mut output = "human";
    let mut canonical_target = "native".to_string();
    let mut output_path = None;
    let mut target_json = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--workspace" => {
                workspace = PathBuf::from(
                    take_value(args, &mut index, "--workspace").unwrap_or_else(|error| fail(error)),
                )
            }
            "--output" => {
                let selected =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                output = match selected.as_str() {
                    "human" => "human",
                    "json" => "json",
                    _ => fail("target.output.unsupported".into()),
                };
            }
            "--canonical-target" => {
                canonical_target = take_value(args, &mut index, "--canonical-target")
                    .unwrap_or_else(|error| fail(error))
            }
            "--target-json" if action == "show" => {
                target_json = Some(
                    take_value(args, &mut index, "--target-json")
                        .unwrap_or_else(|error| fail(error)),
                );
            }
            "--output-path" => {
                output_path = Some(PathBuf::from(
                    take_value(args, &mut index, "--output-path")
                        .unwrap_or_else(|error| fail(error)),
                ))
            }
            "--help" | "-h" => {
                println!("usage: reml target {action} [TARGET|PATH] [--workspace PATH] [--output human|json]");
                if action == "show" {
                    println!("       reml target show --target-json PATH [--output human|json]");
                }
                std::process::exit(0);
            }
            option if option.starts_with('-') => fail(format!("target.option.unknown: {option}")),
            item if value.is_none() => value = Some(item.to_string()),
            item => fail(format!("target.argument.unexpected: {item}")),
        }
        index += 1;
    }
    Arguments {
        action,
        value,
        workspace,
        output,
        canonical_target,
        output_path,
        target_json,
    }
}
