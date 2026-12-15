//! Own common options and the validated surface through borrowed display and reporting.
mod arguments;
mod render;
use super::{canonical_cli_surface, finish_management_command};

pub(super) fn run(args: &[String]) {
    let Some(common) = arguments::parse(args) else {
        return;
    };
    let surface = canonical_cli_surface();
    surface.validate().unwrap_or_else(|code| {
        eprintln!("{code}: canonical CLI surface is invalid");
        std::process::exit(1);
    });
    render::print(&surface, common.output);
    finish_management_command("commands.inspect", &common, surface.commands.len());
}
