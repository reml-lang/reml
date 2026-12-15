//! Handles first-argument help, report values, unknown options, and the single source argument in order. `None` means help.
use super::super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) fn parse(args: &[String]) -> Option<PathBuf> {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("usage: reml language migrate [--report json] <source>");
        return None;
    }
    let mut source_path = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--report" => {
                let report =
                    take_value(args, &mut index, "--report").unwrap_or_else(|error| fail(error));
                if report != "json" {
                    fail("cli.language.migrate.report_invalid: expected json".into());
                }
            }
            value if value.starts_with('-') => {
                fail(format!("cli.option.unknown: {value}"));
            }
            value if source_path.is_none() => source_path = Some(PathBuf::from(value)),
            _ => fail("cli.language.migrate.args_invalid".into()),
        }
        index += 1;
    }
    let source_path =
        source_path.unwrap_or_else(|| fail("cli.language.migrate.source_required".into()));
    Some(source_path)
}
