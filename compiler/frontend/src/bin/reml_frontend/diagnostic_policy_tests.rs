//! Tests case handling independently for CLI exit precedence and publication eligibility.
use super::diagnostic_policy::{
    determine_exit_code, diagnostics_have_errors, diagnostics_have_warnings,
};
use reml_frontend::{output::cli::CliExitCode, typeck::TypecheckReport};
use serde_json::json;
#[test]
fn exit_rank_stays_exact_while_publication_queries_ignore_ascii_case() {
    for (diagnostic, exit, error, warning) in [
        (json!(null), 0, false, false),
        (json!({"severity": 3}), 0, false, false),
        (json!({}), 0, false, false),
        (json!({"severity": "unknown"}), 0, false, false),
        (json!({"severity": "info"}), 0, false, false),
        (json!({"severity": "warning"}), 2, false, true),
        (json!({"severity": "error"}), 1, true, false),
        (json!({"severity": "ERROR"}), 0, true, false),
        (json!({"severity": "Warning"}), 0, false, true),
    ] {
        let entries = [diagnostic];
        assert_eq!(determine_exit_code(&entries).value(), exit);
        assert_eq!(diagnostics_have_errors(&entries), error);
        assert_eq!(diagnostics_have_warnings(&entries), warning);
    }
    let entries = [json!({"severity": "ERROR"}), json!({"severity": "warning"})];
    assert_eq!(determine_exit_code(&entries).value(), 2);
    assert!(diagnostics_have_errors(&entries));
    assert!(diagnostics_have_warnings(&entries));
    assert_eq!(determine_exit_code(&[]).value(), 0);
}

#[test]
fn warning_only_diagnostics_do_not_block_mir_publication() {
    let mut report = TypecheckReport::default();
    report.status = reml_frontend::typeck::TypecheckStatus::Success;
    let diagnostics = vec![json!({
        "severity": "warning",
        "code": "test.warning"
    })];

    assert!(report.can_publish_mir());
    assert!(!diagnostics_have_errors(&diagnostics));
    assert!(diagnostics_have_warnings(&diagnostics));
    assert_eq!(determine_exit_code(&diagnostics), CliExitCode::warning());
}

#[test]
fn error_diagnostics_block_publication_before_display_filtering() {
    let mut report = TypecheckReport::default();
    report.status = reml_frontend::typeck::TypecheckStatus::Success;
    let diagnostics = vec![json!({
        "severity": "error",
        "code": "test.error"
    })];

    assert!(report.can_publish_mir());
    assert!(diagnostics_have_errors(&diagnostics));
    assert_eq!(determine_exit_code(&diagnostics), CliExitCode::failure());
}
