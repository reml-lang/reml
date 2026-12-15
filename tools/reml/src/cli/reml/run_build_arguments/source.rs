//! Source input arguments and defaults.

use super::super::{fail, take_value};
use std::path::PathBuf;

#[derive(Default)]
pub(in super::super) struct SourceArguments {
    pub(in super::super) source: Option<PathBuf>,
    pub(in super::super) inline_source: Option<String>,
    pub(in super::super) program_args: Vec<String>,
    pub(in super::super) frontend_arguments: Vec<String>,
}

pub(super) fn parse(
    options: &mut SourceArguments,
    args: &[String],
    index: &mut usize,
    build_only: bool,
) {
    match args[*index].as_str() {
        "-c" | "--code" => {
            if build_only {
                fail("reml build does not accept -c/--code".into());
            }
            if options.inline_source.is_some() {
                fail("-c/--code may be specified only once".into());
            }
            let option = args[*index].clone();
            options.inline_source =
                Some(take_value(args, index, &option).unwrap_or_else(|error| fail(error)));
        }
        "--config-format" | "--config-compat" | "--config-override" | "--effect-stage" => {
            let option = args[*index].clone();
            let value = take_value(args, index, &option).unwrap_or_else(|error| fail(error));
            options.frontend_arguments.extend([option, value]);
        }
        _ => unreachable!("run/build option routing"),
    }
}
