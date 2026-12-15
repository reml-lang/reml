//! MIRの実行スタックをサンプリングし、DSLグラフのノード単位で計測する。

use crate::value::frame::Frame;
use crate::ExecutableMirProgram;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileMode {
    Sampling,
    Instrumented,
}

#[derive(Clone, Debug)]
pub struct ProfileRecorder {
    mode: ProfileMode,
    state: Arc<Mutex<ProfileState>>,
}

#[derive(Debug, Default)]
struct ProfileState {
    current: Vec<(usize, String)>,
    samples: BTreeMap<Vec<String>, u64>,
    segments: BTreeMap<(String, String, String), SegmentTiming>,
    elapsed_ns: Option<u64>,
    cpu_ns: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StackSamples {
    pub frames: Vec<String>,
    pub observations: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
struct SegmentTiming {
    calls: u64,
    elapsed_ns: u64,
    cpu_ns: Option<u64>,
    cpu_observations: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SegmentProfile {
    pub graph: String,
    pub node: String,
    pub symbol: String,
    #[serde(flatten)]
    timing: SegmentTiming,
    pub io_wait_ns: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct ProfileReport {
    pub mode: ProfileMode,
    pub elapsed_ns: Option<u64>,
    pub cpu_ns: Option<u64>,
    pub io_wait_ns: Option<u64>,
    pub samples: Vec<StackSamples>,
    pub dsl_segments: Vec<SegmentProfile>,
}

impl ProfileRecorder {
    pub fn new(mode: ProfileMode) -> Self {
        Self {
            mode,
            state: Arc::new(Mutex::new(ProfileState::default())),
        }
    }

    pub(crate) fn update_stack(&self, program: &ExecutableMirProgram, frames: &[Frame]) {
        if self.mode != ProfileMode::Sampling {
            return;
        }
        let mut state = self.state.lock().expect("プロファイル状態");
        let active = || frames.iter().map(|frame| frame.function);
        if !state.current.iter().map(|(index, _)| *index).eq(active()) {
            state.current = active()
                .map(|index| (index, program.functions[index].wire.name.clone()))
                .collect();
        }
    }

    pub fn sample(&self) {
        let mut state = self.state.lock().expect("プロファイル状態");
        if !state.current.is_empty() {
            let stack = state
                .current
                .iter()
                .map(|(_, symbol)| symbol.clone())
                .collect();
            *state.samples.entry(stack).or_default() += 1;
        }
    }

    pub(crate) fn scope(&self) -> ExecutionTiming {
        ExecutionTiming {
            wall: Instant::now(),
            cpu_ns: thread_cpu_ns(),
        }
    }

    pub(crate) fn finish(&self, timing: ExecutionTiming) {
        let mut state = self.state.lock().expect("プロファイル状態");
        let (wall, cpu) = timing.elapsed();
        state.current.clear();
        state.elapsed_ns = Some(wall);
        state.cpu_ns = cpu;
    }

    pub(crate) fn start_segment(
        &self,
        graph: &str,
        node: &str,
        symbol: &str,
    ) -> Option<ProfileSegment> {
        if self.mode != ProfileMode::Instrumented {
            return None;
        }
        Some(ProfileSegment {
            recorder: self.clone(),
            key: (graph.into(), node.into(), symbol.into()),
            started: self.scope(),
        })
    }

    pub fn report(&self) -> ProfileReport {
        let state = self.state.lock().expect("プロファイル状態");
        let mut samples: Vec<_> = state
            .samples
            .iter()
            .map(|(stack, count)| StackSamples {
                frames: stack.clone(),
                observations: *count,
            })
            .collect();
        samples.sort_by(|left, right| {
            right
                .observations
                .cmp(&left.observations)
                .then_with(|| left.frames.cmp(&right.frames))
        });
        ProfileReport {
            mode: self.mode,
            elapsed_ns: state.elapsed_ns,
            cpu_ns: state.cpu_ns,
            io_wait_ns: None,
            samples,
            dsl_segments: state
                .segments
                .iter()
                .map(|((graph, node, symbol), timing)| SegmentProfile {
                    graph: graph.clone(),
                    node: node.clone(),
                    symbol: symbol.clone(),
                    timing: timing.clone(),
                    io_wait_ns: None,
                })
                .collect(),
        }
    }
}

pub(crate) struct ProfileSegment {
    recorder: ProfileRecorder,
    key: (String, String, String),
    started: ExecutionTiming,
}

impl Drop for ProfileSegment {
    fn drop(&mut self) {
        let (wall, cpu) = self.started.elapsed();
        let mut state = self.recorder.state.lock().expect("プロファイル状態");
        let timing = state.segments.entry(self.key.clone()).or_default();
        timing.calls += 1;
        timing.elapsed_ns = timing.elapsed_ns.saturating_add(wall);
        if let Some(cpu) = cpu {
            timing.cpu_ns = Some(timing.cpu_ns.unwrap_or_default().saturating_add(cpu));
            timing.cpu_observations += 1;
        }
    }
}

pub(crate) struct ExecutionTiming {
    wall: Instant,
    cpu_ns: Option<u64>,
}

impl ExecutionTiming {
    fn elapsed(&self) -> (u64, Option<u64>) {
        let wall = u64::try_from(self.wall.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let cpu = self
            .cpu_ns
            .and_then(|before| thread_cpu_ns()?.checked_sub(before));
        (wall, cpu)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn thread_cpu_ns() -> Option<u64> {
    let mut value = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // 現在のスレッドのCPU時刻を、初期化済みで書き込み可能な領域へ取得する。
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut value) } != 0 {
        return None;
    }
    u64::try_from(value.tv_sec)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(u64::try_from(value.tv_nsec).ok()?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn thread_cpu_ns() -> Option<u64> {
    None
}
