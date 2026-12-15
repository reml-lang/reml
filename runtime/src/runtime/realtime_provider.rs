//! 精密タイマーの時間計測と、取消し後にコールバックの解放まで待つ内部実装。

use crate::time::{monotonic_clock_snapshot, ClockProvider, Duration, Instant, TimeError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle, ThreadId};

#[path = "realtime_scheduler.rs"]
pub mod scheduler;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TimerError {
    InvalidDuration,
    Clock(String),
    WorkerStart(String),
    HandlerPanicked,
    SelfWait,
}

impl From<TimeError> for TimerError {
    fn from(error: TimeError) -> Self {
        Self::Clock(error.to_string())
    }
}

pub fn sleep_precise(duration: Duration) -> Result<Duration, TimerError> {
    let (clock, start) = monotonic_clock_snapshot()?;
    sleep_with(&*clock, start, duration)
}

pub(super) fn sleep_with(
    clock: &dyn ClockProvider,
    start: Instant,
    duration: Duration,
) -> Result<Duration, TimerError> {
    let deadline = deadline(start, duration)?;
    clock.sleep_until(deadline)?;
    Ok(clock.instant_now()?.duration_since(start)?)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimerId(u64);

impl TimerId {
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone)]
pub struct TimerHandle(Arc<TimerState>);

pub struct TimerEvent {
    pub timer: TimerHandle,
    pub scheduled: Instant,
    pub fired_at: Instant,
}

struct TimerState {
    id: TimerId,
    phase: Mutex<Phase>,
    finished: Condvar,
    worker_id: OnceLock<ThreadId>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

enum Phase {
    Pending,
    Cancelled,
    Running,
    Finished(Result<(), TimerError>),
}

impl TimerHandle {
    pub fn create(
        after: Duration,
        handler: impl FnOnce(TimerEvent) + Send + 'static,
    ) -> Result<Self, TimerError> {
        let (clock, start) = monotonic_clock_snapshot()?;
        Self::start(
            clock,
            start,
            after,
            |_| {},
            move |event| {
                handler(event);
                Ok(())
            },
        )
    }

    pub(super) fn start(
        clock: Arc<dyn ClockProvider>,
        start: Instant,
        after: Duration,
        publish: impl FnOnce(&Self),
        handler: impl FnOnce(TimerEvent) -> Result<(), TimerError> + Send + 'static,
    ) -> Result<Self, TimerError> {
        static NEXT_TIMER: AtomicU64 = AtomicU64::new(1);
        let scheduled = deadline(start, after)?;
        let id = NEXT_TIMER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| TimerError::WorkerStart("タイマーIDの上限に達しました".into()))?;
        let timer = Self(Arc::new(TimerState {
            id: TimerId(id),
            phase: Mutex::new(Phase::Pending),
            finished: Condvar::new(),
            worker_id: OnceLock::new(),
            worker: Mutex::new(None),
        }));
        let worker = timer.clone();
        let (published, ready) = mpsc::channel();
        let thread = thread::Builder::new()
            .spawn(move || {
                if ready.recv().is_ok() {
                    worker.run(clock, scheduled, handler);
                }
            })
            .map_err(|error| TimerError::WorkerStart(error.to_string()))?;
        timer.0.worker_id.get_or_init(|| thread.thread().id());
        *timer
            .0
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(thread);
        publish(&timer);
        // 受付表への登録をハンドラー開始時刻の取得より先に済ませる。
        let _ = published.send(());
        Ok(timer)
    }

    pub fn id(&self) -> TimerId {
        self.0.id
    }

    pub fn cancel(&self) {
        let mut state = self.phase();
        if matches!(*state, Phase::Pending) {
            *state = Phase::Cancelled;
        }
    }

