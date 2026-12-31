//! Updates mode arguments only.
use super::super::super::{fail, take_value};
use super::ModeArguments;
pub(super) fn parse(parsed: &mut ModeArguments, args: &[String], index: &mut usize) {
    let ModeArguments {
        report,
        list,
        compat_main,
        ..
    } = parsed;
    match args[*index].as_str() {
        "--list" => *list = true,
        "--report" => {
            *report = take_value(args, index, "--report").unwrap_or_else(|error| fail(error))
        }
        "--compat-main" => *compat_main = true,
        "--runtime" => {
            let runtime = take_value(args, index, "--runtime").unwrap_or_else(|error| fail(error));
            if runtime != "smoke" {
                fail(format!("test.runtime.unavailable: {runtime}"));
            }
            *compat_main = true;
        }
        _ => unreachable!("coordinator selects the argument owner"),
    }
}
