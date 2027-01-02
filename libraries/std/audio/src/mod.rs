//! `std.audio` の実装。音声の制御側。セッションをまたぐ操作は C に渡す前に拒否する。
mod abi;
mod export;
mod ffi;
pub mod graph;
pub mod mix;
pub mod output;
pub mod processor;
pub use output::input;
pub mod track;

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Error {
    Invalid,
    Truncated,
    Malformed,
    Unsupported,
    Capacity,
    StaleId,
    TooLate,
    Engine,
    Unbounded,
    Denied,
    NoDevice,
    Interrupted,
    Unavailable,
    File,
}

impl Error {
    pub fn diagnostic(self) -> (&'static str, &'static str) {
        match self {
            Error::Invalid => ("std.audio.invalid", "音声操作の引数が不正です"),
            Error::Truncated => ("std.audio.truncated", "WAV が途中で切れています"),
            Error::Malformed => ("std.audio.malformed", "WAV の長さまたは構造が不正です"),
            Error::Unsupported => ("std.audio.unsupported", "未対応の音声形式です"),
            Error::Capacity => ("std.audio.capacity", "音声処理の空き容量がありません"),
            Error::StaleId => ("std.audio.stale_id", "音声資源の所属または世代が異なります"),
            Error::TooLate => ("std.audio.too_late", "処理済みの位置を指定しました"),
            Error::Engine => ("std.audio.engine", "音声エンジンの処理に失敗しました"),
            Error::Unbounded => ("std.audio.unbounded", "有限の終了位置を指定してください"),
            Error::Denied => (
                "execution.capability.denied",
                "音声機器を使う権限がありません",
            ),
            Error::NoDevice => ("std.audio.no_device", "音声機器がありません"),
            Error::Interrupted => ("std.audio.interrupted", "音声処理が中断されました"),
            Error::File => (
                "std.audio.file",
                "音声ファイルを開くか保存する処理に失敗しました",
            ),
            Error::Unavailable => ("std.audio.unavailable", "この実行環境では音声を使えません"),
        }
    }
}

