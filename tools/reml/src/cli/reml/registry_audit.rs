//! Appends registry audit entries for F067 while preserving file and event ownership and failure order.
use super::command_failed;
use std::fs;
use std::io::Write;
use std::path::Path;

pub(super) fn append(path: &std::path::Path, action: &str, subject: &str, detail: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap_or_else(|error| command_failed(error.to_string()));
    let event = serde_json::json!({
        "schema":"reml.cli-audit/1",
        "command":format!("registry.{action}"),
        "subject":subject,
        "detail":detail
    });
    writeln!(file, "{event}").unwrap_or_else(|error| command_failed(error.to_string()));
}

pub(super) fn record_login(
    path: &Path,
    registry: &str,
    method: &str,
    result: &str,
) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "registry.auth.clock_invalid")?;
    let event = serde_json::json!({
        "schema": "reml.cli-audit/1",
        "command": "registry.login",
        "run_id": format!("{}-{}", std::process::id(), now.as_nanos()),
        "timestamp": now.as_secs(),
        "phase": "login",
        "subject": registry,
        "method": method,
        "result": result,
    });
    persist(path, &event).map_err(|error| format!("registry.auth.audit_write_failed: {error}"))
}

pub(super) fn record_operation(
    path: &Path,
    command: &str,
    subject: &str,
    result: &str,
    detail: serde_json::Value,
) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_else(|_| command_failed("audit.clock_invalid".into()));
    static RUN_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let run_id = RUN_ID.get_or_init(|| format!("{}-{}", std::process::id(), now.as_nanos()));
    let event = serde_json::json!({
        "schema": "reml.cli-audit/1",
        "command": command,
        "run_id": run_id,
        "timestamp": now.as_secs(),
        "subject": subject,
        "phase": "attempt",
        "result": result,
        "detail": detail,
    });
    persist(path, &event)
        .unwrap_or_else(|error| command_failed(format!("audit.write_failed: {error}")));
}

fn persist(path: &Path, event: &serde_json::Value) -> std::io::Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    let mut line = serde_json::to_vec(event)?;
    line.push(b'\n');
    file.write_all(&line)?;
    file.sync_data()
}
