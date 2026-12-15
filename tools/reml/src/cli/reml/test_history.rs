//! Handles first-class history paths and schemas, selects failed IDs, and saves on a best-effort basis.
use super::{TestReportV2, TestStatus, TEST_REPORT_V2_SCHEMA};
use std::collections::BTreeSet;
use std::fs;

type HistoryError = (&'static str, String);

fn last_test_report_path(source: &std::path::Path) -> std::path::PathBuf {
    source
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("target/reml/test-last-report-v2.json")
}

pub(super) fn load_failed_test_ids(
    source: &std::path::Path,
) -> Result<BTreeSet<String>, HistoryError> {
    let report = read_report(source)?;
    Ok(report
        .tests
        .into_iter()
        .filter(|test| {
            matches!(
                test.status,
                TestStatus::Failed | TestStatus::Flaky | TestStatus::Infrastructure
            )
        })
        .map(|test| test.test_id)
        .collect())
}

fn read_report(source: &std::path::Path) -> Result<TestReportV2, HistoryError> {
    let path = last_test_report_path(source);
    let bytes = fs::read(&path).map_err(|error| {
        (
            "test.selection.failed_history_unavailable",
            format!("{}: {error}", path.display()),
        )
    })?;
    let report: TestReportV2 = serde_json::from_slice(&bytes).map_err(|error| {
        (
            "test.selection.failed_history_invalid",
            format!("{}: {error}", path.display()),
        )
    })?;
    if report.schema != TEST_REPORT_V2_SCHEMA {
        return Err((
            "test.selection.failed_history_invalid",
            format!("{}: unexpected schema {}", path.display(), report.schema),
        ));
    }
    Ok(report)
}

pub(super) fn persist_last_test_report(source: &std::path::Path, report: &TestReportV2) {
    let path = last_test_report_path(source);
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let temporary = parent.join(format!(".test-last-report-v2.{}.tmp", std::process::id()));
    let Ok(bytes) = serde_json::to_vec_pretty(report) else {
        return;
    };
    if fs::write(&temporary, bytes).is_ok() {
        let _ = fs::rename(&temporary, &path);
    }
}
