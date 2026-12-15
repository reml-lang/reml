//! 長い曲の復号は専用スレッドで行い、制御側で短い素材と加算する。
mod wave;

use super::{Error, Session};
use std::io::{Read, Seek};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{sync_channel, Receiver, TryRecvError, TrySendError},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const BLOCK: u64 = 2048;
const AHEAD: usize = 3;
const END: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackId {
    session: u64,
    generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub frame: u64,
    pub length: u64,
    pub paused: bool,
    pub missing: u64,
    pub last_gap: Option<(u64, u64)>,
}

struct Block {
    request: u64,
    start: u64,
    data: Result<Vec<f32>, Error>,
}

pub struct Track {
    id: TrackId,
    pos: Position,
    channels: usize,
    request: Arc<AtomicU64>,
    reader: Receiver<Block>,
    worker: Option<JoinHandle<()>>,
    current: Option<Block>,
    failure: Option<Error>,
}

impl Drop for Track {
    fn drop(&mut self) {
        self.request.store(END, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

impl Track {
    fn open<R: Read + Seek + Send + 'static>(
        id: TrackId,
        input: R,
        rate: u32,
        channels: usize,
    ) -> Result<Self, Error> {
        let (sender, reader) = sync_channel(AHEAD);
        let (info, ready) = sync_channel(1);
        let request = Arc::new(AtomicU64::new(0));
        let target = Arc::clone(&request);
        let worker = thread::Builder::new()
            .name("reml-audio-track".into())
            .spawn(move || {
                let mut wave = match wave::Wave::open(input, rate) {
                    Ok(wave) => wave,
                    Err(error) => {
                        let _ = info.send(Err(error));
                        return;
                    }
                };
                if info.send(Ok(wave.length)).is_err() {
                    return;
                }
                let mut active = 0;
                let mut next = 0;
                let mut pending = None;
                loop {
                    let latest = target.load(Ordering::Acquire);
                    if latest == END {
                        return;
                    }
                    if active != latest {
                        active = latest;
                        next = latest & u64::from(u32::MAX);
                        pending = None;
                    }
                    if next >= wave.length {
                        thread::park();
                        continue;
                    }
                    let block = pending.take().unwrap_or_else(|| Block {
                        request: active,
                        start: next,
                        data: wave.decode(next, channels),
                    });
                    let failed = block.data.is_err();
                    match sender.try_send(block) {
                        Ok(()) => next = if failed { wave.length } else { next + BLOCK },
                        Err(TrySendError::Full(block)) => {
                            pending = Some(block);
                            thread::park();
                        }
                        Err(TrySendError::Disconnected(_)) => return,
                    }
                }
            })
            .map_err(|_| Error::Engine)?;
        let length = match ready.recv() {
            Ok(Ok(length)) => length,
            result => {
                let _ = worker.join();
                return Err(result.unwrap_or(Err(Error::Engine)).unwrap_err());
            }
        };
        Ok(Self {
            id,
            channels,
            request,
            reader,
            worker: Some(worker),
            current: None,
            failure: None,
            pos: Position {
                frame: 0,
                length,
                paused: false,
                missing: 0,
                last_gap: None,
            },
        })
    }

    pub fn position(&self) -> Position {
        self.pos
    }

    pub fn pause(&mut self, paused: bool) {
        self.pos.paused = paused;
    }

    /// 上位32ビットはシーク世代。RIFF PCM16 の最大長は変換後でも32ビットに収まる。
    pub fn seek(&mut self, frame: u64) -> Result<(), Error> {
        if frame > self.pos.length || frame > u32::MAX as u64 {
            return Err(Error::Invalid);
        }
        let epoch = (self.request.load(Ordering::Relaxed) >> 32) + 1;
        if epoch >= u64::from(u32::MAX) {
            return Err(Error::Capacity);
        }
        self.pos.frame = frame;
        self.current = None;
        self.failure = None;
        self.request.store((epoch << 32) | frame, Ordering::Release);
        self.worker.as_ref().unwrap().thread().unpark();
        Ok(())
    }

    /// 古い世代と、読み込みを待たず無音で通過した区間は後から再生しない。
    fn acquire(&mut self, wait: bool) -> Result<bool, Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if self.pos.frame == self.pos.length {
            return Ok(false);
        }
        loop {
            if self.current.is_none() {
                let block = if wait {
                    self.reader
                        .recv_timeout(Duration::from_secs(2))
                        .map_err(|e| match e {
                            std::sync::mpsc::RecvTimeoutError::Timeout => Error::TooLate,
                            _ => Error::Engine,
                        })?
                } else {
                    match self.reader.try_recv() {
                        Ok(block) => block,
                        Err(TryRecvError::Empty) => return Ok(false),
                        Err(TryRecvError::Disconnected) => return Err(Error::Engine),
                    }
                };
                self.worker.as_ref().unwrap().thread().unpark();
                if block.request != self.request.load(Ordering::Acquire) {
                    continue;
                }
                self.current = Some(block);
            }
            let block = self.current.as_ref().unwrap();
            let pcm = match &block.data {
                Ok(data) => data,
                Err(error) => {
                    self.failure = Some(*error);
                    return Err(*error);
                }
            };
            if self.pos.frame < block.start {
                return Err(Error::Engine);
            }
            if self.pos.frame < block.start + (pcm.len() / self.channels) as u64 {
                return Ok(true);
            }
            self.current = None;
        }
    }

    /// 初回とシーク後の先読みを制御側で待つ。機器のコールバックからは呼ばない。
    pub fn prime(&mut self) -> Result<bool, Error> {
        self.acquire(true)
    }

    fn mix(&mut self, mut dst: &mut [f32], wait: bool) -> Result<(), Error> {
        if self.pos.paused {
            return Ok(());
        }
        while !dst.is_empty() && self.pos.frame < self.pos.length {
            if !self.acquire(wait)? {
                let start = self.pos.frame;
                let count = (self.pos.length - start).min((dst.len() / self.channels) as u64);
                self.pos.last_gap = Some((start, count));
                self.pos.missing = self.pos.missing.saturating_add(count);
                self.pos.frame += count;
                return Ok(());
            }
            let block = self.current.as_ref().unwrap();
            let offset = (self.pos.frame - block.start) as usize * self.channels;
            let samples = &block.data.as_ref().unwrap()[offset..];
            let n = dst.len().min(samples.len());
            for (out, sample) in dst.iter_mut().zip(samples) {
                *out += *sample;
            }
            dst = &mut dst[n..];
            self.pos.frame += (n / self.channels) as u64;
        }
        Ok(())
    }
}

impl Session {
    pub fn open_track(&mut self, path: &str, granted: bool) -> Result<TrackId, Error> {
        if !granted {
            return Err(Error::Denied);
        }
        if path.is_empty() || path.contains('\0') {
            return Err(Error::Invalid);
        }
        if !std::fs::metadata(path).map_err(|_| Error::File)?.is_file() {
            return Err(Error::Unsupported);
        }
        let file = std::fs::File::open(path).map_err(|_| Error::File)?;
        if !file.metadata().map_err(|_| Error::File)?.is_file() {
            return Err(Error::Unsupported);
        }
        self.replace_track(file)
    }

    /// この制御層は既に権限を検査して開いた入力を受け取る。交換失敗時は前の曲を保持する。
    pub fn replace_track<R: Read + Seek + Send + 'static>(
        &mut self,
        input: R,
    ) -> Result<TrackId, Error> {
        let generation = self
            .track_generation
            .checked_add(1)
            .ok_or(Error::Capacity)?;
        let id = TrackId {
            session: self.id,
            generation,
        };
        let mut track = Track::open(id, input, self.rate, self.channels as usize)?;
        track.prime()?;
        self.track = Some(track);
        self.track_generation = generation;
        Ok(id)
    }

    pub fn track(&mut self, id: TrackId) -> Result<&mut Track, Error> {
        self.track
            .as_mut()
            .filter(|t| t.id == id)
            .ok_or(Error::StaleId)
    }

    pub fn remove_track(&mut self, id: TrackId) -> Result<(), Error> {
        self.track(id)?;
        self.track = None;
        Ok(())
    }

    pub(super) fn mix_track(&mut self, out: &mut [f32], wait: bool) -> Result<(), Error> {
        if let Some(track) = &mut self.track {
            track.mix(out, wait)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
