//! Translate each list option in order; describe forwards the complete original arguments.
use super::super::{fail, take_value};

pub(super) fn list(args: &[String]) -> Vec<String> {
    let mut forwarded = vec!["list".to_string()];
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let value =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                let format = match value.as_str() {
                    "human" => "markdown",
                    "json" => "json",
                    _ => fail("capability list supports --output human|json".into()),
                };
                forwarded.extend(["--format".into(), format.into()]);
            }
            "--help" | "-h" => forwarded.push("--help".into()),
            value => fail(format!("unknown capability list option: {value}")),
        }
        index += 1;
    }
    forwarded
}

pub(super) fn describe(args: &[String]) -> Vec<String> {
    if args.get(1).is_none() {
        fail("capability describe requires an ID".into());
    }
    let mut forwarded = vec!["--capability".into()];
    forwarded.extend_from_slice(args);
    forwarded
}
