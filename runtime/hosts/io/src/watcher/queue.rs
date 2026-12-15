use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use super::{IoError, IoResult, WatchEvent};

#[derive(Debug)]
pub(crate) struct WatchQueue {
    roots: Vec<PathBuf>,
    capacity: usize,
    inbox: Mutex<Inbox>,
    available: Condvar,
}

#[derive(Debug, Default)]
struct Inbox {
    events: VecDeque<(Instant, WatchEvent)>,
    rescan: Option<Rescan>,
    stopped: bool,
    error: Option<IoError>,
}

#[derive(Debug)]
struct Rescan {
    started: Instant,
    roots: BTreeSet<usize>,
}

pub(super) struct ReadyEvent {
    pub event: WatchEvent,
    pub started: Instant,
    pub queue_size: usize,
}

impl WatchQueue {
    pub(super) fn new(roots: Vec<PathBuf>, capacity: usize) -> Self {
        Self {
            roots,
            capacity,
            inbox: Mutex::default(),
            available: Condvar::new(),
        }
    }

    pub(super) fn push(&self, event: WatchEvent, started: Instant) {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.stopped {
            return;
        }
        if let (Some((_, WatchEvent::Modified(previous))), WatchEvent::Modified(next)) =
            (inbox.events.back(), &event)
        {
            if previous == next {
                return;
            }
        }
        if inbox.events.len() == self.capacity {
            self.mark_rescan(&mut inbox, event.paths(), started);
        } else {
            inbox.events.push_back((started, event));
        }
        self.available.notify_one();
    }

    pub(super) fn provider_rescan(&self, affected: &[PathBuf], started: Instant) {
        let mut inbox = self.inbox.lock().unwrap();
        if !inbox.stopped {
            self.mark_rescan(&mut inbox, affected, started);
            self.available.notify_one();
        }
    }

    fn mark_rescan(&self, inbox: &mut Inbox, affected: &[PathBuf], started: Instant) {
        let rescan = inbox.rescan.get_or_insert_with(|| Rescan {
            started,
            roots: BTreeSet::new(),
        });
        self.add_roots(&mut rescan.roots, affected);
        for (_, event) in inbox.events.drain(..) {
            self.add_roots(&mut rescan.roots, event.paths());
        }
    }

    fn add_roots(&self, result: &mut BTreeSet<usize>, affected: &[PathBuf]) {
        if result.len() == self.roots.len() {
            return;
        }
        if affected.is_empty() {
            result.extend(0..self.roots.len());
        }
        for path in affected {
            let mut matched = false;
            for (index, root) in self.roots.iter().enumerate() {
                if overlaps(root, path) {
                    result.insert(index);
                    matched = true;
                }
            }
            if !matched {
                result.extend(0..self.roots.len());
                break;
            }
        }
    }

    pub(super) fn take(
        &self,
        rate: &mut RateLimiter,
        timeout: Option<Duration>,
    ) -> IoResult<Option<ReadyEvent>> {
        let start = Instant::now();
        let mut inbox = self.inbox.lock().unwrap();
        loop {
            if inbox.stopped {
                return inbox.error.clone().map_or(Ok(None), Err);
            }
            if let Some(rescan) = inbox.rescan.take() {
                let paths = rescan
                    .roots
                    .into_iter()
                    .map(|i| self.roots[i].clone())
                    .collect();
                return Ok(Some(ReadyEvent {
                    event: WatchEvent::RescanRequired(paths),
                    started: rescan.started,
                    queue_size: inbox.events.len(),
                }));
            }
            let now = Instant::now();
            let limited = if inbox.events.is_empty() {
                None
            } else {
                let delay = rate.delay(now);
                if delay.is_zero() {
                    let (started, event) = inbox.events.pop_front().expect("待機中の監視イベント");
                    rate.record(now);
                    return Ok(Some(ReadyEvent {
                        event,
                        started,
                        queue_size: inbox.events.len(),
                    }));
                }
                Some(delay)
            };
            let remaining = timeout.map(|timeout| timeout.saturating_sub(start.elapsed()));
            let wait = match (limited, remaining) {
                (Some(limited), Some(remaining)) => Some(limited.min(remaining)),
                (None, remaining) => remaining,
                (limited, None) => limited,
            };
            inbox = match wait {
                Some(wait) if wait.is_zero() => return Ok(None),
                Some(wait) => self.available.wait_timeout(inbox, wait).unwrap().0,
                None => self.available.wait(inbox).unwrap(),
            };
        }
    }

    pub(crate) fn request_stop(&self) {
        self.stop(None);
    }

