//! Counterexample source mapping and supporting runtime and stress-test evidence for RCPS-8E.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reml_analysis_model::canonical_json::canonical_json_sha256;
use crate::concurrency_model::ConcurrencyAuthorityArtifact;
use crate::concurrency_progress::{BoundedProgressArtifact, CounterexampleKind};

pub const CONCURRENCY_COUNTEREXAMPLE_SOURCE_MAP_SCHEMA: &str =
    "reml.concurrency-counterexample-source-map/2";
pub const CONCURRENCY_RUNTIME_TRACE_SCHEMA: &str = "reml.concurrency-runtime-trace/1";
pub const CONCURRENCY_STRESS_EVIDENCE_SCHEMA: &str = "reml.concurrency-stress-evidence/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceMappedTraceEvent {
    pub sequence: u32,
    pub authority_event_id: String,
    pub authority_task_id: String,
    pub source_event_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrencyCounterexampleSourceMapArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub progress_sha256: String,
    pub counterexample_kind: CounterexampleKind,
    pub events: Vec<SourceMappedTraceEvent>,
    pub source_map_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeConcurrencyEvent {
    pub sequence: u64,
    pub authority_event_id: String,
    pub authority_task_id: String,
    pub source_event_id: String,
    pub runtime_task_id: String,
    pub phase: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrencyRuntimeTraceArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub engine: String,
    pub engine_version: String,
    pub scheduler_id: String,
    pub events: Vec<RuntimeConcurrencyEvent>,
    pub trace_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrencyStressEvidenceArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub runtime_trace_sha256: String,
    pub engine: String,
    pub seed: u64,
    pub attempted_schedules: u64,
    pub completed_schedules: u64,
    pub observed_failures: u64,
    pub assurance: String,
    pub evidence_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConcurrencyTraceError {
    InvalidField(String),
    NoCounterexample,
    DigestMismatch(&'static str),
    Canonicalization(String),
}

impl fmt::Display for ConcurrencyTraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "concurrency trace is invalid: {message}")
            }
            Self::NoCounterexample => write!(formatter, "bounded progress has no counterexample"),
            Self::DigestMismatch(kind) => {
                write!(formatter, "concurrency trace digest mismatch: {kind}")
            }
            Self::Canonicalization(message) => write!(
                formatter,
                "concurrency trace canonicalization failed: {message}"
            ),
        }
    }
}

impl std::error::Error for ConcurrencyTraceError {}

pub fn seal_counterexample_source_map(
    authority: &ConcurrencyAuthorityArtifact,
    progress: &BoundedProgressArtifact,
) -> Result<ConcurrencyCounterexampleSourceMapArtifact, ConcurrencyTraceError> {
    progress
        .validate_with_replay(authority)
        .map_err(|error| ConcurrencyTraceError::InvalidField(error.to_string()))?;
    seal_counterexample_source_map_unchecked(authority, progress)
}

pub fn source_mapped_events(
    authority: &ConcurrencyAuthorityArtifact,
    trace: &[String],
) -> Result<Vec<SourceMappedTraceEvent>, ConcurrencyTraceError> {
    let by_id = authority
        .events
        .iter()
        .map(|event| (event.id.as_str(), event))
        .collect::<BTreeMap<_, _>>();
    trace
        .iter()
        .enumerate()
        .map(|(sequence, event_id)| {
            let event = by_id.get(event_id.as_str()).ok_or_else(|| {
                ConcurrencyTraceError::InvalidField(format!(
                    "counterexample references an unknown event: {event_id}"
                ))
            })?;
            Ok(SourceMappedTraceEvent {
                sequence: u32::try_from(sequence).map_err(|_| {
                    ConcurrencyTraceError::InvalidField("counterexample trace is too large".into())
                })?,
                authority_event_id: event.id.clone(),
                authority_task_id: event.task_id.clone(),
                source_event_id: event.source_event_id.clone(),
            })
        })
        .collect()
}

