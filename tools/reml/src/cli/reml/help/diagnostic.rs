//! Preserves the order of inline cleanup, diagnostics, usage, and exit status 2.
use super::super::cleanup_inline_temporary;
use super::usage;

pub(in super::super) fn fail(message: String) -> ! {
    cleanup_inline_temporary();
    eprintln!("{message}");
    usage();
    std::process::exit(2);
}
