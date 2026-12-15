//! 読み取りと復号だけを作業スレッドへ渡す。描画資源と音声は UI 側で作る。
use std::{collections::BTreeMap, sync::mpsc, thread};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadId {
    pub id: u64,
    pub generation: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    Full,
    Unavailable,
    Exhausted,
}
type Job<T> = (LoadId, Box<dyn FnOnce() -> T + Send>);

pub struct Assets<T> {
    jobs: mpsc::SyncSender<Job<T>>,
    results: mpsc::Receiver<(LoadId, T)>,
    pending: BTreeMap<u64, u64>,
    generation: u64,
}
impl<T: Send + 'static> Assets<T> {
    pub fn new() -> std::io::Result<Self> {
        let (jobs, rx) = mpsc::sync_channel::<Job<T>>(32);
        let (tx, results) = mpsc::sync_channel(32);
        thread::Builder::new()
            .name("reml-game-assets".into())
            .spawn(move || {
                while let Ok((ticket, load)) = rx.recv() {
                    if tx.send((ticket, load())).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs,
            results,
            generation: 0,
            pending: BTreeMap::new(),
        })
    }
    pub fn request(
        &mut self,
        id: u64,
        load: impl FnOnce() -> T + Send + 'static,
    ) -> Result<LoadId, LoadError> {
        let generation = self.generation.checked_add(1).ok_or(LoadError::Exhausted)?;
        let ticket = LoadId { id, generation };
        self.jobs
            .try_send((ticket, Box::new(load)))
            .map_err(|e| match e {
                mpsc::TrySendError::Full(_) => LoadError::Full,
                mpsc::TrySendError::Disconnected(_) => LoadError::Unavailable,
            })?;
        self.generation = generation;
        self.pending.insert(id, generation);
        Ok(ticket)
    }
    pub fn cancel(&mut self, ticket: LoadId) -> bool {
        if self.pending.get(&ticket.id) == Some(&ticket.generation) {
            self.pending.remove(&ticket.id);
            true
        } else {
            false
        }
    }
    pub fn poll(&mut self) -> Result<Option<(LoadId, T)>, LoadError> {
        loop {
            match self.results.try_recv() {
                Ok((ticket, value)) => {
                    if self.cancel(ticket) {
                        return Ok(Some((ticket, value)));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => return Err(LoadError::Unavailable),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacing_an_image_and_cancelling_audio_discard_stale_completions() {
        let mut a = Assets::new().unwrap();
        let stale = a.request(1, || "旧画像").unwrap();
        let cancelled = a.request(2, || "旧音声").unwrap();
        let image = a.request(1, || "画像").unwrap();
        assert!(!a.cancel(stale));
        assert!(a.cancel(cancelled));
        let sound = a.request(2, || "音声").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        for expected in [(image, "画像"), (sound, "音声")] {
            loop {
                if let Some(result) = a.poll().unwrap() {
                    assert_eq!(result, expected);
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
        }
        assert_eq!(a.poll(), Ok(None));
    }
}
