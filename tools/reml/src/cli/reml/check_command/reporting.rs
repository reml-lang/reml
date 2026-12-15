//! Borrow the caller-owned Vec; retain captured output/envelope until the original exit.
use super::super::fail;
use super::super::subsystem::capture as run_internal_tool_capture;
use super::sarif::from_envelope as sarif_from_envelope;
use std::io::{self, Write};

pub(super) fn sarif(forwarded: &mut Vec<String>) -> ! {
    if forwarded.iter().any(|value| value == "--output") {
        fail("check.report.output_conflict: --report and --output are exclusive".into());
    }
    forwarded.splice(0..0, ["--output".into(), "json".into()]);
    let output = run_internal_tool_capture("REML_CLI_FRONTEND", "reml_frontend", forwarded);
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| fail(format!("check.report.source_invalid: {error}")));
    println!(
        "{}",
        serde_json::to_string_pretty(&sarif_from_envelope(&envelope))
            .expect("SARIF must serialize")
    );
    let _ = io::stderr().write_all(&output.stderr);
    std::process::exit(output.status.code().unwrap_or(2));
}
