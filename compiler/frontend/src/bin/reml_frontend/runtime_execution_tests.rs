//! Compares practical runtime selection and rejected paths.
use super::{ensure_workspace_path_runtime, RuntimeExecutionPlan};
use reml_runtime::{path, text::Str};
use std::path::Path;
#[test]
fn selection_matches_only_the_registered_sample() {
    let input =
        "prefix/tests/examples/practical/std_path/security_check/relative_denied.reml/suffix";
    assert!(matches!(
        RuntimeExecutionPlan::from_input(Path::new(input)),
        Some(RuntimeExecutionPlan::PathRelativeDenied)
    ));
    assert!(RuntimeExecutionPlan::from_input(Path::new("unknown.reml")).is_none());
}
#[test]
fn relative_path_rejection_preserves_security_diagnostic() {
    let allowed = path::path(Str::from("/srv/app")).unwrap();
    let sandbox = path::path(Str::from("/srv/app/tmp")).unwrap();
    let policy = path::SecurityPolicy::new()
        .add_allowed_root(allowed)
        .allow_relative(false);
    let err = ensure_workspace_path_runtime(Str::from("secret.txt"), sandbox, policy)
        .err()
        .unwrap();
    assert_eq!(err.code, "path.security.invalid");
    assert_eq!(err.domain, "runtime");
}
