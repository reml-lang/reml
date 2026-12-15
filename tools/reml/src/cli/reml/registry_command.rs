//! Dispatches login, list, and sync. The entry point owns the token and unused arguments.
mod arguments;
mod index;
mod local;
mod login;
use super::{command_failed, fail};
use reml_execution::registry::auth;

pub(super) fn run(args: &[String]) -> ! {
    if let Some(action) = args.first().map(String::as_str) {
        if action == "search" {
            super::discovery_command::run(&args[1..], false);
        }
        if action == "login" {
            login::run(&args[1..]);
        }
        if matches!(
            action,
            "init"
                | "inspect"
                | "propose-transfer"
                | "accept-transfer"
                | "fetch"
                | "update-release"
                | "mutation-result"
        ) {
            local::run(action, &args[1..]);
        }
    }
    let arguments::Arguments {
        action,
        token,
        audit_log,
        index:
            arguments::IndexOptions {
                registry,
                config,
                cache,
                network_capability,
                license_trust,
            },
    } = arguments::parse(args);
    let (registry, token) =
        if network_capability && matches!(action, "list" | "sync" | "sync-license-policy") {
            let destination = registry
                .as_deref()
                .map(|value| auth::destination(value, config.as_deref()))
                .transpose()
                .unwrap_or_else(|error| command_failed(error));
            let token = token.or_else(|| destination.as_ref().and_then(auth::credential));
            (destination.map(|url| url.to_string()), token)
        } else {
            (registry, token)
        };
    match action {
        "list" | "sync" => index::run(
            action,
            registry,
            token.as_deref(),
            cache,
            audit_log,
            network_capability,
        ),
        "sync-license-policy" => index::sync_license_policy(
            registry,
            token.as_deref(),
            cache,
            license_trust,
            audit_log,
            network_capability,
        ),
        _ => fail(format!("registry.action.unknown: {action}")),
    }
    std::process::exit(0);
}
