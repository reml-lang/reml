//! Bounded cost IR and separation of resource assurance for RCPS-7D.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

use reml_analysis_model::canonical_json::canonical_json_sha256;
use crate::execution::ExecutionEngineId;
use crate::measurement::{aggregate_measurement, MeasurementReport, MeasurementStatus};
use reml_analysis_model::semantic_query::ContractTarget;

pub const RESOURCE_COST_AUTHORITY_SCHEMA: &str = "reml.resource-cost-authority/1";
pub const MEASURED_RESOURCE_EVIDENCE_SCHEMA: &str = "reml.measured-resource-evidence/1";
pub const RUNTIME_RESOURCE_BUDGET_SCHEMA: &str = "reml.runtime-resource-budget/1";

const STATIC_DIMENSIONS: [&str; 3] = ["allocation_bytes", "call_depth", "steps"];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResourceCostExpr {
    Operation {
        steps: u64,
        allocation_bytes: u64,
    },
    Sequence {
        items: Vec<ResourceCostExpr>,
    },
    Branch {
        alternatives: Vec<ResourceCostExpr>,
    },
    Repeat {
        iterations: u64,
        body: Box<ResourceCostExpr>,
    },
    Call {
        body: Box<ResourceCostExpr>,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceCostSummary {
    pub steps: u64,
    pub allocation_bytes: u64,
    pub call_depth: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceCostAuthorityArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub source_sha256: String,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub dependency_closure_sha256: String,
    pub cost_model: String,
    pub root: ResourceCostExpr,
    pub static_dimensions: Vec<String>,
    pub upper_bound: ResourceCostSummary,
    pub authority_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MeasuredResourceEvidenceArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub assurance: String,
    pub measurement_report_sha256: String,
    pub engine: ExecutionEngineId,
    pub observed_maxima: BTreeMap<String, u64>,
    pub evidence_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeResourceBudgetArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub assurance: String,
    pub engine: ExecutionEngineId,
    pub max_steps: u64,
    pub max_cleanup_steps: u64,
    pub max_call_depth: u64,
    pub max_allocation_bytes: u64,
    pub wall_time_ns: u64,
    pub cleanup_wall_time_ns: u64,
    pub exceeded_action: String,
    pub budget_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResourceCostError {
    InvalidField(String),
    Overflow(&'static str),
    DigestMismatch(&'static str),
}

impl fmt::Display for ResourceCostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => write!(formatter, "resource cost is invalid: {message}"),
            Self::Overflow(dimension) => {
                write!(formatter, "resource cost overflow: {dimension}")
            }
            Self::DigestMismatch(kind) => {
                write!(formatter, "resource cost digest mismatch: {kind}")
            }
        }
    }
}

impl std::error::Error for ResourceCostError {}

impl ResourceCostExpr {
    pub fn summarize(&self) -> Result<ResourceCostSummary, ResourceCostError> {
        match self {
            Self::Operation {
                steps,
                allocation_bytes,
            } => {
                if *steps == 0 {
                    return Err(ResourceCostError::InvalidField(
                        "operation step cost must be positive".into(),
                    ));
                }
                Ok(ResourceCostSummary {
                    steps: *steps,
                    allocation_bytes: *allocation_bytes,
                    call_depth: 0,
                })
            }
            Self::Sequence { items } => {
                if items.is_empty() {
                    return Err(ResourceCostError::InvalidField(
                        "cost sequence must not be empty".into(),
                    ));
                }
                let mut total = ResourceCostSummary::default();
                for item in items {
                    let cost = item.summarize()?;
                    total.steps = checked_add(total.steps, cost.steps, "steps")?;
                    total.allocation_bytes = checked_add(
                        total.allocation_bytes,
                        cost.allocation_bytes,
                        "allocation_bytes",
                    )?;
                    total.call_depth = total.call_depth.max(cost.call_depth);
                }
                Ok(total)
            }
            Self::Branch { alternatives } => {
                if alternatives.is_empty() {
                    return Err(ResourceCostError::InvalidField(
                        "cost branch must not be empty".into(),
                    ));
                }
                let mut upper = ResourceCostSummary::default();
                for alternative in alternatives {
                    let cost = alternative.summarize()?;
                    upper.steps = upper.steps.max(cost.steps);
                    upper.allocation_bytes = upper.allocation_bytes.max(cost.allocation_bytes);
                    upper.call_depth = upper.call_depth.max(cost.call_depth);
                }
                Ok(upper)
            }
            Self::Repeat { iterations, body } => {
                let cost = body.summarize()?;
                Ok(ResourceCostSummary {
                    steps: checked_mul(cost.steps, *iterations, "steps")?,
                    allocation_bytes: checked_mul(
                        cost.allocation_bytes,
                        *iterations,
                        "allocation_bytes",
                    )?,
                    call_depth: cost.call_depth,
                })
            }
            Self::Call { body } => {
                let cost = body.summarize()?;
                Ok(ResourceCostSummary {
                    steps: cost.steps,
                    allocation_bytes: cost.allocation_bytes,
                    call_depth: checked_add(cost.call_depth, 1, "call_depth")?,
                })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn seal_resource_cost_authority(
    target: ContractTarget,
    source_sha256: String,
    typed_sha256: String,
    mir_sha256: String,
    dependency_closure_sha256: String,
    root: ResourceCostExpr,
) -> Result<ResourceCostAuthorityArtifact, ResourceCostError> {
    let upper_bound = root.summarize()?;
    let mut artifact = ResourceCostAuthorityArtifact {
        schema: RESOURCE_COST_AUTHORITY_SCHEMA.into(),
        target,
        source_sha256,
        typed_sha256,
        mir_sha256,
        dependency_closure_sha256,
        cost_model: "reml.bounded-structural-cost/1".into(),
        root,
        static_dimensions: STATIC_DIMENSIONS.iter().map(ToString::to_string).collect(),
        upper_bound,
        authority_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate()?;
    Ok(artifact)
}

impl ResourceCostAuthorityArtifact {
    fn compute_sha256(&self) -> Result<String, ResourceCostError> {
        digest(&(
            &self.schema,
            &self.target,
            &self.source_sha256,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.dependency_closure_sha256,
            &self.cost_model,
            &self.root,
            &self.static_dimensions,
            &self.upper_bound,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ResourceCostError> {
        self.authority_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ResourceCostError> {
        let expected = self.root.summarize()?;
        if self.schema != RESOURCE_COST_AUTHORITY_SCHEMA
            || self.target.definition.def_id.is_empty()
            || self.cost_model != "reml.bounded-structural-cost/1"
            || self.static_dimensions
                != STATIC_DIMENSIONS
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            || self.upper_bound != expected
            || [
                &self.target.semantic_target_sha256,
                &self.source_sha256,
                &self.typed_sha256,
                &self.mir_sha256,
                &self.dependency_closure_sha256,
                &self.authority_sha256,
            ]
            .into_iter()
            .any(|value| !valid_sha256(value))
        {
            return Err(ResourceCostError::InvalidField(
                "authority identity, model, dimension set, or derived bound differs".into(),
            ));
        }
        if self.compute_sha256()? != self.authority_sha256 {
            return Err(ResourceCostError::DigestMismatch("cost_authority"));
        }
        Ok(())
    }
}

pub fn seal_measured_resource_evidence(
    authority: &ResourceCostAuthorityArtifact,
    report: &MeasurementReport,
) -> Result<MeasuredResourceEvidenceArtifact, ResourceCostError> {
    authority.validate()?;
    validate_measurement(report)?;
    let engine = report
        .identity
        .as_ref()
        .ok_or_else(|| ResourceCostError::InvalidField("measurement identity is absent".into()))?
        .engine;
    let mut observed_maxima = BTreeMap::new();
    if let Some(wall) = report.summary.p99_wall_elapsed_ns {
        observed_maxima.insert("wall_elapsed_ns".into(), wall);
    }
    for sample in report.samples.iter().filter(|sample| !sample.warmup) {
        for (dimension, value) in &sample.outcome.resources.observations {
            observed_maxima
                .entry(dimension.clone())
                .and_modify(|current| *current = (*current).max(*value))
                .or_insert(*value);
        }
    }
    let mut artifact = MeasuredResourceEvidenceArtifact {
        schema: MEASURED_RESOURCE_EVIDENCE_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        assurance: "measured".into(),
        measurement_report_sha256: digest(report)?,
        engine,
        observed_maxima,
        evidence_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate(authority, report)?;
    Ok(artifact)
}

impl MeasuredResourceEvidenceArtifact {
    fn compute_sha256(&self) -> Result<String, ResourceCostError> {
        digest(&(
            &self.schema,
            &self.authority_sha256,
            &self.assurance,
            &self.measurement_report_sha256,
            &self.engine,
            &self.observed_maxima,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ResourceCostError> {
        self.evidence_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(
        &self,
        authority: &ResourceCostAuthorityArtifact,
        report: &MeasurementReport,
    ) -> Result<(), ResourceCostError> {
        authority.validate()?;
        validate_measurement(report)?;
        let current = seal_measured_resource_evidence_unchecked(authority, report)?;
        if self != &current {
            return Err(ResourceCostError::InvalidField(
                "measured evidence differs from current report".into(),
            ));
        }
        Ok(())
    }
}

fn seal_measured_resource_evidence_unchecked(
    authority: &ResourceCostAuthorityArtifact,
    report: &MeasurementReport,
) -> Result<MeasuredResourceEvidenceArtifact, ResourceCostError> {
    let engine = report.identity.as_ref().expect("validated identity").engine;
    let mut observed_maxima = BTreeMap::new();
    if let Some(wall) = report.summary.p99_wall_elapsed_ns {
        observed_maxima.insert("wall_elapsed_ns".into(), wall);
    }
    for sample in report.samples.iter().filter(|sample| !sample.warmup) {
        for (dimension, value) in &sample.outcome.resources.observations {
            observed_maxima
                .entry(dimension.clone())
                .and_modify(|current| *current = (*current).max(*value))
                .or_insert(*value);
        }
    }
    let mut artifact = MeasuredResourceEvidenceArtifact {
        schema: MEASURED_RESOURCE_EVIDENCE_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        assurance: "measured".into(),
        measurement_report_sha256: digest(report)?,
        engine,
        observed_maxima,
        evidence_sha256: String::new(),
    };
    artifact.reseal()?;
    Ok(artifact)
}

impl RuntimeResourceBudgetArtifact {
    #[allow(clippy::too_many_arguments)]
    pub fn seal(
        authority: &ResourceCostAuthorityArtifact,
        engine: ExecutionEngineId,
        max_steps: u64,
        max_cleanup_steps: u64,
        max_call_depth: u64,
        max_allocation_bytes: u64,
        wall_time_ns: u64,
        cleanup_wall_time_ns: u64,
    ) -> Result<Self, ResourceCostError> {
        authority.validate()?;
        let mut artifact = Self {
            schema: RUNTIME_RESOURCE_BUDGET_SCHEMA.into(),
            authority_sha256: authority.authority_sha256.clone(),
            assurance: "runtime_bounded".into(),
            engine,
            max_steps,
            max_cleanup_steps,
            max_call_depth,
            max_allocation_bytes,
            wall_time_ns,
            cleanup_wall_time_ns,
            exceeded_action: "terminate_with_resource_exhausted".into(),
            budget_sha256: String::new(),
        };
        artifact.reseal()?;
        artifact.validate(authority)?;
        Ok(artifact)
    }

    fn compute_sha256(&self) -> Result<String, ResourceCostError> {
        digest(&(
            &self.schema,
            &self.authority_sha256,
            &self.assurance,
            &self.engine,
            self.max_steps,
            self.max_cleanup_steps,
            self.max_call_depth,
            self.max_allocation_bytes,
            self.wall_time_ns,
            self.cleanup_wall_time_ns,
            &self.exceeded_action,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ResourceCostError> {
        self.budget_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(
        &self,
        authority: &ResourceCostAuthorityArtifact,
    ) -> Result<(), ResourceCostError> {
        authority.validate()?;
        if self.schema != RUNTIME_RESOURCE_BUDGET_SCHEMA
            || self.authority_sha256 != authority.authority_sha256
            || self.assurance != "runtime_bounded"
            || self.max_steps == 0
            || self.max_cleanup_steps == 0
            || self.max_call_depth == 0
            || self.wall_time_ns == 0
            || self.cleanup_wall_time_ns == 0
            || self.exceeded_action != "terminate_with_resource_exhausted"
            || !valid_sha256(&self.budget_sha256)
        {
            return Err(ResourceCostError::InvalidField(
                "runtime budget identity, positive limit, or exceeded action differs".into(),
            ));
        }
        if self.compute_sha256()? != self.budget_sha256 {
            return Err(ResourceCostError::DigestMismatch("runtime_budget"));
        }
        Ok(())
    }
}

fn validate_measurement(report: &MeasurementReport) -> Result<(), ResourceCostError> {
    let rebuilt = aggregate_measurement(
        report.scenario.clone(),
        report.warmup_count,
        report.requested_sample_count,
        report.oracle.clone(),
        report.samples.clone(),
    );
    if report.schema != crate::measurement::MEASUREMENT_REPORT_SCHEMA
        || report.status != MeasurementStatus::Pass
        || report.identity.is_none()
        || report != &rebuilt
    {
        return Err(ResourceCostError::InvalidField(
            "measurement report is not a current passing aggregation".into(),
        ));
    }
    Ok(())
}

fn checked_add(left: u64, right: u64, dimension: &'static str) -> Result<u64, ResourceCostError> {
    left.checked_add(right)
        .ok_or(ResourceCostError::Overflow(dimension))
}

fn checked_mul(left: u64, right: u64, dimension: &'static str) -> Result<u64, ResourceCostError> {
    left.checked_mul(right)
        .ok_or(ResourceCostError::Overflow(dimension))
}

fn digest(value: &impl Serialize) -> Result<String, ResourceCostError> {
    canonical_json_sha256(value).map_err(|error| ResourceCostError::InvalidField(error.to_string()))
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::{
        ExecutionCompatibility, ExecutionContentIdentity, ExecutionHostProfile,
        ExecutionOutputCapture, ExecutionProfileId, ExecutionProvenanceV2,
        ExecutionResourceContract, ExecutionStreamCapture, ExecutionTerminationKind,
    };
    use crate::measurement::{MeasurementOracle, MeasurementSample};
    use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

    fn authority() -> ResourceCostAuthorityArtifact {
        let root = ResourceCostExpr::Sequence {
            items: vec![
                ResourceCostExpr::Operation {
                    steps: 2,
                    allocation_bytes: 4,
                },
                ResourceCostExpr::Repeat {
                    iterations: 3,
                    body: Box::new(ResourceCostExpr::Call {
                        body: Box::new(ResourceCostExpr::Branch {
                            alternatives: vec![
                                ResourceCostExpr::Operation {
                                    steps: 5,
                                    allocation_bytes: 8,
                                },
                                ResourceCostExpr::Operation {
                                    steps: 3,
                                    allocation_bytes: 16,
                                },
                            ],
                        }),
                    }),
                },
            ],
        };
        seal_resource_cost_authority(
            ContractTarget {
                definition: SemanticDefinitionIdentity {
                    package_id: "workspace".into(),
                    module_id: "Demo".into(),
                    def_id: "workspace::Demo::bounded".into(),
                },
                semantic_target_sha256: "a".repeat(64),
            },
            "1".repeat(64),
            "2".repeat(64),
            "3".repeat(64),
            "4".repeat(64),
            root,
        )
        .unwrap()
    }

    fn measurement() -> MeasurementReport {
        let sample = |index, warmup, wall_elapsed_ns, steps| MeasurementSample {
            index,
            warmup,
            wall_elapsed_ns,
            correct: true,
            stdout_sha256: "f".repeat(64),
            outcome: crate::execution::ExecutionOutcomeV2 {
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
                        sha256: Some("b".repeat(64)),
                    },
                    ..ExecutionProvenanceV2::default()
                },
                resources: ExecutionResourceContract {
                    observations: BTreeMap::from([("steps".into(), steps)]),
                    ..ExecutionResourceContract::default()
                },
                diagnostics: Vec::new(),
                audit: Vec::new(),
                timings: Vec::new(),
                cache_key: None,
                cache_status: Default::default(),
            },
        };
        aggregate_measurement(
            "resource".into(),
            1,
            2,
            MeasurementOracle {
                expected_exit_status: 0,
                expected_stdout_sha256: None,
            },
            vec![
                sample(0, true, 100, 99),
                sample(1, false, 20, 9),
                sample(2, false, 30, 12),
            ],
        )
    }

    #[test]
    fn bounded_cost_ir_uses_sum_max_repeat_and_call_depth() {
        let authority = authority();
        assert_eq!(authority.upper_bound.steps, 17);
        assert_eq!(authority.upper_bound.allocation_bytes, 52);
        assert_eq!(authority.upper_bound.call_depth, 1);
        let overflow = ResourceCostExpr::Repeat {
            iterations: 2,
            body: Box::new(ResourceCostExpr::Operation {
                steps: u64::MAX,
                allocation_bytes: 0,
            }),
        };
        assert_eq!(
            overflow.summarize(),
            Err(ResourceCostError::Overflow("steps"))
        );
    }

    #[test]
    fn measured_runtime_and_static_authority_cannot_be_relabelled() {
        let authority = authority();
        let report = measurement();
        let measured = seal_measured_resource_evidence(&authority, &report).unwrap();
        assert_eq!(measured.assurance, "measured");
        assert_eq!(measured.observed_maxima["steps"], 12);
        assert_eq!(measured.observed_maxima["wall_elapsed_ns"], 30);

        let runtime = RuntimeResourceBudgetArtifact::seal(
            &authority,
            ExecutionEngineId::Mir,
            100,
            10,
            8,
            4096,
            1_000_000,
            100_000,
        )
        .unwrap();
        assert_eq!(runtime.assurance, "runtime_bounded");

        let mut forged = measured;
        forged.assurance = "statically_bounded".into();
        forged.reseal().unwrap();
        assert!(forged.validate(&authority, &report).is_err());

        let mut forged = runtime;
        forged.assurance = "statically_bounded".into();
        forged.reseal().unwrap();
        assert!(forged.validate(&authority).is_err());
    }
}
