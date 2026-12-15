//! Shared common-option parsing and ordered reporting boundaries.
mod arguments;
mod reporting;
use super::CliGlobalOptions;

pub(super) fn parse_common_option(
    args: &[String],
    index: &mut usize,
    options: &mut CliGlobalOptions,
) -> bool {
    arguments::parse_common_option(args, index, options)
}

pub(super) fn finish(command_id: &str, options: &CliGlobalOptions, item_count: usize) {
    reporting::finish(command_id, options, item_count)
}
