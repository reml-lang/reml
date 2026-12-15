//! Adds the outcome option to child runs, collects clock readings and outcomes, and evaluates the oracle.
use super::super::{fail, sha256_hex, ExecutionOutcomeV2, ExecutionTerminationKind};
use reml_contracts::measurement::{MeasurementOracle, MeasurementSample};
use std::fs;
use std::path::Path;
use std::process::Command;

pub(super) fn collect(
    run_args: &[String],
    warmup_count: u32,
    sample_count: u32,
    oracle: &MeasurementOracle,
    exchange: &Path,
    executable: &Path,
) -> Vec<MeasurementSample> {
    let total = warmup_count + sample_count;
    let mut samples = Vec::with_capacity(total as usize);
    for sample_index in 0..total {
        let outcome_path = exchange.join(format!("outcome-{sample_index}.json"));
        let mut command = Command::new(executable);
        command.arg("run");
        let program_separator = run_args.iter().position(|value| value == "--");
        let option_end = program_separator.unwrap_or(run_args.len());
        command.args(&run_args[..option_end]);
        command
            .arg("--outcome")
            .arg(&outcome_path)
            .arg("--outcome-contract-version")
            .arg("2");
        if let Some(separator) = program_separator {
            command.args(&run_args[separator..]);
        }
        let started = std::time::Instant::now();
        let output = command
            .output()
            .unwrap_or_else(|error| fail(format!("measurement.run.unavailable: {error}")));
        let wall_elapsed_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let outcome_bytes = fs::read(&outcome_path).unwrap_or_else(|error| {
            fail(format!(
                "measurement.outcome.unavailable: sample={sample_index}: {error}; process_status={}",
                output.status
            ))
        });
        let outcome: ExecutionOutcomeV2 =
            serde_json::from_slice(&outcome_bytes).unwrap_or_else(|error| {
                fail(format!(
                    "measurement.outcome.invalid: sample={sample_index}: {error}"
                ))
            });
        let stdout_sha256 = sha256_hex(outcome.stdout.as_bytes());
        let correct = outcome.termination == ExecutionTerminationKind::Exited
            && outcome.exit_status == Some(oracle.expected_exit_status)
            && oracle
                .expected_stdout_sha256
                .as_ref()
                .is_none_or(|expected| *expected == stdout_sha256);
        samples.push(MeasurementSample {
            index: sample_index,
            warmup: sample_index < warmup_count,
            wall_elapsed_ns,
            correct,
            stdout_sha256,
            outcome,
        });
    }
    samples
}
