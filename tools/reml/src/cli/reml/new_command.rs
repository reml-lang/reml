//! Owns the request and preserves validation, optional creation, output, and exit order.
mod arguments;
mod output;
use super::fail;
use reml_execution::project::{create_project, validate_new_project, NewProjectRequest};

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        destination,
        template,
        dry_run,
        output,
    } = arguments::parse(args);
    let request = NewProjectRequest {
        destination: destination.unwrap_or_else(|| fail("new.path.missing".into())),
        template,
    };
    validate_new_project(&request).unwrap_or_else(|error| fail(error));
    if !dry_run {
        create_project(&request).unwrap_or_else(|error| fail(error));
    }
    output::emit(&request, dry_run, output);
    std::process::exit(0);
}
