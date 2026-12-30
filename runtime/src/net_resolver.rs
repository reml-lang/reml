//! OS 名前解決の待ち行列と実行中の要求を管理する。

use std::collections::{BTreeSet, VecDeque};
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const WORKER_COUNT: usize = 4;
const QUEUE_CAPACITY: usize = 32;
const CANCELLATION_INTERVAL: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(super) enum ResolveFailure {
    Cancelled,
    DeadlineExpired,
    QueueFull,
    Unavailable,
    LookupFailed(io::Error),
    NotFound,
}

#[derive(Clone)]
pub(super) struct ResolveControl {
    pub(super) cancellation: Arc<AtomicBool>,
    pub(super) deadline: Option<Instant>,
}

impl ResolveControl {
    pub(super) fn check(&self) -> Result<(), ResolveFailure> {
        if self.cancellation.load(Ordering::Acquire) {
            return Err(ResolveFailure::Cancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(ResolveFailure::DeadlineExpired);
        }
        Ok(())
    }

    fn wait_interval(&self) -> Duration {
        self.deadline.map_or(CANCELLATION_INTERVAL, |deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .min(CANCELLATION_INTERVAL)
        })
    }
}

pub(super) struct ResolveRequest {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) ipv4: bool,
    pub(super) ipv6: bool,
    pub(super) max_results: usize,
}

#[derive(Clone, Copy)]
pub(super) enum ResolveWait {
    OsCompletion,
    Cancellable,
}

type LookupResult = Result<Vec<SocketAddr>, ResolveFailure>;

pub(super) fn resolve(
    request: ResolveRequest,
    control: ResolveControl,
    wait: ResolveWait,
) -> LookupResult {
    static POOL: OnceLock<Result<ResolverPool, io::Error>> = OnceLock::new();
    control.check()?;
    let pool = POOL.get_or_init(|| ResolverPool::new(WORKER_COUNT, QUEUE_CAPACITY, lookup_os));
    pool.as_ref()
        .map_err(|_| ResolveFailure::Unavailable)?
        .resolve(request, control, wait)
}

fn lookup_os(request: ResolveRequest) -> LookupResult {
    let addresses = (request.host.as_str(), request.port)
        .to_socket_addrs()
        .map_err(ResolveFailure::LookupFailed)?;
    let addresses = collect_addresses(addresses, request.ipv4, request.ipv6, request.max_results);
    if addresses.is_empty() {
        return Err(ResolveFailure::NotFound);
    }
    Ok(addresses)
}

pub(super) fn collect_addresses(
    addresses: impl Iterator<Item = SocketAddr>,
    ipv4: bool,
    ipv6: bool,
    max_results: usize,
) -> Vec<SocketAddr> {
    let mut seen = BTreeSet::new();
    addresses
        .filter(|address| (if address.is_ipv4() { ipv4 } else { ipv6 }) && seen.insert(*address))
        .take(max_results)
        .collect()
}

#[derive(Default)]
struct Progress {
    running: bool,
    outcome: Option<LookupResult>,
}

#[derive(Default)]
struct Completion {
    progress: Mutex<Progress>,
    changed: Condvar,
}

struct Job {
    request: ResolveRequest,
    control: ResolveControl,
    completion: Arc<Completion>,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    closed: bool,
}

#[derive(Default)]
struct WorkerQueue {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl WorkerQueue {
    fn next(&self) -> Option<Job> {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if queue.closed {
                return None;
            }
            if let Some(job) = queue.jobs.pop_front() {
                return Some(job);
            }
            queue = self.ready.wait(queue).unwrap();
        }
    }
}

struct ResolverPool {
    work: Arc<WorkerQueue>,
    capacity: usize,
}

impl ResolverPool {
    fn new(
        workers: usize,
        capacity: usize,
        lookup: impl Fn(ResolveRequest) -> LookupResult + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let pool = Self {
            work: Arc::new(WorkerQueue::default()),
            capacity,
        };
        let lookup = Arc::new(lookup);
        for index in 0..workers {
            let work = Arc::clone(&pool.work);
            let lookup = Arc::clone(&lookup);
            thread::Builder::new()
                .name(format!("reml-resolver-{index}"))
                .spawn(move || {
                    while let Some(job) = work.next() {
                        let mut progress = job.completion.progress.lock().unwrap();
                        let outcome = match job.control.check() {
                            Ok(()) => {
                                progress.running = true;
                                drop(progress);
                                let outcome =
                                    job.control.check().and_then(|()| lookup(job.request));
                                progress = job.completion.progress.lock().unwrap();
                                // OS が返す失敗も、待機終了後には公開しない。
                                job.control.check().and(outcome)
                            }
                            Err(error) => Err(error),
                        };
                        progress.outcome = Some(outcome);
                        job.completion.changed.notify_one();
                    }
                })?;
        }
        Ok(pool)
    }

