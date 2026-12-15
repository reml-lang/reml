//! Keep owned common options through display and ordered reporting.
mod arguments;
mod render;
mod unicode;
use super::finish_management_command;

pub(super) fn run(args: &[String]) {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("使用法\n  reml version [--output human|json|ndjson|lsp]\n  reml version --unicode [--engine mir|aot|llvm_jit] [--target native|wasm32-unknown-unknown|wasm32-wasip2] [--project PATH] [--output human|json|ndjson|lsp]");
        return;
    }
    let (common, selection) = arguments::parse(args);
    let version = env!("CARGO_PKG_VERSION");
    let unicode = selection.map(|selection| {
        unicode::report(selection).unwrap_or_else(|error| super::command_failed(error))
    });
    render::print(version, common.output, unicode.as_ref());
    finish_management_command("version", &common, 1);
}
