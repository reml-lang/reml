//! Measurement contract that groups `ExecutionOutcomeV2` results with the same identity into bounded samples.

use crate::execution::{
    ExecutionContentIdentity, ExecutionEngineId, ExecutionHostProfile, ExecutionOutcomeV2,
    ExecutionTargetContract,
};
use serde::{Deserialize, Serialize};

pub const MEASUREMENT_REPORT_SCHEMA: &str = "reml.measurement-report/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementStatus {
    Pass,
    Fail,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MeasurementOracle {
    pub expected_exit_status: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_stdout_sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MeasurementIdentity {
    pub source: ExecutionContentIdentity,
    pub artifact: ExecutionContentIdentity,
    pub request: ExecutionContentIdentity,
    pub profile: ExecutionContentIdentity,
    pub engine: ExecutionEngineId,
    pub host: ExecutionHostProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ExecutionTargetContract>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MeasurementSample {
    pub index: u32,
    pub warmup: bool,
    pub wall_elapsed_ns: u64,
    pub correct: bool,
    pub stdout_sha256: String,
    pub outcome: ExecutionOutcomeV2,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MeasurementSummary {
    pub accepted_samples: usize,
    pub rejected_samples: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_wall_elapsed_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_wall_elapsed_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_wall_elapsed_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_wall_elapsed_ns: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MeasurementReport {
    pub schema: String,
    pub status: MeasurementStatus,
    pub scenario: String,
    pub warmup_count: u32,
    pub requested_sample_count: u32,
    pub oracle: MeasurementOracle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<MeasurementIdentity>,
    pub summary: MeasurementSummary,
    pub samples: Vec<MeasurementSample>,
    pub problems: Vec<String>,
}

pub fn aggregate_measurement(
    scenario: String,
    warmup_count: u32,
    requested_sample_count: u32,
    oracle: MeasurementOracle,
    samples: Vec<MeasurementSample>,
) -> MeasurementReport {
    let mut problems = Vec::new();
    let identity = samples.first().map(|sample| identity_of(&sample.outcome));
    if samples.len() != (warmup_count + requested_sample_count) as usize {
        problems.push("measurement.sample_count_mismatch".into());
    }
    if scenario.trim().is_empty() {
        problems.push("measurement.scenario_missing".into());
    }
    if requested_sample_count == 0 {
        problems.push("measurement.samples_empty".into());
    }
    if let Some(expected) = &identity {
        for sample in &samples {
            if identity_of(&sample.outcome) != *expected {
                problems.push(format!(
                    "measurement.identity_mismatch: sample={}",
                    sample.index
                ));
            }
        }
    }
    for sample in &samples {
        if !sample.correct {
            problems.push(format!(
                "measurement.oracle_mismatch: sample={}",
                sample.index
            ));
        }
    }
    let mut accepted = samples
        .iter()
        .filter(|sample| !sample.warmup && sample.correct)
        .map(|sample| sample.wall_elapsed_ns)
        .collect::<Vec<_>>();
    accepted.sort_unstable();
    let non_warmup_count = samples.iter().filter(|sample| !sample.warmup).count();
    let summary = MeasurementSummary {
        accepted_samples: accepted.len(),
        rejected_samples: non_warmup_count.saturating_sub(accepted.len()),
        min_wall_elapsed_ns: accepted.first().copied(),
        median_wall_elapsed_ns: percentile(&accepted, 50),
        p95_wall_elapsed_ns: percentile(&accepted, 95),
        p99_wall_elapsed_ns: percentile(&accepted, 99),
    };
    if summary.accepted_samples != requested_sample_count as usize {
        problems.push("measurement.accepted_sample_count_mismatch".into());
    }
    problems.sort();
    problems.dedup();
    MeasurementReport {
        schema: MEASUREMENT_REPORT_SCHEMA.into(),
        status: if problems.is_empty() {
            MeasurementStatus::Pass
        } else {
            MeasurementStatus::Fail
        },
        scenario,
        warmup_count,
        requested_sample_count,
        oracle,
        identity,
        summary,
        samples,
        problems,
    }
}

fn identity_of(outcome: &ExecutionOutcomeV2) -> MeasurementIdentity {
    MeasurementIdentity {
        source: outcome.provenance.source.clone(),
        artifact: outcome.provenance.artifact.clone(),
        request: outcome.provenance.request.clone(),
        profile: outcome.provenance.profile.clone(),
        engine: outcome.build_engine,
        host: outcome.execution_host,
        target: outcome.target_contract.clone(),
    }
}

fn percentile(values: &[u64], percentile: usize) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let rank = (percentile * values.len()).div_ceil(100).saturating_sub(1);
    values.get(rank.min(values.len() - 1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::{
        ExecutionCompatibility, ExecutionOutputCapture, ExecutionProfileId, ExecutionProvenanceV2,
        ExecutionResourceContract, ExecutionStreamCapture, ExecutionTerminationKind,
    };

    fn outcome(source: &str) -> ExecutionOutcomeV2 {
        ExecutionOutcomeV2 {
            schema: "reml.execution.outcome/2".into(),
            compatibility: ExecutionCompatibility::current("0.0.0"),
            build_engine: ExecutionEngineId::Mir,
            execution_host: ExecutionHostProfile::Native,
            profile: ExecutionProfileId::Normal,
            target_contract: None,
            selection: None,
            termination: ExecutionTerminationKind::Exited,
            exit_status: Some(0),
            signal: None,
            stdout: String::new(),
            stderr: String::new(),
            output_capture: ExecutionOutputCapture {
                policy: "complete".into(),
                stdout: ExecutionStreamCapture::unknown(),
                stderr: ExecutionStreamCapture::unknown(),
            },
            provenance: ExecutionProvenanceV2 {
                source: ExecutionContentIdentity {
                    logical_id: Some("main".into()),
                    sha256: Some(source.into()),
                },
                ..ExecutionProvenanceV2::default()
            },
            resources: ExecutionResourceContract::default(),
            diagnostics: Vec::new(),
            audit: Vec::new(),
            timings: Vec::new(),
            cache_key: None,
            cache_status: Default::default(),
        }
    }

    fn sample(index: u32, elapsed: u64, source: &str) -> MeasurementSample {
        MeasurementSample {
            index,
            warmup: index == 0,
            wall_elapsed_ns: elapsed,
            correct: true,
            stdout_sha256: "a".repeat(64),
            outcome: outcome(source),
        }
    }

    #[test]
    fn warmup_is_excluded_and_percentiles_are_deterministic() {
        let report = aggregate_measurement(
            "scenario".into(),
            1,
            3,
            MeasurementOracle {
                expected_exit_status: 0,
                expected_stdout_sha256: None,
            },
            vec![
                sample(0, 99, "a"),
                sample(1, 10, "a"),
                sample(2, 30, "a"),
                sample(3, 20, "a"),
            ],
        );
        assert_eq!(report.status, MeasurementStatus::Pass);
        assert_eq!(report.summary.min_wall_elapsed_ns, Some(10));
        assert_eq!(report.summary.median_wall_elapsed_ns, Some(20));
        assert_eq!(report.summary.p95_wall_elapsed_ns, Some(30));
    }

    #[test]
    fn identity_and_oracle_mismatch_fail() {
        let mut second = sample(1, 10, "b");
        second.correct = false;
        let report = aggregate_measurement(
            "scenario".into(),
            1,
            1,
            MeasurementOracle {
                expected_exit_status: 0,
                expected_stdout_sha256: None,
            },
            vec![sample(0, 9, "a"), second],
        );
        assert_eq!(report.status, MeasurementStatus::Fail);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.starts_with("measurement.identity_mismatch")));
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.starts_with("measurement.oracle_mismatch")));
    }
}