    pub(super) fn stop(&self, error: Option<IoError>) {
        let mut inbox = self.inbox.lock().unwrap();
        // 明示停止と競合した、提供元の終了に伴う後発エラーは返さない。
        if !inbox.stopped {
            inbox.stopped = true;
            inbox.error = error;
            inbox.events.clear();
            inbox.rescan = None;
        }
        self.available.notify_all();
    }

    pub(crate) fn result(&self) -> IoResult<()> {
        self.inbox.lock().unwrap().error.clone().map_or(Ok(()), Err)
    }
}

fn overlaps(root: &Path, path: &Path) -> bool {
    path.starts_with(root) || root.starts_with(path)
}

pub(super) struct RateLimiter {
    limit: Option<u32>,
    window: VecDeque<Instant>,
}

impl RateLimiter {
    pub(super) fn new(limit: Option<u32>) -> Self {
        Self {
            limit,
            window: VecDeque::new(),
        }
    }

    fn delay(&mut self, now: Instant) -> Duration {
        const WINDOW: Duration = Duration::from_secs(1);
        while self
            .window
            .front()
            .is_some_and(|t| now.duration_since(*t) >= WINDOW)
        {
            self.window.pop_front();
        }
        if self
            .limit
            .is_some_and(|limit| self.window.len() >= limit as usize)
        {
            WINDOW.saturating_sub(now.duration_since(self.window[0]))
        } else {
            Duration::ZERO
        }
    }

    fn record(&mut self, time: Instant) {
        if self.limit.is_some() {
            self.window.push_back(time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(capacity: usize) -> WatchQueue {
        WatchQueue::new(vec!["/left".into(), "/right".into()], capacity)
    }

    fn take(queue: &WatchQueue, rate: &mut RateLimiter) -> Option<WatchEvent> {
        queue
            .take(rate, Some(Duration::ZERO))
            .unwrap()
            .map(|ready| ready.event)
    }

    #[test]
    fn coalesces_only_adjacent_modifications_of_one_path() {
        let queue = queue(4);
        let now = Instant::now();
        let first = WatchEvent::Modified("/left/a".into());
        let second = WatchEvent::Modified("/left/b".into());
        let deleted = WatchEvent::Deleted("/left/a".into());
        for event in [&first, &first, &second, &first, &deleted] {
            queue.push(event.clone(), now);
        }
        let mut rate = RateLimiter::new(None);
        for event in [first.clone(), second, first, deleted] {
            assert_eq!(take(&queue, &mut rate), Some(event));
        }
        assert_eq!(take(&queue, &mut rate), None);
    }

    #[test]
    fn overflow_precedes_rate_limited_events_and_delivery_continues() {
        let queue = queue(1);
        let mut rate = RateLimiter::new(Some(1));
        let now = Instant::now();
        let initial = WatchEvent::Created("/left/initial".into());
        queue.push(initial.clone(), now);
        assert_eq!(take(&queue, &mut rate), Some(initial));

        queue.push(WatchEvent::Modified("/left/lost".into()), now);
        assert_eq!(take(&queue, &mut rate), None);
        queue.push(WatchEvent::Created("/left/overflow".into()), now);
        let later = WatchEvent::Created("/right/later".into());
        queue.push(later.clone(), now);
        assert_eq!(
            take(&queue, &mut rate),
            Some(WatchEvent::RescanRequired(vec!["/left".into()]))
        );
        assert_eq!(take(&queue, &mut rate), None);

        *rate.window.front_mut().unwrap() -= Duration::from_secs(1);
        assert_eq!(take(&queue, &mut rate), Some(later));
    }

    #[test]
    fn provider_rescan_covers_discarded_roots_or_every_root_if_unknown() {
        let queue = queue(4);
        let mut rate = RateLimiter::new(None);
        let now = Instant::now();
        let left = WatchEvent::Modified("/left/file".into());
        queue.provider_rescan(left.paths(), now);
        assert_eq!(
            take(&queue, &mut rate),
            Some(WatchEvent::RescanRequired(vec!["/left".into()]))
        );
        queue.push(left, now);
        queue.provider_rescan(&["/right/file".into()], now);
        let all = WatchEvent::RescanRequired(vec!["/left".into(), "/right".into()]);
        assert_eq!(take(&queue, &mut rate), Some(all.clone()));
        queue.provider_rescan(&[], now);
        assert_eq!(take(&queue, &mut rate), Some(all));
    }

    #[test]
    fn stop_discards_both_pending_notices_and_rejects_future_events() {
        let queue = queue(1);
        let mut rate = RateLimiter::new(None);
        let now = Instant::now();
        let event = WatchEvent::Created("/left/file".into());
        queue.provider_rescan(&[], now);
        queue.push(event.clone(), now);
        queue.request_stop();
        queue.push(event, now);
        queue.provider_rescan(&[], now);
        assert_eq!(take(&queue, &mut rate), None);
    }
}
