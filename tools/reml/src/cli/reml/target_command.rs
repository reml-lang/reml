//! Owns six target arguments and dispatches the five target operations.
mod arguments;
mod read;
mod write;
use super::fail;

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        action,
        value,
        workspace,
        output,
        canonical_target,
        output_path,
        target_json,
    } = arguments::parse(args);
    match action {
        "list" => read::list(&workspace, output),
        "show" => read::show(value, target_json, &workspace, output),
        "validate" => read::validate(value, &workspace, output),
        "scaffold" => write::scaffold(value, &workspace, &canonical_target, output_path),
        "sync" => write::sync(value, &workspace),
        _ => fail(format!("target.action.unknown: {action}")),
    }
    std::process::exit(0);
}
