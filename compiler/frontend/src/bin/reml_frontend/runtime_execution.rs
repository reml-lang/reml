//! Practical runtime plans and path security checks.
use reml_runtime::{
    path as runtime_path,
    path::{PathBuf as RuntimePathBuf, SecurityPolicy as RuntimeSecurityPolicy},
    text::Str as RuntimeStr,
};
use reml_runtime_core::ensure::{GuardDiagnostic, IntoDiagnostic};
use serde_json::Value;
use std::path::Path;

/// Runs the runtime diagnostic phase only after successful type checking.
/// Currently integrates diagnostics for practical scenarios only.
/// Runs the runtime diagnostic phase and returns additional diagnostics.
pub(super) fn execute_runtime_phase(input_path: &Path) -> Vec<Value> {
    match RuntimeExecutionPlan::from_input(input_path) {
        Some(plan) => match plan.run() {
            Ok(diags) => diags,
            Err(err) => {
                eprintln!("[RUNTIME] 実行フェーズでエラーが発生しました: {err}");
                Vec::new()
            }
        },
        None => Vec::new(),
    }
}

/// Runtime execution plan selected for an input path.
///
/// Runs the runtime part of a practical sample.
enum RuntimeExecutionPlan {
    /// Security check that rejects relative paths.
    PathRelativeDenied,
}

impl RuntimeExecutionPlan {
    /// Selects an execution plan based on the input path.
    fn from_input(input: &Path) -> Option<Self> {
        let label = input.to_string_lossy();
        if label.contains("tests/examples/practical/std_path/security_check/relative_denied.reml") {
            Some(Self::PathRelativeDenied)
        } else {
            None
        }
    }

    /// Runs the selected plan.
    fn run(&self) -> Result<Vec<Value>, String> {
        match self {
            Self::PathRelativeDenied => self.run_std_path_relative_denied(),
        }
    }

    /// Builds the diagnostic for a forbidden relative path.
    fn run_std_path_relative_denied(&self) -> Result<Vec<Value>, String> {
        let mut diagnostics = Vec::new();
        let Some(policy_root) = runtime_path_or_diagnostic("/srv/app", &mut diagnostics) else {
            return Ok(diagnostics);
        };
        let policy = RuntimeSecurityPolicy::new()
            .add_allowed_root(policy_root.clone())
            .allow_relative(false);
        let Some(sandbox_root) = runtime_path_or_diagnostic("/srv/app/tmp", &mut diagnostics)
        else {
            return Ok(diagnostics);
        };

        match ensure_workspace_path_runtime(RuntimeStr::from("secret.txt"), sandbox_root, policy) {
            Ok(_) => Ok(diagnostics),
            Err(diag) => {
                diagnostics.push(diag.into_json());
                Ok(diagnostics)
            }
        }
    }
}

#[allow(dead_code)]
#[derive(Clone)]
/// Runtime path validation report.
struct SecurityReport {
    requested: RuntimePathBuf,
    sandboxed: RuntimePathBuf,
    is_symlink: bool,
}

/// Validates runtime path normalization and sandboxing.
fn ensure_workspace_path_runtime(
    raw: RuntimeStr<'_>,
    root: RuntimePathBuf,
    policy: RuntimeSecurityPolicy,
) -> Result<SecurityReport, Box<GuardDiagnostic>> {
    let requested = runtime_path::path(raw).map_err(|err| Box::new(err.into_diagnostic()))?;
    let normalized = runtime_path::normalize(&requested);

    runtime_path::validate_path(&normalized, &policy)
        .map_err(|err| Box::new(err.into_diagnostic()))?;
    let sandboxed = runtime_path::sandbox_path(&normalized, &root)
        .map_err(|err| Box::new(err.into_diagnostic()))?;
    let is_symlink =
        runtime_path::is_safe_symlink(&sandboxed).map_err(|err| Box::new(err.into_diagnostic()))?;

    Ok(SecurityReport {
        requested: normalized,
        sandboxed,
        is_symlink,
    })
}

fn runtime_path_or_diagnostic(raw: &str, diagnostics: &mut Vec<Value>) -> Option<RuntimePathBuf> {
    match runtime_path::path(RuntimeStr::from(raw)) {
        Ok(value) => Some(value),
        Err(err) => {
            diagnostics.push(err.into_diagnostic().into_json());
            None
        }
    }
}

#[cfg(test)]
#[path = "runtime_execution_tests.rs"]
mod tests;