    fn resolve(
        &self,
        request: ResolveRequest,
        control: ResolveControl,
        wait: ResolveWait,
    ) -> LookupResult {
        let completion = Arc::new(Completion::default());
        let _worker = {
            let mut queue = self.work.queue.lock().unwrap();
            control.check()?;
            if queue.jobs.len() >= self.capacity {
                return Err(ResolveFailure::QueueFull);
            }
            let worker = crate::runtime::async_scheduler::worker_for_sync_wait()
                .map_err(|_| ResolveFailure::Unavailable)?;
            queue.jobs.push_back(Job {
                request,
                control: control.clone(),
                completion: Arc::clone(&completion),
            });
            self.work.ready.notify_one();
            worker
        };
        let mut progress = completion.progress.lock().unwrap();
        loop {
            if let Some(outcome) = progress.outcome.take() {
                return control.check().and(outcome);
            }
            if progress.running && matches!(wait, ResolveWait::OsCompletion) {
                progress = completion.changed.wait(progress).unwrap();
                continue;
            }
            let waiting = if crate::current_task_cancelled() {
                Err(ResolveFailure::Cancelled)
            } else {
                control.check()
            };
            if let Err(error) = waiting {
                drop(progress);
                self.work
                    .queue
                    .lock()
                    .unwrap()
                    .jobs
                    .retain(|job| !Arc::ptr_eq(&job.completion, &completion));
                return Err(error);
            }
            (progress, _) = completion
                .changed
                .wait_timeout(progress, control.wait_interval())
                .unwrap();
        }
    }
}

impl Drop for ResolverPool {
    fn drop(&mut self) {
        self.work.queue.lock().unwrap().closed = true;
        self.work.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, Receiver};

    const TEST_TIMEOUT: Duration = Duration::from_secs(3);

    fn request(host: &str) -> ResolveRequest {
        ResolveRequest {
            host: host.into(),
            port: 443,
            ipv4: true,
            ipv6: true,
            max_results: 10,
        }
    }

    fn control() -> ResolveControl {
        ResolveControl {
            cancellation: Arc::new(AtomicBool::new(false)),
            deadline: None,
        }
    }

