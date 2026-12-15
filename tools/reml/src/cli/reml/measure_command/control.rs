//! The six control values specific to measure, separate from engine, profile, and environment settings.
use super::super::{fail, take_value, valid_sha256};
use std::path::PathBuf;

pub(super) struct Controls {
    pub scenario: String,
    pub warmup_count: u32,
    pub sample_count: u32,
    pub expected_exit_status: i32,
    pub expected_stdout_sha256: Option<String>,
    pub report_path: Option<PathBuf>,
}

pub(super) fn parse(control: &[String]) -> Controls {
    let mut scenario = None;
    let mut warmup_count = 1_u32;
    let mut sample_count = 5_u32;
    let mut expected_exit_status = 0_i32;
    let mut expected_stdout_sha256 = None;
    let mut report_path = None;
    let mut index = 0;
    while index < control.len() {
        match control[index].as_str() {
            "--scenario" => {
                scenario = Some(
                    take_value(control, &mut index, "--scenario")
                        .unwrap_or_else(|error| fail(error)),
                );
            }
            "--warmup" => {
                warmup_count = take_value(control, &mut index, "--warmup")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("measurement.warmup.invalid".into()));
            }
            "--samples" => {
                sample_count = take_value(control, &mut index, "--samples")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("measurement.samples.invalid".into()));
            }
            "--expect-exit" => {
                expected_exit_status = take_value(control, &mut index, "--expect-exit")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("measurement.oracle.exit_invalid".into()));
            }
            "--expect-stdout-sha256" => {
                let value = take_value(control, &mut index, "--expect-stdout-sha256")
                    .unwrap_or_else(|error| fail(error));
                if !valid_sha256(&value) {
                    fail("measurement.oracle.stdout_digest_invalid".into());
                }
                expected_stdout_sha256 = Some(value);
            }
            "--report" => {
                report_path = Some(PathBuf::from(
                    take_value(control, &mut index, "--report").unwrap_or_else(|error| fail(error)),
                ));
            }
            option => fail(format!("measurement.option.unknown: {option}")),
        }
        index += 1;
    }
    let scenario = scenario
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fail("measurement.scenario.missing: --scenario is required".into()));
    if warmup_count > 10 {
        fail("measurement.warmup.limit: maximum is 10".into());
    }
    if sample_count == 0 || sample_count > 100 {
        fail("measurement.samples.limit: expected 1..=100".into());
    }
    Controls {
        scenario,
        warmup_count,
        sample_count,
        expected_exit_status,
        expected_stdout_sha256,
        report_path,
    }
}
