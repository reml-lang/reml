//! Formats the borrowed new-project request with the existing human-readable or JSON output.
use reml_execution::project::NewProjectRequest;

pub(super) fn emit(request: &NewProjectRequest, dry_run: bool, output: &str) {
    if output == "json" {
        println!(
            "{}",
            serde_json::json!({"schema":"reml.project-change/1","command":"new","path":request.destination,"template":request.template,"applied":!dry_run})
        );
    } else if dry_run {
        println!(
            "would create {} from template {}",
            request.destination.display(),
            request.template
        );
    } else {
        println!("created {}", request.destination.display());
    }
}