    fn submit(
        pool: &Arc<ResolverPool>,
        host: &'static str,
        control: ResolveControl,
        wait: ResolveWait,
    ) -> Receiver<LookupResult> {
        let pool = Arc::clone(pool);
        let (sender, result) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(pool.resolve(request(host), control, wait));
        });
        result
    }

    fn wait_for_pending(pool: &ResolverPool, count: usize) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while pool.work.queue.lock().unwrap().jobs.len() != count {
            assert!(
                Instant::now() < deadline,
                "waiting for {count} queued requests"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn production_limits_bound_running_and_queued_lookups() {
        let (entered, started) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let blocked = Mutex::new(blocked);
        let pool = Arc::new(
            ResolverPool::new(WORKER_COUNT, QUEUE_CAPACITY, move |request| {
                entered.send(request.host.clone()).unwrap();
                if request.host == "held" {
                    blocked.lock().unwrap().recv().unwrap();
                }
                Ok(vec!["127.0.0.1:443".parse().unwrap()])
            })
            .unwrap(),
        );
        let running = (0..WORKER_COUNT)
            .map(|_| submit(&pool, "held", control(), ResolveWait::Cancellable))
            .collect::<Vec<_>>();
        for _ in 0..WORKER_COUNT {
            assert_eq!(started.recv_timeout(TEST_TIMEOUT).unwrap(), "held");
        }
        let queued = (0..QUEUE_CAPACITY)
            .map(|_| submit(&pool, "queued", control(), ResolveWait::Cancellable))
            .collect::<Vec<_>>();
        wait_for_pending(&pool, QUEUE_CAPACITY);
        assert!(matches!(started.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(matches!(
            pool.resolve(request("excess"), control(), ResolveWait::OsCompletion),
            Err(ResolveFailure::QueueFull)
        ));

        for _ in 0..WORKER_COUNT {
            resume.send(()).unwrap();
        }
        for result in running.into_iter().chain(queued) {
            assert_eq!(result.recv_timeout(TEST_TIMEOUT).unwrap().unwrap().len(), 1);
        }
        assert!(pool.work.queue.lock().unwrap().jobs.is_empty());
    }

    #[test]
    fn cancelled_waiter_leaves_running_slot_occupied_and_reclaims_queued_slot() {
        let (entered, started) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let blocked = Mutex::new(blocked);
        let pool = Arc::new(
            ResolverPool::new(1, 1, move |request| {
                entered.send(request.host.clone()).unwrap();
                if request.host == "holding" {
                    blocked.lock().unwrap().recv().unwrap();
                }
                Ok(vec!["127.0.0.1:443".parse().unwrap()])
            })
            .unwrap(),
        );
        let running = control();
        let result = submit(&pool, "holding", running.clone(), ResolveWait::Cancellable);
        assert_eq!(started.recv_timeout(TEST_TIMEOUT).unwrap(), "holding");
        running.cancellation.store(true, Ordering::Release);
        assert!(matches!(
            result.recv_timeout(TEST_TIMEOUT).unwrap(),
            Err(ResolveFailure::Cancelled)
        ));

        let queued = control();
        let result = submit(
            &pool,
            "cancelled in queue",
            queued.clone(),
            ResolveWait::Cancellable,
        );
        wait_for_pending(&pool, 1);
        assert!(matches!(
            pool.resolve(request("excess"), control(), ResolveWait::Cancellable),
            Err(ResolveFailure::QueueFull)
        ));
        queued.cancellation.store(true, Ordering::Release);
        assert!(matches!(
            result.recv_timeout(TEST_TIMEOUT).unwrap(),
            Err(ResolveFailure::Cancelled)
        ));
        assert!(pool.work.queue.lock().unwrap().jobs.is_empty());

        let result = submit(&pool, "replacement", control(), ResolveWait::Cancellable);
        wait_for_pending(&pool, 1);
        assert!(matches!(started.try_recv(), Err(mpsc::TryRecvError::Empty)));
        resume.send(()).unwrap();
        assert_eq!(started.recv_timeout(TEST_TIMEOUT).unwrap(), "replacement");
        assert_eq!(result.recv_timeout(TEST_TIMEOUT).unwrap().unwrap().len(), 1);
    }

    #[test]
    fn expired_and_cancelled_requests_never_start_and_sync_waits_for_os_failure() {
        let (entered, started) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let blocked = Mutex::new(blocked);
        let pool = Arc::new(
            ResolverPool::new(1, 1, move |request| {
                entered.send(request.host).unwrap();
                blocked.lock().unwrap().recv().unwrap();
                Err(ResolveFailure::LookupFailed(io::Error::other(
                    "lookup failed",
                )))
            })
            .unwrap(),
        );
        let mut expired = control();
        expired.deadline = Some(Instant::now());
        assert!(matches!(
            pool.resolve(request("expired"), expired, ResolveWait::Cancellable),
            Err(ResolveFailure::DeadlineExpired)
        ));
        let cancelled = control();
        cancelled.cancellation.store(true, Ordering::Release);
        assert!(matches!(
            pool.resolve(request("cancelled"), cancelled, ResolveWait::OsCompletion),
            Err(ResolveFailure::Cancelled)
        ));
        assert!(matches!(started.try_recv(), Err(mpsc::TryRecvError::Empty)));

        let mut running = control();
        running.deadline = Some(Instant::now() + Duration::from_millis(350));
        let result = submit(&pool, "async lookup", running, ResolveWait::Cancellable);
        assert_eq!(started.recv_timeout(TEST_TIMEOUT).unwrap(), "async lookup");
        assert!(matches!(
            result.recv_timeout(TEST_TIMEOUT).unwrap(),
            Err(ResolveFailure::DeadlineExpired)
        ));
        resume.send(()).unwrap();

        let running = control();
        let result = submit(
            &pool,
            "sync lookup",
            running.clone(),
            ResolveWait::OsCompletion,
        );
        assert_eq!(started.recv_timeout(TEST_TIMEOUT).unwrap(), "sync lookup");
        running.cancellation.store(true, Ordering::Release);
        assert!(matches!(
            result.recv_timeout(Duration::from_millis(30)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        resume.send(()).unwrap();
        assert!(matches!(
            result.recv_timeout(TEST_TIMEOUT).unwrap(),
            Err(ResolveFailure::Cancelled)
        ));

        let result = submit(
            &pool,
            "ordinary OS failure",
            control(),
            ResolveWait::Cancellable,
        );
        assert_eq!(
            started.recv_timeout(TEST_TIMEOUT).unwrap(),
            "ordinary OS failure"
        );
        resume.send(()).unwrap();
        assert!(matches!(
            result.recv_timeout(TEST_TIMEOUT).unwrap(),
            Err(ResolveFailure::LookupFailed(_))
        ));
    }
}