fn check(code: i32) -> Result<(), Error> {
    Err(match code {
        0 => return Ok(()),
        1 => Error::Invalid,
        2 => Error::Truncated,
        3 => Error::Malformed,
        4 => Error::Unsupported,
        5 | 6 => Error::Capacity,
        7 => Error::StaleId,
        8 => Error::TooLate,
        10 => Error::Unbounded,
        _ => Error::Engine,
    })
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Clip {
    session: u64,
    slot: usize,
    generation: u64,
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub struct Voice {
    session: u64,
    raw: ffi::Voice,
}

#[derive(Debug, Clone, Copy)]
pub struct Cue {
    pub start: u64,
    pub repeat: bool,
    pub gain: f32,
    pub pan: f32,
    pub fade: u64,
    pub bus: u32,
}

impl Cue {
    pub fn at(start: u64) -> Self {
        Self {
            start,
            repeat: false,
            gain: 1.0,
            pan: 0.0,
            fade: 0,
            bus: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Started,
    Ended,
    Stopped,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub voice: Voice,
    pub frame: u64,
    pub kind: EventKind,
}

struct Asset {
    generation: u64,
    data: Option<Arc<[f32]>>,
}

struct Playing {
    generation: u32,
    // C の借用は終端通知を回収するまで継続する。
    _data: Option<Arc<[f32]>>,
    synth: Option<Box<graph::Synth>>,
}

pub struct Session {
    id: u64,
    mixer: NonNull<c_void>,
    rate: u32,
    channels: u32,
    assets: Vec<Asset>,
    voices: Vec<Option<Playing>>,
    mix_epoch: u64,
    keyed_mix: Option<mix::Mix<i64>>,
    output: Option<output::Output>,
    track: Option<track::Track>,
    track_generation: u64,
    recording: Option<input::Recording>,
    export: Option<export::Export>,
    take_generation: u64,
}

// エンジンと機器を単独所有する。コールバックは独立したキューだけを参照する。
unsafe impl Send for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.recording.take());
        drop(self.output.take());
        // フィールド内の PCM を解放する前に C 側の参照と予約をすべて除去する。
        unsafe {
            ffi::am_stop_all(self.mixer.as_ptr());
            ffi::am_destroy(self.mixer.as_ptr());
        }
    }
}

fn buffer<T: Default + Clone>(len: usize) -> Result<Vec<T>, Error> {
    let mut data = Vec::new();
    data.try_reserve_exact(len).map_err(|_| Error::Capacity)?;
    data.resize(len, T::default());
    Ok(data)
}

fn samples(frames: u64, channels: u32) -> Result<usize, Error> {
    usize::try_from(frames)
        .ok()
        .and_then(|n| n.checked_mul(channels as usize))
        .ok_or(Error::Capacity)
}

impl Session {
    pub fn offline(
        rate: u32,
        channels: u32,
        voices: u32,
        buses: u32,
        clips: u32,
    ) -> Result<Self, Error> {
        if voices == 0 || buses == 0 || clips == 0 {
            return Err(Error::Invalid);
        }
        let id = NEXT_SESSION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| Error::Capacity)?;
        let mut assets = Vec::new();
        assets
            .try_reserve_exact(clips as usize)
            .map_err(|_| Error::Capacity)?;
        assets.resize_with(clips as usize, || Asset {
            generation: 0,
            data: None,
        });
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(voices as usize)
            .map_err(|_| Error::Capacity)?;
        slots.resize_with(voices as usize, || None);
        let mut mixer = std::ptr::null_mut();
        check(unsafe { ffi::am_create(rate, channels, voices, buses, &mut mixer) })?;
        Ok(Self {
            id,
            mixer: NonNull::new(mixer).ok_or(Error::Engine)?,
            rate,
            channels,
            assets,
            voices: slots,
            mix_epoch: 0,
            keyed_mix: None,
            output: None,
            track: None,
            track_generation: 0,
            recording: None,
            export: None,
            take_generation: 0,
        })
    }

    pub fn next_frame(&self) -> u64 {
        unsafe { ffi::am_position(self.mixer.as_ptr()) }
    }

    pub fn clip(&mut self, pcm: Vec<f32>) -> Result<Clip, Error> {
        if pcm.is_empty()
            || pcm.len() % self.channels as usize != 0
            || pcm.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Invalid);
        }
        let (slot, asset) = self
            .assets
            .iter_mut()
            .enumerate()
            .find(|(_, a)| a.data.is_none() && a.generation != u64::MAX)
            .ok_or(Error::Capacity)?;
        asset.generation += 1;
        asset.data = Some(pcm.into());
        Ok(Clip {
            session: self.id,
            slot,
            generation: asset.generation,
        })
    }

    pub fn decode_wav(&mut self, bytes: &[u8]) -> Result<Clip, Error> {
        let mut format = ffi::Format::default();
        check(unsafe { ffi::am_wav_info(bytes.as_ptr(), bytes.len(), &mut format) })?;
        let mut input = buffer(samples(format.frames, format.channels)?)?;
        check(unsafe {
            ffi::am_wav_read(bytes.as_ptr(), bytes.len(), input.as_mut_ptr(), input.len())
        })?;
        if format.rate == self.rate && format.channels == self.channels {
            return self.clip(input);
        }
        let mut frames = 0;
        check(unsafe { ffi::am_convert_size(format, self.rate, &mut frames) })?;
        let mut output = buffer(samples(frames, self.channels)?)?;
        check(unsafe {
            ffi::am_convert(
                format,
                input.as_ptr(),
                self.rate,
                self.channels,
                output.as_mut_ptr(),
                output.len(),
            )
        })?;
        self.clip(output)
    }

    fn asset(&mut self, clip: Clip) -> Result<&mut Asset, Error> {
        self.assets
            .get_mut(clip.slot)
            .filter(|a| {
                clip.session == self.id && clip.generation == a.generation && a.data.is_some()
            })
            .ok_or(Error::StaleId)
    }

    pub fn release(&mut self, clip: Clip) -> Result<(), Error> {
        self.asset(clip)?.data = None;
        Ok(())
    }

    pub fn play(&mut self, clip: Clip, cue: Cue) -> Result<Voice, Error> {
        let pcm = self.asset(clip)?.data.clone().ok_or(Error::StaleId)?;
        let c = ffi::Cue {
            pcm: pcm.as_ptr(),
            frames: (pcm.len() / self.channels as usize) as u64,
            start: cue.start,
            fade: cue.fade,
            bus: cue.bus,
            repeat: cue.repeat.into(),
            gain: cue.gain,
            pan: cue.pan,
        };
        let mut raw = ffi::Voice::default();
        check(unsafe { ffi::am_play(self.mixer.as_ptr(), c, &mut raw) })?;
        self.voices[raw.slot as usize] = Some(Playing {
            generation: raw.generation,
            _data: Some(pcm),
            synth: None,
        });
        Ok(Voice {
            session: self.id,
            raw,
        })
    }

    pub fn stop(&mut self, voice: Voice, frame: u64) -> Result<(), Error> {
        let valid = self
            .voices
            .get(voice.raw.slot as usize)
            .and_then(Option::as_ref)
            .is_some_and(|v| v.generation == voice.raw.generation);
        if self.id != voice.session || !valid {
            return Err(Error::StaleId);
        }
        check(unsafe { ffi::am_stop(self.mixer.as_ptr(), voice.raw, frame) })?;
        if let Some(synth) = self.voices[voice.raw.slot as usize]
            .as_mut()
            .and_then(|v| v.synth.as_mut())
        {
            synth.until = synth.until.min(frame);
        }
        Ok(())
    }

    pub fn stop_all(&mut self) {
        self.track = None;
        let now = self.next_frame();
        for synth in self
            .voices
            .iter_mut()
            .flatten()
            .filter_map(|v| v.synth.as_mut())
        {
            synth.until = synth.until.min(now);
        }
        self.mix_epoch = self.mix_epoch.wrapping_add(1);
        unsafe { ffi::am_stop_all(self.mixer.as_ptr()) }
    }

    pub fn bus_gain(&mut self, bus: u32, gain: f32) -> Result<(), Error> {
        check(unsafe { ffi::am_bus_gain(self.mixer.as_ptr(), bus, gain) })
    }

    pub fn poll(&mut self) -> Option<Event> {
        let mut e = ffi::Event::default();
        if unsafe { ffi::am_poll(self.mixer.as_ptr(), &mut e) } == 0 {
            return None;
        }
        let kind = match e.kind {
            0 => EventKind::Started,
            1 => EventKind::Ended,
            2 => EventKind::Stopped,
            3 => EventKind::Cancelled,
            _ => unreachable!("未知の音声イベント"),
        };
        if kind != EventKind::Started {
            self.voices[e.voice.slot as usize] = None;
        }
        Some(Event {
            voice: Voice {
                session: self.id,
                raw: e.voice,
            },
            frame: e.frame,
            kind,
        })
    }

    pub fn render(&mut self, output: &mut [f32]) -> Result<(), Error> {
        self.render_into(output, false)
    }

    fn render_into(&mut self, output: &mut [f32], wait: bool) -> Result<(), Error> {
        if output.len() % self.channels as usize != 0 {
            return Err(Error::Invalid);
        }
        let frames =
            u32::try_from(output.len() / self.channels as usize).map_err(|_| Error::Capacity)?;
        self.generate(frames)?;
        check(unsafe { ffi::am_render(self.mixer.as_ptr(), output.as_mut_ptr(), frames) })?;
        self.mix_track(output, wait)
    }

    pub fn render_wav(&mut self, frames: u32) -> Result<(Vec<u8>, u64), Error> {
        if self.output.is_some() {
            return Err(Error::Invalid);
        }
        let format = ffi::Format {
            rate: self.rate,
            channels: self.channels,
            frames: frames.into(),
        };
        let mut bytes = 0;
        check(unsafe { ffi::am_wav_size(format, &mut bytes) })?;
        let mut result = buffer(bytes)?;
        let mut scratch = buffer(samples(frames.into(), self.channels)?)?;
        let mut clipped = 0;
        self.render_into(&mut scratch, true)?;
        check(unsafe {
            ffi::am_wav_write(
                format,
                scratch.as_ptr(),
                result.as_mut_ptr(),
                result.len(),
                &mut clipped,
            )
        })?;
        Ok((result, clipped))
    }
}

#[cfg(test)]
pub(crate) fn owns(export: &crate::stdlib::GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.audio.")
}

#[cfg(test)]
mod tests;
