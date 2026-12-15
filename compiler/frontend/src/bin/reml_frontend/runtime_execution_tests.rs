//! Compares practical runtime selection, rejected paths, and bridge diagnostics with the original implementation.
use super::{ensure_workspace_path_runtime, RuntimeExecutionPlan};
use reml_runtime::{path, text::Str};
use std::path::Path;
#[test]
fn selection_keeps_substring_order_and_unknown_input() {
    use RuntimeExecutionPlan::*;
    for (label, expected) in [
        ("std_path/security_check/relative_denied", 0),
        ("std_system_runtime/capability/stage_mismatch_regression", 1),
        ("std_tools_test/snapshot/basic_ok", 2),
        ("std_tools_test/table/basic_ok", 3),
        ("std_tools_test/fuzz/basic_ok", 4),
    ] {
        let input = format!("prefix/tests/examples/practical/{label}.reml/suffix");
        let selected = RuntimeExecutionPlan::from_input(Path::new(&input)).unwrap();
        let actual = match selected {
            PathRelativeDenied => 0,
            RuntimeBridgeStageMismatch => 1,
            TestSnapshotBasic => 2,
            TestTableBasic => 3,
            TestFuzzBasic => 4,
        };
        assert_eq!(actual, expected);
    }
    assert!(RuntimeExecutionPlan::from_input(Path::new("unknown.reml")).is_none());
    assert!(matches!(RuntimeExecutionPlan::from_input(Path::new("tests/examples/practical/std_tools_test/fuzz/basic_ok.reml/tests/examples/practical/std_path/security_check/relative_denied.reml")), Some(PathRelativeDenied)));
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
#[test]
fn bridge_stage_diagnostic_keeps_extension_fields() {
    let diagnostics = RuntimeExecutionPlan::RuntimeBridgeStageMismatch
        .run()
        .unwrap();
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["code"], "runtime.bridge.stage_mismatch");
    assert_eq!(
        diagnostic["extensions"]["runtime.bridge.id"],
        "telemetry_bridge"
    );
    assert_eq!(
        diagnostic["extensions"]["runtime.bridge.stage.required"],
        "stable"
    );
    assert_eq!(
        diagnostic["extensions"]["runtime.bridge.stage.actual"],
        "beta"
    );
}
