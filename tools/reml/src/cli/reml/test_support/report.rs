//! Borrowed identity and phase flags are separate from owned execution output.
pub(in super::super) struct Identity<'a> {
    pub(in super::super) name: &'a str,
    pub(in super::super) engine: &'a str,
    pub(in super::super) status: &'a str,
    pub(in super::super) exit_code: i32,
}

pub(in super::super) struct Phases {
    pub(in super::super) source_checked: bool,
    pub(in super::super) harness_accepted: bool,
    pub(in super::super) main_executed: bool,
}

// Field drop order matches the reverse order of the original owned function parameters.
// Call-site field expressions are still evaluated termination -> exit status -> stdout -> stderr.
pub(in super::super) struct Execution {
    pub(in super::super) stderr: String,
    pub(in super::super) stdout: String,
    pub(in super::super) program_exit_status: Option<i32>,
    pub(in super::super) termination: Option<String>,
}

pub(in super::super) fn test_case_report(
    identity: Identity<'_>,
    diagnostics: Vec<serde_json::Value>,
    phases: Phases,
    mut execution: Execution,
    reproduction: serde_json::Value,
) -> serde_json::Value {
    let termination = execution.termination.take().unwrap_or_else(|| {
        if identity.status == "infrastructure_error" {
            "internal_failure".into()
        } else {
            "rejected".into()
        }
    });
    serde_json::json!({
        "name": identity.name,
        "status": identity.status,
        "engine": identity.engine,
        "exit_code": identity.exit_code,
        "diagnostics": diagnostics,
        "assertions": [],
        "operations": [],
        "reproduction": reproduction,
        "phases": {
            "source_checked": phases.source_checked,
            "harness_accepted": phases.harness_accepted,
            "main_executed": phases.main_executed
        },
        "counts": {
            "discovered_count": 1,
            "executed_count": usize::from(phases.main_executed),
            "assertion_count": 0,
            "operation_count": 0
        },
        "execution": {
            "termination": termination,
            "exit_status": execution.program_exit_status,
            "stdout": execution.stdout,
            "stderr": execution.stderr
        }
    })
}
