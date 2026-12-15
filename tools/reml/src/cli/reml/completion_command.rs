//! Own surface, borrowed command Vec and words in their original order.
mod arguments;
mod render;
mod selection;
use super::canonical_cli_surface;

pub(super) fn run(args: &[String]) {
    let Some(shell) = arguments::parse(args) else {
        return;
    };
    let surface = canonical_cli_surface();
    let commands = selection::active_commands(&surface);
    let words = commands.join(" ");
    match shell {
        "bash" | "zsh" => render::words(shell, &words),
        "fish" => render::fish(commands),
        _ => unreachable!(),
    }
}
