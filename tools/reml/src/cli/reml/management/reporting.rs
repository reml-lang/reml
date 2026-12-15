//! One clock value, then log, audit and summary in the original failure order.
use reml_contracts::cli::{CliColorMode, CliGlobalOptions, CliSummaryMode};
use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn finish(command_id: &str, options: &CliGlobalOptions, item_count: usize) {
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    log(
        command_id,
        options.log_path.as_deref(),
        item_count,
        timestamp_ms,
    );
    audit(command_id, options, item_count, timestamp_ms);
    summary(command_id, options.summary, item_count);
}

fn log(command_id: &str, path: Option<&str>, item_count: usize, timestamp_ms: u128) {
    if let Some(path) = path {
        append_management_line(
            path,
            &format!(
                "timestamp_ms={timestamp_ms} command_id={command_id} status=success items={item_count}"
            ),
            "cli.log.write_failed",
        );
    }
}

fn audit(command_id: &str, options: &CliGlobalOptions, item_count: usize, timestamp_ms: u128) {
    if let Some(path) = &options.audit_log {
        let event = serde_json::json!({
            "schema": "reml.cli-audit/1",
            "timestamp_ms": timestamp_ms,
            "command_id": command_id,
            "phase": "reporting",
            "status": "success",
            "item_count": item_count,
            "requested_locale": options.locale,
            "effective_locale": "en",
            "output": options.output,
            "color": options.color,
            "effective_color": effective_color(options.color),
            "summary": options.summary,
            "fail_on_warning": options.fail_on_warning
        });
        append_management_line(
            path,
            &serde_json::to_string(&event).expect("audit event must serialize"),
            "cli.audit.write_failed",
        );
    }
}

fn summary(command_id: &str, mode: CliSummaryMode, item_count: usize) {
    if mode == CliSummaryMode::Always {
        eprintln!("summary: command={command_id} status=success items={item_count}");
    }
}

fn effective_color(mode: CliColorMode) -> bool {
    match mode {
        CliColorMode::Never => false,
        CliColorMode::Always => std::env::var_os("NO_COLOR").is_none(),
        CliColorMode::Auto => false,
    }
}

fn append_management_line(path: &str, line: &str, code: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap_or_else(|error| {
            eprintln!("{code}: {error}");
            std::process::exit(2);
        });
    writeln!(file, "{line}").unwrap_or_else(|error| {
        eprintln!("{code}: {error}");
        std::process::exit(2);
    });
}
