use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct DebugHistoryRecord {
    pub sequence: u64,
    #[serde(flatten)]
    pub entry: DebugHistoryEntry,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DebugHistoryEntry {
    Checkpoint {
        snapshot: BreakpointSnapshot,
    },
    ExternalEffect {
        operation: String,
        target: Option<String>,
    },
}

#[derive(Debug)]
pub enum ReverseDebugStep {
    Checkpoint(DebugHistoryRecord),
    ExternalEffect {
        operation: String,
        target: Option<String>,
    },
    Unavailable,
}

#[derive(Debug)]
pub(super) struct History {
    limit: usize,
    sequence: u64,
    records: VecDeque<DebugHistoryRecord>,
}

impl History {
    fn push(&mut self, entry: DebugHistoryEntry) -> u64 {
        if self.records.len() == self.limit {
            self.records.pop_front();
        }
        let sequence = self.sequence;
        self.sequence += 1;
        self.records
            .push_back(DebugHistoryRecord { sequence, entry });
        sequence
    }
}

impl DebugController {
    pub(super) fn records_history(&self) -> bool {
        self.history.is_some()
    }

    pub(super) fn record_history(&self, entry: DebugHistoryEntry) -> Option<u64> {
        self.history
            .as_ref()?
            .lock()
            .ok()
            .map(|mut history| history.push(entry))
    }

    pub(super) fn record_effect(&self, operation: &str, target: Option<&str>) {
        if self.records_history() {
            self.record_history(DebugHistoryEntry::ExternalEffect {
                operation: operation.into(),
                target: target.map(str::to_owned),
            });
        }
    }

    pub fn history(&self, first: u64, count: usize) -> Vec<DebugHistoryRecord> {
        let Some(history) = self
            .history
            .as_ref()
            .and_then(|history| history.lock().ok())
        else {
            return Vec::new();
        };
        history
            .records
            .iter()
            .filter(|record| record.sequence >= first)
            .take(count)
            .cloned()
            .collect()
    }

    pub fn reverse_step(&self, sequence: u64) -> ReverseDebugStep {
        let Some(history) = self
            .history
            .as_ref()
            .and_then(|history| history.lock().ok())
        else {
            return ReverseDebugStep::Unavailable;
        };
        if !history
            .records
            .iter()
            .any(|record| record.sequence == sequence)
        {
            return ReverseDebugStep::Unavailable;
        }
        match history
            .records
            .iter()
            .rev()
            .find(|record| record.sequence < sequence)
        {
            Some(
                record @ DebugHistoryRecord {
                    entry: DebugHistoryEntry::Checkpoint { .. },
                    ..
                },
            ) => ReverseDebugStep::Checkpoint(record.clone()),
            Some(DebugHistoryRecord {
                entry: DebugHistoryEntry::ExternalEffect { operation, target },
                ..
            }) => ReverseDebugStep::ExternalEffect {
                operation: operation.clone(),
                target: target.clone(),
            },
            None => ReverseDebugStep::Unavailable,
        }
    }

    pub fn resume(&self, action: DebugResumeAction) {
        let (lock, wake) = &*self.state;
        if let Ok(mut state) = lock.lock() {
            state.resume = Some(action);
            wake.notify_all();
        }
    }

    pub fn request_pause(&self) {
        let (lock, _) = &*self.state;
        if let Ok(mut state) = lock.lock() {
            state.pause_requested = true;
        }
    }

    pub(super) fn take_pause_request(&self) -> bool {
        let (lock, _) = &*self.state;
        lock.lock()
            .map(|mut state| std::mem::take(&mut state.pause_requested))
            .unwrap_or(false)
    }

    pub(super) fn stop_and_wait(&self, event: DebugStopEvent) -> DebugResumeAction {
        let (lock, wake) = &*self.state;
        let mut state = match lock.lock() {
            Ok(state) => state,
            Err(_) => return DebugResumeAction::Terminate,
        };
        state.resume = None;
        if self.events.send(event).is_err() {
            return DebugResumeAction::Terminate;
        }
        loop {
            if let Some(action) = state.resume.take() {
                return action;
            }
            state = match wake.wait(state) {
                Ok(state) => state,
                Err(_) => return DebugResumeAction::Terminate,
            };
        }
    }
}

pub fn debug_session_channel() -> (DebugController, mpsc::Receiver<DebugStopEvent>) {
    debug_session_with_history(0)
}

pub fn debug_session_with_history(
    limit: usize,
) -> (DebugController, mpsc::Receiver<DebugStopEvent>) {
    let (events, receiver) = mpsc::channel();
    (
        DebugController {
            state: Arc::new((Mutex::new(DebugControlState::default()), Condvar::new())),
            events,
            history: (limit > 0).then(|| {
                Arc::new(Mutex::new(History {
                    limit,
                    sequence: 0,
                    records: VecDeque::new(),
                }))
            }),
        },
        receiver,
    )
}
