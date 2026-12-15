//! Separates bounded scheduling exploration from progress assurance for RCPS-8D.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::mem::size_of;
use std::rc::Rc;
use std::time::{Duration, Instant};

use reml_analysis_model::canonical_json::canonical_json_sha256;
use crate::concurrency_model::{ConcurrencyAuthorityArtifact, ConcurrentEventKind};

pub const BOUNDED_PROGRESS_SCHEMA: &str = "reml.bounded-progress/2";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FairnessKind {
    None,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SchedulerAssumption {
    pub scheduler_id: String,
    pub scheduler_version: String,
    pub fairness: FairnessKind,
    pub fairness_scope: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressRequest {
    pub id: String,
    pub request_event_id: String,
    pub terminal_event_ids: Vec<String>,
}

impl Default for SchedulerAssumption {
    fn default() -> Self {
        Self {
            scheduler_id: "reml-bounded-explorer".into(),
            scheduler_version: "2".into(),
            fairness: FairnessKind::None,
            fairness_scope: "finite_all_schedules".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExplorationLimits {
    pub time_limit_ms: Option<u64>,
    pub memory_limit_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplorationStop {
    TimeLimit,
    MemoryLimit,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterexampleKind {
    Deadlock,
    TerminalEventMissing,
    UnfinishedAtBound,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PendingTaskEvent {
    pub task_id: String,
    pub event_id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BoundedProgressCounterexample {
    pub kind: CounterexampleKind,
    pub pending_tasks: Vec<PendingTaskEvent>,
    pub pending_request_ids: Vec<String>,
    pub event_trace: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyStatus {
    NoCounterexampleWithinBound,
    Counterexample,
    ExplorationIncomplete,
    NotApplicable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressProperty {
    pub status: PropertyStatus,
    pub counterexamples: Vec<BoundedProgressCounterexample>,
}

impl ProgressProperty {
    fn summarize(
        counterexamples: Vec<BoundedProgressCounterexample>,
        incomplete: bool,
        applicable: bool,
    ) -> Self {
        let status = if !counterexamples.is_empty() {
            PropertyStatus::Counterexample
        } else if !applicable {
            PropertyStatus::NotApplicable
        } else if incomplete {
            PropertyStatus::ExplorationIncomplete
        } else {
            PropertyStatus::NoCounterexampleWithinBound
        };
        Self {
            status,
            counterexamples,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BoundedProgressArtifact {
    pub schema: String,
    pub authority_sha256: String,
    pub schedule_bound: u32,
    pub schedule_bound_unit: String,
    pub scheduler: SchedulerAssumption,
    pub assurance: String,
    pub limits: ExplorationLimits,
    pub stopped_by: Option<ExplorationStop>,
    pub explored_states: u64,
    pub terminal_states: u64,
    pub states_at_bound: u64,
    pub retained_bytes: u64,
    pub requests: Vec<ProgressRequest>,
    pub deadlock_freedom: ProgressProperty,
    pub response_within_bound: ProgressProperty,
    pub progress_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConcurrencyProgressError {
    InvalidField(String),
    DigestMismatch,
    Canonicalization(String),
}

impl fmt::Display for ConcurrencyProgressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "bounded progress is invalid: {message}")
            }
            Self::DigestMismatch => write!(formatter, "bounded progress digest mismatch"),
            Self::Canonicalization(message) => {
                write!(
                    formatter,
                    "bounded progress canonicalization failed: {message}"
                )
            }
        }
    }
}

impl std::error::Error for ConcurrencyProgressError {}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum RequestState {
    Unissued,
    Pending,
    Finished,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StateKey {
    positions: Vec<usize>,
    started: Vec<bool>,
    completed: Vec<bool>,
    lock_owners: Vec<Option<usize>>,
    channel_queues: Vec<Vec<usize>>,
    requests: Vec<RequestState>,
}

struct SearchNode {
    key: Rc<StateKey>,
    previous: Option<(usize, usize)>,
    depth: u32,
}

#[derive(Default)]
struct SearchStorage {
    nodes: Vec<SearchNode>,
    visited: BTreeSet<Rc<StateKey>>,
    bytes: u64,
}

impl SearchStorage {
    fn admit(
        &mut self,
        key: StateKey,
        previous: Option<(usize, usize)>,
        depth: u32,
        memory_limit: Option<u64>,
    ) -> Result<(), ExplorationStop> {
        if self.visited.contains(&key) {
            return Ok(());
        }
        let words = key.positions.len()
            + key.lock_owners.len() * 2
            + key.channel_queues.len() * 3
            + key.channel_queues.iter().map(Vec::len).sum::<usize>();
        let bytes = size_of::<SearchNode>()
            + size_of::<StateKey>()
            + (words + 8) * size_of::<usize>()
            + key.started.len()
            + key.completed.len()
            + key.requests.len() * size_of::<RequestState>();
        let total = self.bytes.saturating_add(bytes as u64);
        if memory_limit.is_some_and(|limit| total > limit) || self.nodes.try_reserve(1).is_err() {
            return Err(ExplorationStop::MemoryLimit);
        }
        let key = Rc::new(key);
        self.visited.insert(Rc::clone(&key));
        self.nodes.push(SearchNode {
            key,
            previous,
            depth,
        });
        self.bytes = total;
        Ok(())
    }

    fn trace(&self, mut node: usize, authority: &ConcurrencyAuthorityArtifact) -> Vec<String> {
        let mut trace = Vec::new();
        while let Some((previous, event)) = self.nodes[node].previous {
            trace.push(authority.events[event].id.clone());
            node = previous;
        }
        trace.reverse();
        trace
    }
}

struct Model<'a> {
    authority: &'a ConcurrencyAuthorityArtifact,
    task_index: BTreeMap<&'a str, usize>,
    lock_index: BTreeMap<&'a str, usize>,
    channel_index: BTreeMap<&'a str, usize>,
    events_by_task: Vec<Vec<usize>>,
    request_starts: Vec<Vec<usize>>,
    request_ends: Vec<Vec<usize>>,
}

impl<'a> Model<'a> {
    fn new(authority: &'a ConcurrencyAuthorityArtifact, requests: &[ProgressRequest]) -> Self {
        let task_index: BTreeMap<_, _> = authority
            .tasks
            .iter()
            .enumerate()
            .map(|(index, task)| (task.id.as_str(), index))
            .collect();
        let lock_index = authority
            .locks
            .iter()
            .enumerate()
            .map(|(index, lock)| (lock.id.as_str(), index))
            .collect();
        let channel_index = authority
            .channels
            .iter()
            .enumerate()
            .map(|(index, channel)| (channel.id.as_str(), index))
            .collect();
        let mut events_by_task = vec![Vec::new(); authority.tasks.len()];
        let mut request_starts = vec![Vec::new(); authority.events.len()];
        let mut request_ends = vec![Vec::new(); authority.events.len()];
        let mut event_index = BTreeMap::new();
        for (index, event) in authority.events.iter().enumerate() {
            events_by_task[task_index[event.task_id.as_str()]].push(index);
            event_index.insert(event.id.as_str(), index);
        }
        for (index, request) in requests.iter().enumerate() {
            request_starts[event_index[request.request_event_id.as_str()]].push(index);
            for terminal in &request.terminal_event_ids {
                request_ends[event_index[terminal.as_str()]].push(index);
            }
        }
        Self {
            authority,
            task_index,
            lock_index,
            channel_index,
            events_by_task,
            request_starts,
            request_ends,
        }
    }

    fn enabled(&self, key: &StateKey) -> Vec<usize> {
        enabled_tasks(
            self.authority,
            &self.events_by_task,
            key,
            &self.task_index,
            &self.lock_index,
            &self.channel_index,
        )
    }

    fn next(&self, key: &StateKey, task: usize) -> usize {
        self.events_by_task[task][key.positions[task]]
    }

    fn advance(&self, key: &StateKey, task: usize, event_index: usize) -> StateKey {
        let event = &self.authority.events[event_index];
        let mut next = key.clone();
        apply_event(
            event_index,
            event,
            task,
            &mut next,
            &self.task_index,
            &self.lock_index,
            &self.channel_index,
        );
        next.positions[task] += 1;
        if next.positions[task] == self.events_by_task[task].len() {
            next.completed[task] = true;
        }
        for index in &self.request_ends[event_index] {
            if next.requests[*index] == RequestState::Pending {
                next.requests[*index] = RequestState::Finished;
            }
        }
        for index in &self.request_starts[event_index] {
            next.requests[*index] = RequestState::Pending;
        }
        next
    }

    fn witness(
        &self,
        kind: CounterexampleKind,
        storage: &SearchStorage,
        node: usize,
        enabled: &[usize],
        requests: &[ProgressRequest],
    ) -> BoundedProgressCounterexample {
        let key = &storage.nodes[node].key;
        let pending_tasks = self
            .authority
            .tasks
            .iter()
            .enumerate()
            .filter(|(index, _)| key.started[*index] && !key.completed[*index])
            .map(|(index, task)| PendingTaskEvent {
                task_id: task.id.clone(),
                event_id: self.authority.events[self.next(key, index)].id.clone(),
                enabled: enabled.binary_search(&index).is_ok(),
            })
            .collect();
        let pending_request_ids = requests
            .iter()
            .zip(&key.requests)
            .filter(|(_, state)| **state == RequestState::Pending)
            .map(|(request, _)| request.id.clone())
            .collect();
        BoundedProgressCounterexample {
            kind,
            pending_tasks,
            pending_request_ids,
            event_trace: storage.trace(node, self.authority),
        }
    }
}

pub fn explore_bounded_progress(
    authority: &ConcurrencyAuthorityArtifact,
    scheduler: SchedulerAssumption,
    requests: Vec<ProgressRequest>,
) -> Result<BoundedProgressArtifact, ConcurrencyProgressError> {
    explore_with_limits(authority, scheduler, requests, ExplorationLimits::default())
}

pub fn explore_with_limits(
    authority: &ConcurrencyAuthorityArtifact,
    scheduler: SchedulerAssumption,
    requests: Vec<ProgressRequest>,
    limits: ExplorationLimits,
) -> Result<BoundedProgressArtifact, ConcurrencyProgressError> {
    explore(authority, scheduler, requests, limits, true)
}

fn explore(
    authority: &ConcurrencyAuthorityArtifact,
    scheduler: SchedulerAssumption,
    mut requests: Vec<ProgressRequest>,
    limits: ExplorationLimits,
    apply_time_limit: bool,
) -> Result<BoundedProgressArtifact, ConcurrencyProgressError> {
    authority
        .validate()
        .map_err(|error| ConcurrencyProgressError::InvalidField(error.to_string()))?;
    validate_scheduler(&scheduler)?;
    requests.sort_by(|left, right| left.id.cmp(&right.id));
    validate_requests(authority, &requests)?;
    let model = Model::new(authority, &requests);
    let mut started = vec![false; authority.tasks.len()];
    let root = authority
        .tasks
        .iter()
        .position(|task| task.parent_task_id.is_none())
        .expect("validated authority has one root");
    started[root] = true;
    let initial = StateKey {
        positions: vec![0; authority.tasks.len()],
        started,
        completed: vec![false; authority.tasks.len()],
        lock_owners: vec![None; authority.locks.len()],
        channel_queues: vec![Vec::new(); authority.channels.len()],
        requests: vec![RequestState::Unissued; requests.len()],
    };

    let started = Instant::now();
    let time_expired = || {
        apply_time_limit
            && limits
                .time_limit_ms
                .is_some_and(|limit| started.elapsed() >= Duration::from_millis(limit))
    };
    let mut storage = SearchStorage::default();
    let mut stopped_by = if time_expired() {
        Some(ExplorationStop::TimeLimit)
    } else {
        storage
            .admit(initial, None, 0, limits.memory_limit_bytes)
            .err()
    };
    let mut explored = 0;
    let mut terminal = 0;
    let mut at_bound = 0;
    let mut deadlock = None;
    let mut response = BTreeMap::new();

    while stopped_by.is_none() && explored < storage.nodes.len() {
        if time_expired() {
            stopped_by = Some(ExplorationStop::TimeLimit);
            break;
        }
        let index = explored;
        explored += 1;
        let depth = storage.nodes[index].depth;
        let key = Rc::clone(&storage.nodes[index].key);
        let pending_response = key.requests.contains(&RequestState::Pending);
        let enabled = model.enabled(&key);
        let kind = if key.completed.iter().all(|completed| *completed) {
            terminal += 1;
            Some(CounterexampleKind::TerminalEventMissing)
        } else if enabled.is_empty() {
            deadlock.get_or_insert_with(|| {
                model.witness(
                    CounterexampleKind::Deadlock,
                    &storage,
                    index,
                    &enabled,
                    &requests,
                )
            });
            Some(CounterexampleKind::Deadlock)
        } else if depth == authority.schedule_bound {
            at_bound += 1;
            Some(CounterexampleKind::UnfinishedAtBound)
        } else {
            None
        };
        if let Some(kind) = kind {
            if pending_response {
                response
                    .entry(kind)
                    .or_insert_with(|| model.witness(kind, &storage, index, &enabled, &requests));
            }
            continue;
        }
        for task in enabled {
            if time_expired() {
                stopped_by = Some(ExplorationStop::TimeLimit);
                break;
            }
            let event = model.next(&key, task);
            let next = model.advance(&key, task, event);
            if let Err(reason) = storage.admit(
                next,
                Some((index, event)),
                depth + 1,
                limits.memory_limit_bytes,
            ) {
                stopped_by = Some(reason);
                break;
            }
        }
    }

    let mut artifact = BoundedProgressArtifact {
        schema: BOUNDED_PROGRESS_SCHEMA.into(),
        authority_sha256: authority.authority_sha256.clone(),
        schedule_bound: authority.schedule_bound,
        schedule_bound_unit: "events".into(),
        scheduler,
        assurance: "bounded_model_checked".into(),
        limits,
        stopped_by,
        explored_states: explored as u64,
        terminal_states: terminal,
        states_at_bound: at_bound,
        retained_bytes: storage.bytes,
        deadlock_freedom: ProgressProperty::summarize(
            deadlock.into_iter().collect(),
            stopped_by.is_some(),
            true,
        ),
        response_within_bound: ProgressProperty::summarize(
            response.into_values().collect(),
            stopped_by.is_some(),
            !requests.is_empty(),
        ),
        requests,
        progress_sha256: String::new(),
    };
    artifact.reseal()?;
    Ok(artifact)
}

impl BoundedProgressArtifact {
    fn compute_sha256(&self) -> Result<String, ConcurrencyProgressError> {
        let mut artifact = self.clone();
        artifact.progress_sha256.clear();
        canonical_json_sha256(&artifact)
            .map_err(|error| ConcurrencyProgressError::Canonicalization(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), ConcurrencyProgressError> {
        self.progress_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn counterexamples(&self) -> impl Iterator<Item = &BoundedProgressCounterexample> {
        self.deadlock_freedom
            .counterexamples
            .iter()
            .chain(&self.response_within_bound.counterexamples)
    }

    pub fn validate(
        &self,
        authority: &ConcurrencyAuthorityArtifact,
    ) -> Result<(), ConcurrencyProgressError> {
        authority
            .validate()
            .map_err(|error| ConcurrencyProgressError::InvalidField(error.to_string()))?;
        validate_scheduler(&self.scheduler)?;
        validate_requests(authority, &self.requests)?;
        let incomplete = self.stopped_by.is_some();
        if self.schema != BOUNDED_PROGRESS_SCHEMA
            || self.authority_sha256 != authority.authority_sha256
            || self.schedule_bound != authority.schedule_bound
            || self.schedule_bound_unit != "events"
            || self.assurance != "bounded_model_checked"
            || self.terminal_states.saturating_add(self.states_at_bound) > self.explored_states
            || (self.explored_states == 0 && !incomplete)
            || self
                .deadlock_freedom
                .counterexamples
                .iter()
                .any(|witness| witness.kind != CounterexampleKind::Deadlock)
            || self
                .response_within_bound
                .counterexamples
                .iter()
                .any(|witness| witness.pending_request_ids.is_empty())
            || self.deadlock_freedom
                != ProgressProperty::summarize(
                    self.deadlock_freedom.counterexamples.clone(),
                    incomplete,
                    true,
                )
            || self.response_within_bound
                != ProgressProperty::summarize(
                    self.response_within_bound.counterexamples.clone(),
                    incomplete,
                    !self.requests.is_empty(),
                )
            || !valid_sha256(&self.progress_sha256)
        {
            return Err(ConcurrencyProgressError::InvalidField(
                "progress identity, assurance, or property result differs".into(),
            ));
        }
        if self.compute_sha256()? != self.progress_sha256 {
            return Err(ConcurrencyProgressError::DigestMismatch);
        }
        Ok(())
    }

    pub fn validate_with_replay(
        &self,
        authority: &ConcurrencyAuthorityArtifact,
    ) -> Result<(), ConcurrencyProgressError> {
        self.validate(authority)?;
        if self.stopped_by == Some(ExplorationStop::TimeLimit) {
            return Err(ConcurrencyProgressError::InvalidField(
                "elapsed-time interruption cannot be deterministically replayed".into(),
            ));
        }
        let current = explore(
            authority,
            self.scheduler.clone(),
            self.requests.clone(),
            self.limits,
            false,
        )?;
        if self != &current {
            return Err(ConcurrencyProgressError::InvalidField(
                "bounded progress differs from deterministic replay".into(),
            ));
        }
        Ok(())
    }
}

fn enabled_tasks(
    authority: &ConcurrencyAuthorityArtifact,
    events_by_task: &[Vec<usize>],
    state: &StateKey,
    task_index: &BTreeMap<&str, usize>,
    lock_index: &BTreeMap<&str, usize>,
    channel_index: &BTreeMap<&str, usize>,
) -> Vec<usize> {
    (0..events_by_task.len())
        .filter(|task| {
            if !state.started[*task]
                || state.completed[*task]
                || state.positions[*task] >= events_by_task[*task].len()
            {
                return false;
            }
            let event = &authority.events[events_by_task[*task][state.positions[*task]]];
            match &event.kind {
                ConcurrentEventKind::Join { child_task_id } => {
                    state.completed[task_index[child_task_id.as_str()]]
                }
                ConcurrentEventKind::Lock { lock_id } => {
                    state.lock_owners[lock_index[lock_id.as_str()]].is_none()
                }
                ConcurrentEventKind::Unlock { lock_id } => {
                    state.lock_owners[lock_index[lock_id.as_str()]] == Some(*task)
                }
                ConcurrentEventKind::Send { channel_id, .. } => {
                    let channel = channel_index[channel_id.as_str()];
                    state.channel_queues[channel].len()
                        < authority.channels[channel].capacity as usize
                }
                ConcurrentEventKind::Receive {
                    channel_id,
                    message_id,
                    ..
                } => state.channel_queues[channel_index[channel_id.as_str()]]
                    .first()
                    .is_some_and(|sent| {
                        matches!(
                            &authority.events[*sent].kind,
                            ConcurrentEventKind::Send { message_id: sent, .. } if sent == message_id
                        )
                    }),
                _ => true,
            }
        })
        .collect()
}

fn apply_event(
    event_index: usize,
    event: &crate::concurrency_model::ConcurrentEvent,
    task: usize,
    state: &mut StateKey,
    task_index: &BTreeMap<&str, usize>,
    lock_index: &BTreeMap<&str, usize>,
    channel_index: &BTreeMap<&str, usize>,
) {
    match &event.kind {
        ConcurrentEventKind::Spawn { child_task_id } => {
            state.started[task_index[child_task_id.as_str()]] = true;
        }
        ConcurrentEventKind::Lock { lock_id } => {
            state.lock_owners[lock_index[lock_id.as_str()]] = Some(task);
        }
        ConcurrentEventKind::Unlock { lock_id } => {
            state.lock_owners[lock_index[lock_id.as_str()]] = None;
        }
        ConcurrentEventKind::Send { channel_id, .. } => {
            state.channel_queues[channel_index[channel_id.as_str()]].push(event_index);
        }
        ConcurrentEventKind::Receive { channel_id, .. } => {
            state.channel_queues[channel_index[channel_id.as_str()]].remove(0);
        }
        ConcurrentEventKind::Cancel { target_task_id } => {
            let target = task_index[target_task_id.as_str()];
            state.started[target] = true;
            state.completed[target] = true;
        }
        _ => {}
    }
}

fn validate_scheduler(scheduler: &SchedulerAssumption) -> Result<(), ConcurrencyProgressError> {
    if scheduler != &SchedulerAssumption::default() {
        return Err(ConcurrencyProgressError::InvalidField(
            "scheduler identity, version, or fairness differs from the bounded explorer".into(),
        ));
    }
    Ok(())
}

fn validate_requests(
    authority: &ConcurrencyAuthorityArtifact,
    requests: &[ProgressRequest],
) -> Result<(), ConcurrencyProgressError> {
    let events = authority
        .events
        .iter()
        .map(|event| event.id.as_str())
        .collect::<BTreeSet<_>>();
    if requests.windows(2).any(|pair| pair[0].id >= pair[1].id)
        || requests.iter().any(|request| {
            request.id.is_empty()
                || !events.contains(request.request_event_id.as_str())
                || request.terminal_event_ids.is_empty()
                || request
                    .terminal_event_ids
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || request.terminal_event_ids.iter().any(|event| {
                    event == &request.request_event_id || !events.contains(event.as_str())
                })
        })
    {
        return Err(ConcurrencyProgressError::InvalidField(
            "progress request identity or terminal set is invalid".into(),
        ));
    }
    Ok(())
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
        seal_concurrency_authority, ConcurrentLock, ConcurrentTask, SharedLocation,
    };
    use reml_analysis_model::semantic_query::ContractTarget;
    use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

    fn scheduler() -> SchedulerAssumption {
        SchedulerAssumption::default()
    }

    #[test]
    fn safe_model_terminates_under_every_bounded_schedule() {
        let authority = seal(safe_events()).unwrap();
        let progress = explore_bounded_progress(
            &authority,
            scheduler(),
            vec![ProgressRequest {
                id: "request:job".into(),
                request_event_id: "send".into(),
                terminal_event_ids: vec!["recv".into()],
            }],
        )
        .unwrap();
        assert_eq!(
            progress.deadlock_freedom.status,
            PropertyStatus::NoCounterexampleWithinBound
        );
        assert_eq!(
            progress.response_within_bound.status,
            PropertyStatus::NoCounterexampleWithinBound
        );
        assert!(progress.terminal_states > 0);
        assert!(progress.counterexamples().next().is_none());
        progress.validate_with_replay(&authority).unwrap();

        let mut forged = progress;
        forged.explored_states += 1;
        forged.reseal().unwrap();
        assert!(forged.validate_with_replay(&authority).is_err());
    }

    #[test]
    fn memory_cutoff_keeps_unresolved_properties_and_can_be_replayed() {
        let authority = seal(safe_events()).unwrap();
        let requests = vec![ProgressRequest {
            id: "request:job".into(),
            request_event_id: "send".into(),
            terminal_event_ids: vec!["recv".into()],
        }];
        let full = explore_bounded_progress(&authority, scheduler(), requests.clone()).unwrap();
        let partial = explore_with_limits(
            &authority,
            scheduler(),
            requests,
            ExplorationLimits {
                time_limit_ms: None,
                memory_limit_bytes: Some(full.retained_bytes / 2),
            },
        )
        .unwrap();
        assert_eq!(partial.stopped_by, Some(ExplorationStop::MemoryLimit));
        assert!(partial.explored_states > 0 && partial.explored_states < full.explored_states);
        assert_eq!(
            partial.deadlock_freedom.status,
            PropertyStatus::ExplorationIncomplete
        );
        assert_eq!(
            partial.response_within_bound.status,
            PropertyStatus::ExplorationIncomplete
        );
        partial.validate_with_replay(&authority).unwrap();
    }

    #[test]
    fn opposing_lock_order_produces_bounded_deadlock_trace() {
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
            3,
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
        let progress = explore_bounded_progress(
            &authority,
            scheduler(),
            vec![ProgressRequest {
                id: "child".into(),
                request_event_id: "spawn".into(),
                terminal_event_ids: vec!["join".into()],
            }],
        )
        .unwrap();
        assert_eq!(
            progress.deadlock_freedom.status,
            PropertyStatus::Counterexample
        );
        assert_eq!(
            progress.response_within_bound.status,
            PropertyStatus::Counterexample
        );
        let deadlock = &progress.deadlock_freedom.counterexamples[0];
        assert_eq!(deadlock.kind, CounterexampleKind::Deadlock);
        assert_eq!(deadlock.event_trace.len(), 3);
        assert_eq!(
            progress
                .response_within_bound
                .counterexamples
                .iter()
                .map(|witness| witness.kind)
                .collect::<Vec<_>>(),
            vec![
                CounterexampleKind::Deadlock,
                CounterexampleKind::UnfinishedAtBound
            ]
        );
        progress.validate_with_replay(&authority).unwrap();
    }
}
