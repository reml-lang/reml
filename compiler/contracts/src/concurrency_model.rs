//! Authority for bounded concurrent events, races, and ownership transfers in RCPS-8B.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use reml_analysis_model::canonical_json::canonical_json_sha256;
use reml_analysis_model::semantic_query::ContractTarget;

pub const CONCURRENCY_AUTHORITY_SCHEMA: &str = "reml.concurrency-authority/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrentTask {
    pub id: String,
    pub parent_task_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SharedLocation {
    pub id: String,
    pub type_identity: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrentChannel {
    pub id: String,
    pub payload_type: String,
    pub capacity: u32,
    pub linear_payload: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrentLock {
    pub id: String,
    pub protected_locations: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConcurrentEventKind {
    Spawn {
        child_task_id: String,
    },
    Join {
        child_task_id: String,
    },
    Read {
        location_id: String,
    },
    Write {
        location_id: String,
    },
    Send {
        channel_id: String,
        message_id: String,
        transferred_resource: Option<String>,
    },
    Receive {
        channel_id: String,
        message_id: String,
        received_resource: Option<String>,
    },
    Lock {
        lock_id: String,
    },
    Unlock {
        lock_id: String,
    },
    Cancel {
        target_task_id: String,
    },
    Complete,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrentEvent {
    pub id: String,
    pub task_id: String,
    pub ordinal: u32,
    pub source_event_id: String,
    pub kind: ConcurrentEventKind,
    #[serde(default)]
    pub held_lock_ids: Vec<String>,
    #[serde(default)]
    pub resource_uses: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConcurrencyAuthorityArtifact {
    pub schema: String,
    pub target: ContractTarget,
    pub source_sha256: String,
    pub typed_sha256: String,
    pub mir_sha256: String,
    pub dependency_closure_sha256: String,
    pub schedule_bound: u32,
    pub tasks: Vec<ConcurrentTask>,
    pub locations: Vec<SharedLocation>,
    pub channels: Vec<ConcurrentChannel>,
    pub locks: Vec<ConcurrentLock>,
    pub events: Vec<ConcurrentEvent>,
    #[serde(default)]
    pub authority_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConcurrencyModelError {
    InvalidField(String),
    DataRace { left: String, right: String },
    UseAfterTransfer { event_id: String, resource: String },
    ProtocolViolation(String),
    DigestMismatch,
    Canonicalization(String),
}

impl fmt::Display for ConcurrencyModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => {
                write!(formatter, "concurrency model is invalid: {message}")
            }
            Self::DataRace { left, right } => {
                write!(formatter, "concurrent conflicting access: {left} / {right}")
            }
            Self::UseAfterTransfer { event_id, resource } => {
                write!(
                    formatter,
                    "resource used after transfer: {resource} at {event_id}"
                )
            }
            Self::ProtocolViolation(message) => {
                write!(formatter, "concurrency protocol violation: {message}")
            }
            Self::DigestMismatch => write!(formatter, "concurrency authority digest mismatch"),
            Self::Canonicalization(message) => {
                write!(
                    formatter,
                    "concurrency authority canonicalization failed: {message}"
                )
            }
        }
    }
}

impl std::error::Error for ConcurrencyModelError {}

#[allow(clippy::too_many_arguments)]
pub fn seal_concurrency_authority(
    target: ContractTarget,
    source_sha256: String,
    typed_sha256: String,
    mir_sha256: String,
    dependency_closure_sha256: String,
    schedule_bound: u32,
    mut tasks: Vec<ConcurrentTask>,
    mut locations: Vec<SharedLocation>,
    mut channels: Vec<ConcurrentChannel>,
    mut locks: Vec<ConcurrentLock>,
    mut events: Vec<ConcurrentEvent>,
) -> Result<ConcurrencyAuthorityArtifact, ConcurrencyModelError> {
    tasks.sort_by(|left, right| left.id.cmp(&right.id));
    locations.sort_by(|left, right| left.id.cmp(&right.id));
    channels.sort_by(|left, right| left.id.cmp(&right.id));
    locks.sort_by(|left, right| left.id.cmp(&right.id));
    for lock in &mut locks {
        lock.protected_locations.sort();
        lock.protected_locations.dedup();
    }
    events.sort_by(|left, right| {
        (&left.task_id, left.ordinal, &left.id).cmp(&(&right.task_id, right.ordinal, &right.id))
    });
    for event in &mut events {
        event.held_lock_ids.sort();
        event.held_lock_ids.dedup();
        event.resource_uses.sort();
        event.resource_uses.dedup();
    }
    let mut artifact = ConcurrencyAuthorityArtifact {
        schema: CONCURRENCY_AUTHORITY_SCHEMA.into(),
        target,
        source_sha256,
        typed_sha256,
        mir_sha256,
        dependency_closure_sha256,
        schedule_bound,
        tasks,
        locations,
        channels,
        locks,
        events,
        authority_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate()?;
    Ok(artifact)
}

impl ConcurrencyAuthorityArtifact {
    fn compute_sha256(&self) -> Result<String, ConcurrencyModelError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.target,
            &self.source_sha256,
            &self.typed_sha256,
            &self.mir_sha256,
            &self.dependency_closure_sha256,
            self.schedule_bound,
            &self.tasks,
            &self.locations,
            &self.channels,
            &self.locks,
            &self.events,
        ))
        .map_err(|error| ConcurrencyModelError::Canonicalization(error.to_string()))
    }

    pub fn reseal(&mut self) -> Result<(), ConcurrencyModelError> {
        self.authority_sha256 = self.compute_sha256()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ConcurrencyModelError> {
        if self.schema != CONCURRENCY_AUTHORITY_SCHEMA
            || self.target.definition.def_id.is_empty()
            || self.schedule_bound == 0
            || self.tasks.is_empty()
            || self.events.is_empty()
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
            || !sorted_unique(self.tasks.iter().map(|item| item.id.as_str()))
            || !sorted_unique_or_empty(self.locations.iter().map(|item| item.id.as_str()))
            || !sorted_unique_or_empty(self.channels.iter().map(|item| item.id.as_str()))
            || !sorted_unique_or_empty(self.locks.iter().map(|item| item.id.as_str()))
        {
            return Err(ConcurrencyModelError::InvalidField(
                "identity, digest, bound, or declaration order".into(),
            ));
        }
        if self.compute_sha256()? != self.authority_sha256 {
            return Err(ConcurrencyModelError::DigestMismatch);
        }
        self.validate_declarations()?;
        let graph = self.validate_events_and_build_happens_before()?;
        self.validate_race_freedom(&graph)?;
        self.validate_transfers()?;
        Ok(())
    }

    fn validate_declarations(&self) -> Result<(), ConcurrencyModelError> {
        let task_ids = self
            .tasks
            .iter()
            .map(|task| task.id.as_str())
            .collect::<BTreeSet<_>>();
        let roots = self
            .tasks
            .iter()
            .filter(|task| task.parent_task_id.is_none())
            .count();
        if roots != 1
            || self.tasks.iter().any(|task| {
                task.id.is_empty()
                    || task
                        .parent_task_id
                        .as_deref()
                        .is_some_and(|parent| parent == task.id || !task_ids.contains(parent))
            })
            || self
                .locations
                .iter()
                .any(|location| location.id.is_empty() || location.type_identity.trim().is_empty())
            || self.channels.iter().any(|channel| {
                channel.id.is_empty()
                    || channel.payload_type.trim().is_empty()
                    || channel.capacity == 0
            })
        {
            return Err(ConcurrencyModelError::InvalidField(
                "task tree, location, or channel declaration".into(),
            ));
        }
        let locations = self
            .locations
            .iter()
            .map(|location| location.id.as_str())
            .collect::<BTreeSet<_>>();
        for lock in &self.locks {
            if lock.id.is_empty()
                || lock.protected_locations.is_empty()
                || !sorted_unique(lock.protected_locations.iter().map(String::as_str))
                || lock
                    .protected_locations
                    .iter()
                    .any(|location| !locations.contains(location.as_str()))
            {
                return Err(ConcurrencyModelError::InvalidField(format!(
                    "lock declaration is incomplete: {}",
                    lock.id
                )));
            }
        }
        Ok(())
    }

    fn validate_events_and_build_happens_before(
        &self,
    ) -> Result<Vec<Vec<usize>>, ConcurrencyModelError> {
        let task_ids = self
            .tasks
            .iter()
            .map(|task| task.id.as_str())
            .collect::<BTreeSet<_>>();
        let location_ids = self
            .locations
            .iter()
            .map(|item| item.id.as_str())
            .collect::<BTreeSet<_>>();
        let channel_ids = self
            .channels
            .iter()
            .map(|item| item.id.as_str())
            .collect::<BTreeSet<_>>();
        let lock_ids = self
            .locks
            .iter()
            .map(|item| item.id.as_str())
            .collect::<BTreeSet<_>>();
        let mut event_ids = BTreeSet::new();
        let mut by_task = BTreeMap::<&str, Vec<usize>>::new();
        for (index, event) in self.events.iter().enumerate() {
            if event.id.is_empty()
                || event.source_event_id.is_empty()
                || !event_ids.insert(event.id.as_str())
                || !task_ids.contains(event.task_id.as_str())
                || !sorted_unique_or_empty(event.held_lock_ids.iter().map(String::as_str))
                || !sorted_unique_or_empty(event.resource_uses.iter().map(String::as_str))
                || event
                    .held_lock_ids
                    .iter()
                    .any(|lock| !lock_ids.contains(lock.as_str()))
            {
                return Err(ConcurrencyModelError::InvalidField(format!(
                    "event identity or owner is invalid: {}",
                    event.id
                )));
            }
            validate_event_references(event, &task_ids, &location_ids, &channel_ids, &lock_ids)?;
            by_task.entry(&event.task_id).or_default().push(index);
        }
        if by_task.len() != self.tasks.len() {
            return Err(ConcurrencyModelError::InvalidField(
                "every task must have at least one event".into(),
            ));
        }
        let mut graph = vec![Vec::new(); self.events.len()];
        for indices in by_task.values() {
            for (expected, index) in indices.iter().enumerate() {
                if self.events[*index].ordinal != u32::try_from(expected).unwrap_or(u32::MAX) {
                    return Err(ConcurrencyModelError::InvalidField(format!(
                        "task event ordinals are not contiguous: {}",
                        self.events[*index].task_id
                    )));
                }
            }
            for pair in indices.windows(2) {
                graph[pair[0]].push(pair[1]);
            }
            self.validate_lock_trace(indices)?;
        }
        let first = by_task
            .iter()
            .map(|(task, events)| (*task, events[0]))
            .collect::<BTreeMap<_, _>>();
        let last = by_task
            .iter()
            .map(|(task, events)| (*task, *events.last().expect("task events are non-empty")))
            .collect::<BTreeMap<_, _>>();
        let mut spawned = BTreeSet::new();
        for (index, event) in self.events.iter().enumerate() {
            match &event.kind {
                ConcurrentEventKind::Spawn { child_task_id } => {
                    let child = self
                        .tasks
                        .iter()
                        .find(|task| task.id == *child_task_id)
                        .ok_or_else(|| {
                            ConcurrencyModelError::ProtocolViolation("unknown spawn child".into())
                        })?;
                    if child.parent_task_id.as_deref() != Some(event.task_id.as_str())
                        || !spawned.insert(child_task_id.as_str())
                    {
                        return Err(ConcurrencyModelError::ProtocolViolation(format!(
                            "spawn parent or uniqueness differs: {child_task_id}"
                        )));
                    }
                    graph[index].push(first[child_task_id.as_str()]);
                }
                ConcurrentEventKind::Join { child_task_id } => {
                    graph[last[child_task_id.as_str()]].push(index);
                }
                _ => {}
            }
        }
        if self
            .tasks
            .iter()
            .filter(|task| task.parent_task_id.is_some())
            .any(|task| !spawned.contains(task.id.as_str()))
        {
            return Err(ConcurrencyModelError::ProtocolViolation(
                "child task lacks exactly one spawn event".into(),
            ));
        }
        let mut sends = BTreeMap::new();
        let mut receives = BTreeMap::new();
        for (index, event) in self.events.iter().enumerate() {
            match &event.kind {
                ConcurrentEventKind::Send {
                    channel_id,
                    message_id,
                    transferred_resource,
                } => {
                    if sends
                        .insert(
                            message_id.as_str(),
                            (index, channel_id.as_str(), transferred_resource.as_deref()),
                        )
                        .is_some()
                    {
                        return Err(ConcurrencyModelError::ProtocolViolation(format!(
                            "duplicate send message: {message_id}"
                        )));
                    }
                }
                ConcurrentEventKind::Receive {
                    channel_id,
                    message_id,
                    received_resource,
                } => {
                    if receives
                        .insert(
                            message_id.as_str(),
                            (index, channel_id.as_str(), received_resource.as_deref()),
                        )
                        .is_some()
                    {
                        return Err(ConcurrencyModelError::ProtocolViolation(format!(
                            "duplicate receive message: {message_id}"
                        )));
                    }
                }
                _ => {}
            }
        }
        if sends.len() != receives.len() {
            return Err(ConcurrencyModelError::ProtocolViolation(
                "send / receive message sets differ".into(),
            ));
        }
        for (message, (send, send_channel, sent_resource)) in sends {
            let Some((receive, receive_channel, received_resource)) = receives.get(message) else {
                return Err(ConcurrencyModelError::ProtocolViolation(format!(
                    "message is never received: {message}"
                )));
            };
            if send_channel != *receive_channel || sent_resource != *received_resource {
                return Err(ConcurrencyModelError::ProtocolViolation(format!(
                    "message channel or resource differs: {message}"
                )));
            }
            graph[send].push(*receive);
        }
        Ok(graph)
    }

    fn validate_lock_trace(&self, indices: &[usize]) -> Result<(), ConcurrencyModelError> {
        let mut held = BTreeSet::new();
        for index in indices {
            let event = &self.events[*index];
            if event
                .held_lock_ids
                .iter()
                .map(String::as_str)
                .ne(held.iter().copied())
            {
                return Err(ConcurrencyModelError::ProtocolViolation(format!(
                    "declared lockset differs before event: {}",
                    event.id
                )));
            }
            match &event.kind {
                ConcurrentEventKind::Lock { lock_id } if !held.insert(lock_id.as_str()) => {
                    return Err(ConcurrencyModelError::ProtocolViolation(format!(
                        "lock is reentrant or duplicated: {lock_id}"
                    )))
                }
                ConcurrentEventKind::Unlock { lock_id } if !held.remove(lock_id.as_str()) => {
                    return Err(ConcurrencyModelError::ProtocolViolation(format!(
                        "unlock without ownership: {lock_id}"
                    )))
                }
                _ => {}
            }
        }
        if !held.is_empty() {
            return Err(ConcurrencyModelError::ProtocolViolation(
                "task completes with a held lock".into(),
            ));
        }
        Ok(())
    }

    fn validate_race_freedom(&self, graph: &[Vec<usize>]) -> Result<(), ConcurrencyModelError> {
        for left in 0..self.events.len() {
            let Some((left_location, left_write)) = access(&self.events[left].kind) else {
                continue;
            };
            for right in left + 1..self.events.len() {
                let Some((right_location, right_write)) = access(&self.events[right].kind) else {
                    continue;
                };
                if self.events[left].task_id == self.events[right].task_id
                    || left_location != right_location
                    || (!left_write && !right_write)
                    || self.share_protecting_lock(
                        &self.events[left],
                        &self.events[right],
                        left_location,
                    )
                    || reachable(graph, left, right)
                    || reachable(graph, right, left)
                {
                    continue;
                }
                return Err(ConcurrencyModelError::DataRace {
                    left: self.events[left].id.clone(),
                    right: self.events[right].id.clone(),
                });
            }
        }
        Ok(())
    }

    fn share_protecting_lock(
        &self,
        left: &ConcurrentEvent,
        right: &ConcurrentEvent,
        location: &str,
    ) -> bool {
        left.held_lock_ids.iter().any(|lock_id| {
            right.held_lock_ids.binary_search(lock_id).is_ok()
                && self.locks.iter().any(|lock| {
                    lock.id == *lock_id
                        && lock
                            .protected_locations
                            .binary_search_by(|candidate| candidate.as_str().cmp(location))
                            .is_ok()
                })
        })
    }

    fn validate_transfers(&self) -> Result<(), ConcurrencyModelError> {
        let channels = self
            .channels
            .iter()
            .map(|channel| (channel.id.as_str(), channel))
            .collect::<BTreeMap<_, _>>();
        let mut transferred = BTreeMap::<(&str, &str), &str>::new();
        for event in &self.events {
            for resource in &event.resource_uses {
                if transferred.contains_key(&(event.task_id.as_str(), resource.as_str())) {
                    return Err(ConcurrencyModelError::UseAfterTransfer {
                        event_id: event.id.clone(),
                        resource: resource.clone(),
                    });
                }
            }
            if let ConcurrentEventKind::Send {
                channel_id,
                transferred_resource: Some(resource),
                ..
            } = &event.kind
            {
                if !channels[channel_id.as_str()].linear_payload
                    || transferred
                        .insert(
                            (event.task_id.as_str(), resource.as_str()),
                            event.id.as_str(),
                        )
                        .is_some()
                {
                    return Err(ConcurrencyModelError::ProtocolViolation(format!(
                        "resource transfer is duplicate or channel is non-linear: {resource}"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn validate_event_references<'a>(
    event: &ConcurrentEvent,
    tasks: &BTreeSet<&'a str>,
    locations: &BTreeSet<&'a str>,
    channels: &BTreeSet<&'a str>,
    locks: &BTreeSet<&'a str>,
) -> Result<(), ConcurrencyModelError> {
    let valid = match &event.kind {
        ConcurrentEventKind::Spawn { child_task_id }
        | ConcurrentEventKind::Join { child_task_id } => tasks.contains(child_task_id.as_str()),
        ConcurrentEventKind::Read { location_id } | ConcurrentEventKind::Write { location_id } => {
            locations.contains(location_id.as_str())
        }
        ConcurrentEventKind::Send {
            channel_id,
            message_id,
            ..
        }
        | ConcurrentEventKind::Receive {
            channel_id,
            message_id,
            ..
        } => channels.contains(channel_id.as_str()) && !message_id.is_empty(),
        ConcurrentEventKind::Lock { lock_id } | ConcurrentEventKind::Unlock { lock_id } => {
            locks.contains(lock_id.as_str())
        }
        ConcurrentEventKind::Cancel { target_task_id } => tasks.contains(target_task_id.as_str()),
        ConcurrentEventKind::Complete => true,
    };
    if valid {
        Ok(())
    } else {
        Err(ConcurrencyModelError::InvalidField(format!(
            "event references an unknown declaration: {}",
            event.id
        )))
    }
}

fn access(kind: &ConcurrentEventKind) -> Option<(&str, bool)> {
    match kind {
        ConcurrentEventKind::Read { location_id } => Some((location_id, false)),
        ConcurrentEventKind::Write { location_id } => Some((location_id, true)),
        _ => None,
    }
}

fn reachable(graph: &[Vec<usize>], source: usize, target: usize) -> bool {
    let mut queue = VecDeque::from([source]);
    let mut visited = vec![false; graph.len()];
    while let Some(node) = queue.pop_front() {
        if node == target {
            return true;
        }
        if visited[node] {
            continue;
        }
        visited[node] = true;
        queue.extend(graph[node].iter().copied());
    }
    false
}

fn sorted_unique<'a>(values: impl Iterator<Item = &'a str>) -> bool {
    let values = values.collect::<Vec<_>>();
    !values.is_empty()
        && values.iter().all(|value| !value.is_empty())
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

fn sorted_unique_or_empty<'a>(values: impl Iterator<Item = &'a str>) -> bool {
    let values = values.collect::<Vec<_>>();
    values.iter().all(|value| !value.is_empty()) && values.windows(2).all(|pair| pair[0] < pair[1])
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

    pub(crate) fn event(
        task: &str,
        ordinal: u32,
        id: &str,
        kind: ConcurrentEventKind,
    ) -> ConcurrentEvent {
        ConcurrentEvent {
            id: id.into(),
            task_id: task.into(),
            ordinal,
            source_event_id: format!("source:{id}"),
            kind,
            held_lock_ids: Vec::new(),
            resource_uses: Vec::new(),
        }
    }

    pub(crate) fn seal(
        events: Vec<ConcurrentEvent>,
    ) -> Result<ConcurrencyAuthorityArtifact, ConcurrencyModelError> {
        seal_concurrency_authority(
            ContractTarget {
                definition: SemanticDefinitionIdentity {
                    package_id: "workspace".into(),
                    module_id: "Demo".into(),
                    def_id: "workspace::Demo::concurrent".into(),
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
                id: "counter".into(),
                type_identity: "Int64".into(),
            }],
            vec![ConcurrentChannel {
                id: "jobs".into(),
                payload_type: "Job".into(),
                capacity: 1,
                linear_payload: true,
            }],
            vec![ConcurrentLock {
                id: "counter_lock".into(),
                protected_locations: vec!["counter".into()],
            }],
            events,
        )
    }

    pub(crate) fn safe_events() -> Vec<ConcurrentEvent> {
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
                "root_lock",
                ConcurrentEventKind::Lock {
                    lock_id: "counter_lock".into(),
                },
            ),
            event(
                "root",
                2,
                "root_write",
                ConcurrentEventKind::Write {
                    location_id: "counter".into(),
                },
            ),
            event(
                "root",
                3,
                "root_unlock",
                ConcurrentEventKind::Unlock {
                    lock_id: "counter_lock".into(),
                },
            ),
            event(
                "root",
                4,
                "send",
                ConcurrentEventKind::Send {
                    channel_id: "jobs".into(),
                    message_id: "message:1".into(),
                    transferred_resource: Some("job:1".into()),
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
            event("root", 6, "root_done", ConcurrentEventKind::Complete),
            event(
                "child",
                0,
                "child_lock",
                ConcurrentEventKind::Lock {
                    lock_id: "counter_lock".into(),
                },
            ),
            event(
                "child",
                1,
                "child_read",
                ConcurrentEventKind::Read {
                    location_id: "counter".into(),
                },
            ),
            event(
                "child",
                2,
                "child_unlock",
                ConcurrentEventKind::Unlock {
                    lock_id: "counter_lock".into(),
                },
            ),
            event(
                "child",
                3,
                "recv",
                ConcurrentEventKind::Receive {
                    channel_id: "jobs".into(),
                    message_id: "message:1".into(),
                    received_resource: Some("job:1".into()),
                },
            ),
            event("child", 4, "child_done", ConcurrentEventKind::Complete),
        ];
        for event in &mut events {
            if matches!(
                event.id.as_str(),
                "root_write" | "root_unlock" | "child_read" | "child_unlock"
            ) {
                event.held_lock_ids = vec!["counter_lock".into()];
            }
        }
        events
    }

    #[test]
    fn lock_order_and_transfer_make_bounded_model_safe() {
        seal(safe_events()).unwrap();
    }

    #[test]
    fn race_and_use_after_transfer_are_rejected() {
        let race = vec![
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
                "root_write",
                ConcurrentEventKind::Write {
                    location_id: "counter".into(),
                },
            ),
            event(
                "root",
                2,
                "join",
                ConcurrentEventKind::Join {
                    child_task_id: "child".into(),
                },
            ),
            event(
                "child",
                0,
                "child_write",
                ConcurrentEventKind::Write {
                    location_id: "counter".into(),
                },
            ),
        ];
        assert!(matches!(
            seal(race),
            Err(ConcurrencyModelError::DataRace { .. })
        ));

        let mut transfer = vec![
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
                "send",
                ConcurrentEventKind::Send {
                    channel_id: "jobs".into(),
                    message_id: "message:1".into(),
                    transferred_resource: Some("job:1".into()),
                },
            ),
            event("root", 2, "reuse", ConcurrentEventKind::Complete),
            event(
                "root",
                3,
                "join",
                ConcurrentEventKind::Join {
                    child_task_id: "child".into(),
                },
            ),
            event(
                "child",
                0,
                "recv",
                ConcurrentEventKind::Receive {
                    channel_id: "jobs".into(),
                    message_id: "message:1".into(),
                    received_resource: Some("job:1".into()),
                },
            ),
        ];
        transfer[2].resource_uses = vec!["job:1".into()];
        assert!(matches!(
            seal(transfer),
            Err(ConcurrencyModelError::UseAfterTransfer { .. })
        ));
    }
}
