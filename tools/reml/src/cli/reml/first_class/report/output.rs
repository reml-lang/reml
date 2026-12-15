//! Writes human-readable, JSON, NDJSON, or JUnit output after the entry point persists the report.
use super::super::super::{xml_escape, TestReportV2, TestStatus};
use super::super::events::Stream;

pub(in super::super) fn emit(report: &str, report_v2: &TestReportV2, stream: &mut Stream<'_>) {
    if report == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(report_v2).expect("serialize first-class test results")
        );
    } else if report == "ndjson" {
        stream.finished(report_v2);
    } else if report == "junit" {
        println!(
            "<testsuite name=\"reml\" tests=\"{}\" failures=\"{}\" errors=\"{}\" skipped=\"{}\">",
            report_v2.counts.selected,
            report_v2.counts.failed,
            report_v2.counts.infrastructure,
            report_v2.counts.skipped + report_v2.counts.unsupported + report_v2.counts.not_run,
        );
        for test in report_v2
            .tests
            .iter()
            .filter(|test| test.status != TestStatus::Excluded)
        {
            println!("  <testcase name=\"{}\">", xml_escape(&test.test_id));
            match test.status {
                TestStatus::Failed => {
                    println!("    <failure type=\"{:?}\"/>", test.failure_phase);
                }
                TestStatus::Infrastructure => {
                    println!("    <error type=\"{:?}\"/>", test.failure_phase);
                }
                TestStatus::Unsupported => {
                    println!("    <skipped message=\"unsupported\"/>");
                }
                TestStatus::Skipped => println!("    <skipped/>"),
                TestStatus::NotRun => {
                    let reason = test.reason.as_deref().unwrap_or("not_run");
                    println!("    <skipped message=\"{}\"/>", xml_escape(reason));
                }
                TestStatus::Passed | TestStatus::Flaky | TestStatus::Excluded => {}
            }
            println!("  </testcase>");
        }
        println!("</testsuite>");
    } else {
        for test in &report_v2.tests {
            if let Some(reason) = &test.reason {
                println!("{:?}\t{}\t{reason:?}", test.status, test.test_id);
            } else {
                println!("{:?}\t{}", test.status, test.test_id);
            }
        }
    }
}