    pub fn wait(&self) -> Result<(), TimerError> {
        if self.0.worker_id.get() == Some(&thread::current().id()) {
            return Err(TimerError::SelfWait);
        }
        let mut state = self.phase();
        let result = loop {
            match &*state {
                Phase::Finished(result) => break result.clone(),
                _ => {
                    state = self
                        .0
                        .finished
                        .wait(state)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        };
        drop(state);
        // アンロードの前に、プラグインのコードを実行していたスレッド自体を回収する。
        let mut worker = self
            .0
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(worker) = worker.take() {
            worker.join().map_err(|_| TimerError::HandlerPanicked)?;
        }
        result
    }

    fn run(
        self,
        clock: Arc<dyn ClockProvider>,
        scheduled: Instant,
        handler: impl FnOnce(TimerEvent) -> Result<(), TimerError>,
    ) {
        let result = catch_unwind(AssertUnwindSafe(|| {
            clock.wait_until(scheduled, &|| matches!(*self.phase(), Phase::Cancelled))?;
            let mut state = self.phase();
            if matches!(*state, Phase::Cancelled) {
                drop(state);
                drop(handler);
                return Ok(());
            }
            let fired_at = clock.instant_now()?;
            *state = Phase::Running;
            drop(state);
            handler(TimerEvent {
                timer: self.clone(),
                scheduled,
                fired_at,
            })
        }))
        .unwrap_or(Err(TimerError::HandlerPanicked));
        drop(clock);
        *self.phase() = Phase::Finished(result);
        self.0.finished.notify_all();
    }

    fn phase(&self) -> MutexGuard<'_, Phase> {
        self.0
            .phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::SystemClockAdapter;
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::Duration as Timeout;

    fn start(after: Duration, handler: impl FnOnce(TimerEvent) + Send + 'static) -> TimerHandle {
        let clock = Arc::new(SystemClockAdapter::new());
        let now = clock.instant_now().unwrap();
        TimerHandle::start(
            clock,
            now,
            after,
            |_| {},
            move |event| {
                handler(event);
                Ok(())
            },
        )
        .unwrap()
    }

    struct CapturedReference(mpsc::Sender<()>);

    impl Drop for CapturedReference {
        fn drop(&mut self) {
            self.0.send(()).unwrap();
        }
    }

    struct WorkerExit {
        timer: TimerHandle,
        started: mpsc::Sender<Result<(), TimerError>>,
        finish: mpsc::Receiver<()>,
    }

    impl Drop for WorkerExit {
        fn drop(&mut self) {
            let _ = self.started.send(self.timer.wait());
            let _ = self.finish.recv_timeout(Timeout::from_secs(3));
        }
    }

    thread_local! {
        static WORKER_EXIT: RefCell<Option<WorkerExit>> = const { RefCell::new(None) };
    }

    #[test]
    fn waiting_joins_the_worker_until_thread_local_cleanup_finishes() {
        let (waiter_started, wait_started) = mpsc::channel();
        let (wait_for, requested) = mpsc::channel::<TimerHandle>();
        let (completed, result) = mpsc::channel();
        // WindowsではTLSの後始末と新しいスレッドの開始がローダーロックを共有する。
        let waiter = thread::spawn(move || {
            waiter_started.send(()).unwrap();
            completed.send(requested.recv().unwrap().wait()).unwrap();
        });
        wait_started.recv_timeout(Timeout::from_secs(2)).unwrap();
        let (exiting, in_cleanup) = mpsc::channel();
        let (finish, finish_cleanup) = mpsc::channel();
        let timer = start(Duration::from_millis(1), move |event| {
            WORKER_EXIT.with(|exit| {
                *exit.borrow_mut() = Some(WorkerExit {
                    timer: event.timer,
                    started: exiting,
                    finish: finish_cleanup,
                });
            });
        });
        assert_eq!(
            in_cleanup.recv_timeout(Timeout::from_secs(2)).unwrap(),
            Err(TimerError::SelfWait)
        );
        wait_for.send(timer).unwrap();
        assert_eq!(
            result.recv_timeout(Timeout::from_millis(50)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        finish.send(()).unwrap();
        assert_eq!(result.recv_timeout(Timeout::from_secs(2)).unwrap(), Ok(()));
        waiter.join().unwrap();
    }

    #[test]
    fn cancelling_before_dispatch_releases_callback_and_keeps_it_unstarted() {
        let (released, observed) = mpsc::channel();
        let owned = CapturedReference(released);
        let timer = start(Duration::from_seconds(1), move |_| {
            drop(owned);
            panic!("取消し済みのハンドラーが起動した");
        });
        timer.cancel();
        timer.wait().unwrap();
        observed.try_recv().unwrap();
        timer.wait().unwrap();
    }

    #[test]
    fn running_handler_can_cancel_but_cannot_wait_for_itself() {
        let (started, entered) = mpsc::channel();
        let (continue_handler, resume) = mpsc::channel();
        let (released, observed) = mpsc::channel();
        let owned = CapturedReference(released);
        let timer = start(Duration::from_millis(1), move |event| {
            event.timer.cancel();
            assert_eq!(event.timer.wait(), Err(TimerError::SelfWait));
            assert!(event.fired_at >= event.scheduled);
            started.send(event.timer.id()).unwrap();
            resume.recv_timeout(Timeout::from_secs(2)).unwrap();
            drop(owned);
        });
        assert_eq!(
            entered.recv_timeout(Timeout::from_secs(2)).unwrap(),
            timer.id()
        );
        timer.cancel();
        assert!(observed.try_recv().is_err());
        continue_handler.send(()).unwrap();
        timer.wait().unwrap();
        observed.try_recv().unwrap();
    }

    #[test]
    fn sleep_reports_elapsed_time_and_rejects_negative_duration() {
        let duration = Duration::from_millis(3);
        let clock = SystemClockAdapter::new();
        let start = clock.instant_now().unwrap();
        assert!(sleep_with(&clock, start, duration).unwrap() >= duration);
        assert_eq!(
            sleep_with(&clock, start, Duration::from_millis(-1)),
            Err(TimerError::InvalidDuration)
        );
    }
}

fn deadline(start: Instant, duration: Duration) -> Result<Instant, TimerError> {
    if duration.is_negative() {
        return Err(TimerError::InvalidDuration);
    }
    start
        .checked_add_duration(duration)
        .map_err(|_| TimerError::InvalidDuration)
}
