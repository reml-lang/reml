//! Diagnostic severity checks for exit status precedence and MIR publication. The checks preserve their distinct case handling.
use reml_frontend::error::Recoverability;
use reml_frontend::output::cli::CliExitCode;
use serde_json::Value;
pub(super) fn determine_exit_code(diagnostics: &[Value]) -> CliExitCode {
    let rank = maximum_exit_rank(diagnostics);
    match rank {
        3 => CliExitCode::failure(),
        2 => CliExitCode::warning(),
        _ => CliExitCode::success(),
    }
}

fn maximum_exit_rank(diagnostics: &[Value]) -> i32 {
    let mut rank = 0;
    for diag in diagnostics {
        if let Some(severity) = diag.get("severity").and_then(|value| value.as_str()) {
            match severity {
                "error" => rank = rank.max(3),
                "warning" => rank = rank.max(2),
                "info" => rank = rank.max(1),
                _ => {}
            }
        }
    }
    rank
}

pub(super) fn diagnostics_have_errors(diagnostics: &[Value]) -> bool {
    has_severity(diagnostics, "error")
}

pub(super) fn diagnostics_have_warnings(diagnostics: &[Value]) -> bool {
    has_severity(diagnostics, "warning")
}

fn has_severity(diagnostics: &[Value], severity_label: &str) -> bool {
    diagnostics.iter().any(|diagnostic| {
        diagnostic
            .get("severity")
            .and_then(Value::as_str)
            .is_some_and(|severity| severity.eq_ignore_ascii_case(severity_label))
    })
}

/// Converts `Recoverability` to its CLI representation.
pub(super) fn recoverability_label(value: Recoverability) -> &'static str {
    match value {
        Recoverability::Recoverable => "recoverable",
        Recoverability::Fatal => "fatal",
    }
}