impl ConcurrencyCounterexampleSourceMapArtifact {
    fn compute_sha256(&self) -> Result<String, ConcurrencyTraceError> {
        digest(&(
            &self.schema,
            &self.authority_sha256,
            &self.progress_sha256,
            &self.counterexample_kind,
            &self.events,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ConcurrencyTraceError> {
        self.source_map_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(
        &self,
        authority: &ConcurrencyAuthorityArtifact,
        progress: &BoundedProgressArtifact,
    ) -> Result<(), ConcurrencyTraceError> {
        progress
            .validate_with_replay(authority)
            .map_err(|error| ConcurrencyTraceError::InvalidField(error.to_string()))?;
        let current = seal_counterexample_source_map_unchecked(authority, progress)?;
        if self != &current || !valid_sha256(&self.source_map_sha256) {
            return Err(ConcurrencyTraceError::InvalidField(
                "source map differs from current counterexample".into(),
            ));
        }
        if self.compute_sha256()? != self.source_map_sha256 {
            return Err(ConcurrencyTraceError::DigestMismatch("source_map"));
        }
        Ok(())
    }
}

fn seal_counterexample_source_map_unchecked(
    authority: &ConcurrencyAuthorityArtifact,
    progress: &BoundedProgressArtifact,
) -> Result<ConcurrencyCounterexampleSourceMapArtifact, ConcurrencyTraceError> {
    let counterexample = progress
        .counterexamples()
        .next()
        .ok_or(ConcurrencyTraceError::NoCounterexample)?;
    let mut artifact = ConcurrencyCounterexampleSourceMapArtifact {
        schema: CONCURRENCY_COUNTEREXAMPLE_SOURCE_MAP_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        progress_sha256: progress.progress_sha256.clone(),
        counterexample_kind: counterexample.kind,
        events: source_mapped_events(authority, &counterexample.event_trace)?,
        source_map_sha256: String::new(),
    };
    artifact.reseal()?;
    Ok(artifact)
}

pub fn seal_runtime_concurrency_trace(
    authority: &ConcurrencyAuthorityArtifact,
    engine: String,
    engine_version: String,
    scheduler_id: String,
    events: Vec<RuntimeConcurrencyEvent>,
) -> Result<ConcurrencyRuntimeTraceArtifact, ConcurrencyTraceError> {
    authority
        .validate()
        .map_err(|error| ConcurrencyTraceError::InvalidField(error.to_string()))?;
    let mut artifact = ConcurrencyRuntimeTraceArtifact {
        schema: CONCURRENCY_RUNTIME_TRACE_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        engine,
        engine_version,
        scheduler_id,
        events,
        trace_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate(authority)?;
    Ok(artifact)
}

impl ConcurrencyRuntimeTraceArtifact {
    fn compute_sha256(&self) -> Result<String, ConcurrencyTraceError> {
        digest(&(
            &self.schema,
            &self.authority_sha256,
            &self.engine,
            &self.engine_version,
            &self.scheduler_id,
            &self.events,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ConcurrencyTraceError> {
        self.trace_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(
        &self,
        authority: &ConcurrencyAuthorityArtifact,
    ) -> Result<(), ConcurrencyTraceError> {
        authority
            .validate()
            .map_err(|error| ConcurrencyTraceError::InvalidField(error.to_string()))?;
        let by_id = authority
            .events
            .iter()
            .map(|event| (event.id.as_str(), event))
            .collect::<BTreeMap<_, _>>();
        let mut seen = BTreeSet::new();
        if self.schema != CONCURRENCY_RUNTIME_TRACE_SCHEMA
            || self.authority_sha256 != authority.authority_sha256
            || self.engine.trim().is_empty()
            || self.engine_version.trim().is_empty()
            || self.scheduler_id.trim().is_empty()
            || self.events.is_empty()
            || !valid_sha256(&self.trace_sha256)
        {
            return Err(ConcurrencyTraceError::InvalidField(
                "runtime trace identity or digest is incomplete".into(),
            ));
        }
        for (sequence, event) in self.events.iter().enumerate() {
            let Some(authority_event) = by_id.get(event.authority_event_id.as_str()) else {
                return Err(ConcurrencyTraceError::InvalidField(
                    "runtime trace references an unknown authority event".into(),
                ));
            };
            if event.sequence != sequence as u64
                || authority_event.task_id != event.authority_task_id
                || authority_event.source_event_id != event.source_event_id
                || event.runtime_task_id.trim().is_empty()
                || event.phase.trim().is_empty()
                || !seen.insert(event.authority_event_id.as_str())
            {
                return Err(ConcurrencyTraceError::InvalidField(
                    "runtime event sequence or source mapping differs".into(),
                ));
            }
        }
        if self.compute_sha256()? != self.trace_sha256 {
            return Err(ConcurrencyTraceError::DigestMismatch("runtime_trace"));
        }
        Ok(())
    }
}

pub fn seal_concurrency_stress_evidence(
    authority: &ConcurrencyAuthorityArtifact,
    trace: &ConcurrencyRuntimeTraceArtifact,
    seed: u64,
    attempted_schedules: u64,
    completed_schedules: u64,
    observed_failures: u64,
) -> Result<ConcurrencyStressEvidenceArtifact, ConcurrencyTraceError> {
    trace.validate(authority)?;
    let mut artifact = ConcurrencyStressEvidenceArtifact {
        schema: CONCURRENCY_STRESS_EVIDENCE_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        runtime_trace_sha256: trace.trace_sha256.clone(),
        engine: trace.engine.clone(),
        seed,
        attempted_schedules,
        completed_schedules,
        observed_failures,
        assurance: "runtime_observed".into(),
        evidence_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate(authority, trace)?;
    Ok(artifact)
}

impl ConcurrencyStressEvidenceArtifact {
    fn compute_sha256(&self) -> Result<String, ConcurrencyTraceError> {
        digest(&(
            &self.schema,
            &self.authority_sha256,
            &self.runtime_trace_sha256,
            &self.engine,
            self.seed,
            self.attempted_schedules,
            self.completed_schedules,
            self.observed_failures,
            &self.assurance,
        ))
    }

    pub fn reseal(&mut self) -> Result<(), ConcurrencyTraceError> {
        self.evidence_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(
        &self,
        authority: &ConcurrencyAuthorityArtifact,
        trace: &ConcurrencyRuntimeTraceArtifact,
    ) -> Result<(), ConcurrencyTraceError> {
        trace.validate(authority)?;
        if self.schema != CONCURRENCY_STRESS_EVIDENCE_SCHEMA
            || self.authority_sha256 != authority.authority_sha256
            || self.runtime_trace_sha256 != trace.trace_sha256
            || self.engine != trace.engine
            || self.attempted_schedules == 0
            || self.completed_schedules > self.attempted_schedules
            || self.observed_failures > self.attempted_schedules
            || self.assurance != "runtime_observed"
            || !valid_sha256(&self.evidence_sha256)
        {
            return Err(ConcurrencyTraceError::InvalidField(
                "stress evidence identity, count, or assurance differs".into(),
            ));
        }
        if self.compute_sha256()? != self.evidence_sha256 {
            return Err(ConcurrencyTraceError::DigestMismatch("stress_evidence"));
        }
        Ok(())
    }
}

fn digest(value: &impl Serialize) -> Result<String, ConcurrencyTraceError> {
    canonical_json_sha256(value)
        .map_err(|error| ConcurrencyTraceError::Canonicalization(error.to_string()))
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
    use crate::concurrency_model::tests::{event, safe_events, seal};
    use crate::concurrency_model::{
        seal_concurrency_authority, ConcurrentEventKind, ConcurrentLock, ConcurrentTask,
        SharedLocation,
    };
    use crate::concurrency_progress::{explore_bounded_progress, SchedulerAssumption};
    use reml_analysis_model::semantic_query::ContractTarget;
    use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

    fn scheduler() -> SchedulerAssumption {
        SchedulerAssumption::default()
    }

    #[test]
    fn runtime_trace_and_stress_remain_observational() {
        let authority = seal(safe_events()).unwrap();
        let events = authority
            .events
            .iter()
            .enumerate()
            .map(|(sequence, event)| RuntimeConcurrencyEvent {
                sequence: sequence as u64,
                authority_event_id: event.id.clone(),
                authority_task_id: event.task_id.clone(),
                source_event_id: event.source_event_id.clone(),
                runtime_task_id: format!("runtime:{}", event.task_id),
                phase: "observed".into(),
            })
            .collect();
        let trace = seal_runtime_concurrency_trace(
            &authority,
            "interpreter".into(),
            "0.1".into(),
            "deterministic-sequential".into(),
            events,
        )
        .unwrap();
        let evidence =
            seal_concurrency_stress_evidence(&authority, &trace, 7, 100, 100, 0).unwrap();
        assert_eq!(evidence.assurance, "runtime_observed");
        let mut promoted = evidence;
        promoted.assurance = "progress_unbounded".into();
        promoted.reseal().unwrap();
        assert!(promoted.validate(&authority, &trace).is_err());
    }

    #[test]
    fn deadlock_trace_maps_to_exact_source_events() {
        let mut events = vec![
            event(
                "root",
                0,
                "spawn",
                ConcurrentEventKind::Spawn {
                    child_task_id: "child".into(),
                },
            ),
            event(
                "root",
                1,
                "root_lock_a",
                ConcurrentEventKind::Lock {
                    lock_id: "a".into(),
                },
            ),
            event(
                "root",
                2,
                "root_lock_b",
                ConcurrentEventKind::Lock {
                    lock_id: "b".into(),
                },
            ),
            event(
                "root",
                3,
                "root_unlock_b",
                ConcurrentEventKind::Unlock {
                    lock_id: "b".into(),
                },
            ),
            event(
                "root",
                4,
                "root_unlock_a",
                ConcurrentEventKind::Unlock {
                    lock_id: "a".into(),
                },
            ),
            event(
                "root",
                5,
                "join",
                ConcurrentEventKind::Join {
                    child_task_id: "child".into(),
                },
            ),
            event(
                "child",
                0,
                "child_lock_b",
                ConcurrentEventKind::Lock {
                    lock_id: "b".into(),
                },
            ),
            event(
                "child",
                1,
                "child_lock_a",
                ConcurrentEventKind::Lock {
                    lock_id: "a".into(),
                },
            ),
            event(
                "child",
                2,
                "child_unlock_a",
                ConcurrentEventKind::Unlock {
                    lock_id: "a".into(),
                },
            ),
            event(
                "child",
                3,
                "child_unlock_b",
                ConcurrentEventKind::Unlock {
                    lock_id: "b".into(),
                },
            ),
        ];
        for event in &mut events {
            event.held_lock_ids = match event.id.as_str() {
                "root_lock_b" | "root_unlock_a" => vec!["a".into()],
                "root_unlock_b" => vec!["a".into(), "b".into()],
                "child_lock_a" | "child_unlock_b" => vec!["b".into()],
                "child_unlock_a" => vec!["a".into(), "b".into()],
                _ => Vec::new(),
            };
        }
        let authority = seal_concurrency_authority(
            ContractTarget {
                definition: SemanticDefinitionIdentity {
                    package_id: "workspace".into(),
                    module_id: "Demo".into(),
                    def_id: "workspace::Demo::deadlock".into(),
                },
                semantic_target_sha256: "a".repeat(64),
            },
            "1".repeat(64),
            "2".repeat(64),
            "3".repeat(64),
            "4".repeat(64),
            32,
            vec![
                ConcurrentTask {
                    id: "child".into(),
                    parent_task_id: Some("root".into()),
                },
                ConcurrentTask {
                    id: "root".into(),
                    parent_task_id: None,
                },
            ],
            vec![SharedLocation {
                id: "guarded".into(),
                type_identity: "Unit".into(),
            }],
            Vec::new(),
            vec![
                ConcurrentLock {
                    id: "a".into(),
                    protected_locations: vec!["guarded".into()],
                },
                ConcurrentLock {
                    id: "b".into(),
                    protected_locations: vec!["guarded".into()],
                },
            ],
            events,
        )
        .unwrap();
        let progress = explore_bounded_progress(&authority, scheduler(), Vec::new()).unwrap();
        let mapping = seal_counterexample_source_map(&authority, &progress).unwrap();
        assert!(!mapping.events.is_empty());

        let mut stale = mapping;
        stale.events[0].source_event_id = "source:forged".into();
        stale.reseal().unwrap();
        assert!(stale.validate(&authority, &progress).is_err());
    }
}
