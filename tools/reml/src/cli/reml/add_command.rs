//! Owns the package, start state, request, and resolution. Resolves, optionally applies, displays, then exits.
mod arguments;
mod output;
use super::{command_failed, fail, registry_audit};
use reml_execution::project::{
    apply_dependency_change, discover_project_root, plan_dependency_change, AddDependencyRequest,
    DependencyAction,
};
use std::time::Instant;

pub(super) fn run(args: &[String], command: &str) -> ! {
    if command == "add" && args.first().is_some_and(|argument| argument == "--suggest") {
        super::discovery_command::run(&args[1..], true);
    }
    let arguments::Arguments {
        dependency:
            arguments::DependencyOptions {
                package_spec,
                project,
                offline_index,
            },
        dry_run,
        replace,
        output,
        audit_log,
        timings,
        expected_lock_sha256,
        policy,
    } = arguments::parse(args, command);
    let package_spec = package_spec.unwrap_or_else(|| fail(format!("{command}.package.missing")));
    let default_requirement = if command == "update" { "" } else { "*" };
    let (package, requirement) = package_spec
        .rsplit_once('@')
        .filter(|(package, requirement)| !package.is_empty() && !requirement.is_empty())
        .map(|(package, requirement)| (package.to_string(), requirement.to_string()))
        .unwrap_or_else(|| (package_spec, default_requirement.into()));
    let start = project
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|error| fail(error.to_string())));
    let project_root = discover_project_root(&start).unwrap_or_else(|error| command_failed(error));
    let request = AddDependencyRequest {
        project_root,
        package,
        requirement,
        offline_index: offline_index
            .unwrap_or_else(|| fail(format!("{command}.offline_index.missing"))),
    };
    let action = if command == "update" {
        DependencyAction::Update
    } else {
        DependencyAction::Add {
            replace: replace.as_deref(),
        }
    };
    let started = Instant::now();
    let result = plan_dependency_change(&request, action, policy).and_then(|plan| {
        let status = if dry_run {
            plan.require_lock_sha256(expected_lock_sha256.as_deref())?;
            "planned"
        } else if apply_dependency_change(&request, &plan, expected_lock_sha256.as_deref())? {
            "applied"
        } else {
            "unchanged"
        };
        Ok((plan, status))
    });
    let elapsed_micros = started.elapsed().as_micros();
    if let Some(audit) = audit_log {
        registry_audit::record_operation(
            &audit,
            command,
            &request.package,
            result.as_ref().map_or("failed", |(_, status)| status),
            serde_json::json!({"elapsed_micros":elapsed_micros}),
        );
    }
    let (plan, status) = result.unwrap_or_else(|error| command_failed(error));
    output::emit(
        &request,
        &plan,
        command,
        replace.as_deref(),
        status,
        timings.then_some(elapsed_micros),
        output,
    );
    std::process::exit(0);
}
