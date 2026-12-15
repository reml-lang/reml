//! 短い録音用。入力コールバックは事前確保した領域に一方向に書くだけ。
use super::{ah_create, ah_destroy, ah_start, ah_stop, ah_take_events, check, Format};
use crate::profile_audio::{buffer, ffi, Error, Session};
use std::ffi::{c_int, c_void};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

extern "C" {
    fn ah_open_input(
        host: *mut c_void,
        index: u32,
        request: Format,
        capture: unsafe extern "C" fn(*mut c_void, *const f32, u32, u32),
        user: *mut c_void,
    ) -> c_int;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeId {
    session: u64,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Poll,
    Manual,
    Cancel,
    Wait,
}

impl Stop {
    pub fn from_mode(mode: u8) -> Result<Self, Error> {
        match mode {
            0 => Ok(Self::Poll),
            1 => Ok(Self::Manual),
            2 => Ok(Self::Cancel),
            3 => Ok(Self::Wait),
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Reason {
    Limit,
    Manual,
    Cancelled,
    Interrupted,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub start: usize,
    pub frames: usize,
}

#[derive(Debug)]
pub struct Take {
    pub id: TakeId,
    pub reason: Reason,
    pub gaps: Vec<Gap>,
    rate: u32,
    channels: usize,
    pcm: Vec<f32>,
    saved: bool,
}

#[derive(Debug)]
pub struct SavedTake {
    pub id: TakeId,
    pub path: PathBuf,
    pub frames: usize,
    pub clipped: u64,
}

impl Take {
    pub fn frames(&self) -> usize {
        self.pcm.len() / self.channels
    }

    pub fn recoverable(&self) -> bool {
        self.frames() > self.gaps.iter().map(|g| g.frames).sum::<usize>()
    }

    /// 欠落のある素材は個別に回収できるが、完了した録音として保存しない。
    pub fn samples(&self) -> &[f32] {
        &self.pcm
    }

    pub fn waveform(&self, columns: usize) -> Vec<(f32, f32)> {
        let count = columns.min(self.frames());
        (0..count)
            .map(|i| {
                let start = i * self.frames() / count * self.channels;
                let end = (i + 1) * self.frames() / count * self.channels;
                self.pcm[start..end]
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| {
                        (lo.min(v), hi.max(v))
                    })
            })
            .collect()
    }

    pub fn save(&mut self, path: &Path, granted: bool) -> Result<SavedTake, Error> {
        if !granted {
            return Err(Error::Denied);
        }
        if self.saved {
            return Err(Error::StaleId);
        }
        if !matches!(self.reason, Reason::Limit | Reason::Manual) || self.frames() == 0 {
            return Err(Error::Interrupted);
        }
        let format = ffi::Format {
            rate: self.rate,
            channels: self.channels as u32,
            frames: self.frames() as u64,
        };
        let mut size = 0;
        super::super::check(unsafe { ffi::am_wav_size(format, &mut size) })?;
        let mut bytes = buffer(size)?;
        let mut clipped = 0;
        super::super::check(unsafe {
            ffi::am_wav_write(
                format,
                self.pcm.as_ptr(),
                bytes.as_mut_ptr(),
                size,
                &mut clipped,
            )
        })?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut staged = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::File)?;
        staged
            .write_all(&bytes)
            .and_then(|_| staged.as_file().sync_all())
            .map_err(|_| Error::File)?;
        staged.persist_noclobber(path).map_err(|_| Error::File)?;
        self.saved = true;
        Ok(SavedTake {
            id: self.id,
            path: path.to_owned(),
            frames: self.frames(),
            clipped,
        })
    }
}

struct InputBuffer {
    samples: Vec<AtomicU32>,
    channels: usize,
    written: AtomicUsize,
    peak: AtomicU32,
}

impl InputBuffer {
    fn new(channels: usize, frames: u32) -> Result<Self, Error> {
        let n = (frames as usize)
            .checked_mul(channels)
            .ok_or(Error::Capacity)?;
        if n == 0 {
            return Err(Error::Invalid);
        }
        if n > 16 * 1024 * 1024 {
            return Err(Error::Capacity);
        }
        let mut samples = Vec::new();
        samples.try_reserve_exact(n).map_err(|_| Error::Capacity)?;
        samples.resize_with(n, AtomicU32::default);
        Ok(Self {
            samples,
            channels,
            written: AtomicUsize::new(0),
            peak: AtomicU32::new(0),
        })
    }

    fn push(&self, input: Option<&[f32]>, frames: usize) {
        let start = self.written.load(Ordering::Relaxed);
        let end = start + (self.samples.len() - start).min(frames.saturating_mul(self.channels));
        let mut peak = 0f32;
        for (i, dst) in self.samples[start..end].iter().enumerate() {
            let v = input.and_then(|x| x.get(i)).copied().unwrap_or(f32::NAN);
            if v.is_finite() {
                peak = peak.max(v.abs());
            }
            dst.store(v.to_bits(), Ordering::Relaxed);
        }
        self.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
        self.written.store(end, Ordering::Release);
    }
}

unsafe extern "C" fn capture(user: *mut c_void, src: *const f32, frames: u32, channels: u32) {
    if user.is_null() {
        return;
    }
    // ah_destroy の完了まで保持される。チャンネル不一致も欠落として記録する。
    let input = unsafe { &*user.cast::<InputBuffer>() };
    let data = if src.is_null() || channels as usize != input.channels {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(src, frames as usize * input.channels) })
    };
    input.push(data, frames as usize);
}

pub(crate) struct Recording {
    id: TakeId,
    input: Arc<InputBuffer>,
    host: Option<NonNull<c_void>>,
}

// 制御は Session の排他借用下。入力スレッドが触れるのは InputBuffer の原子値のみ。
unsafe impl Send for Recording {}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Some(host) = self.host.take() {
            unsafe { ah_destroy(host.as_ptr()) };
        }
    }
}

impl Recording {
    fn interrupted(&self) -> bool {
        self.host
            .is_some_and(|h| unsafe { ah_take_events(h.as_ptr()) } & 7 != 0)
    }

    fn finish(mut self, rate: u32, mut reason: Reason) -> Take {
        if let Some(host) = self.host {
            if unsafe { ah_stop(host.as_ptr()) } != 0 || self.interrupted() {
                if reason != Reason::Cancelled {
                    reason = Reason::Interrupted;
                }
            }
            self.host = None;
            unsafe { ah_destroy(host.as_ptr()) };
        }
        let n = if reason == Reason::Cancelled {
            0
        } else {
            self.input.written.load(Ordering::Acquire)
        };
        let channels = self.input.channels;
        let mut pcm = Vec::with_capacity(n);
        let mut gaps: Vec<Gap> = Vec::new();
        for (i, frame) in self.input.samples[..n].chunks_exact(channels).enumerate() {
            let start = pcm.len();
            pcm.extend(
                frame
                    .iter()
                    .map(|s| f32::from_bits(s.load(Ordering::Relaxed))),
            );
            if pcm[start..].iter().any(|v| !v.is_finite()) {
                pcm[start..].fill(0.);
                if let Some(last) = gaps.last_mut().filter(|g| g.start + g.frames == i) {
                    last.frames += 1;
                } else {
                    gaps.push(Gap {
                        start: i,
                        frames: 1,
                    });
                }
            }
        }
        if !gaps.is_empty() && reason != Reason::Interrupted {
            reason = Reason::Missing;
        }
        Take {
            id: self.id,
            reason,
            gaps,
            rate,
            channels,
            pcm,
            saved: false,
        }
    }
}

impl Session {
    fn prepare_input(&self, frames: u32) -> Result<Recording, Error> {
        if self.recording.is_some() {
            return Err(Error::Invalid);
        }
        let generation = self.take_generation.checked_add(1).ok_or(Error::Capacity)?;
        let id = TakeId {
            session: self.id,
            generation,
        };
        Ok(Recording {
            id,
            input: Arc::new(InputBuffer::new(self.channels as usize, frames)?),
            host: None,
        })
    }

    fn install_input(&mut self, recording: Recording) -> TakeId {
        let id = recording.id;
        self.take_generation = id.generation;
        self.recording = Some(recording);
        id
    }

    /// 実入力は明示的な権限の後でのみ OS の状態を検査する。許可ダイアログは出さない。
    pub fn start_input(&mut self, launch: u64, frames: u32) -> Result<TakeId, Error> {
        self.start_checked(launch, system_allowed, frames)
    }

    pub fn start_interpreted_input(
        &mut self,
        provider: reml_contracts::stdlib::v3::GraphicsProfileProvider,
        granted: bool,
        frames: u32,
    ) -> Result<TakeId, Error> {
        use crate::launch_capability_abi::{
            reml_capture_graphics_launch_v5, reml_release_launch_capabilities_v1,
            with_native_launch_capabilities,
        };
        use reml_contracts::stdlib::v3::{
            GraphicsProfileProvider, AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK,
        };
        let mask = match provider {
            GraphicsProfileProvider::System => AUDIO_SYSTEM_MASK,
            GraphicsProfileProvider::Conformance => AUDIO_CONFORMANCE_MASK,
        };
        let grants = if granted { "audio.input@stable" } else { "" };
        let launch = with_native_launch_capabilities(grants.into(), || {
            reml_capture_graphics_launch_v5(mask)
        });
        let result = self.start_input(launch, frames);
        reml_release_launch_capabilities_v1(launch);
        result
    }

    fn start_checked(
        &mut self,
        launch: u64,
        os_authorized: impl FnOnce() -> bool,
        frames: u32,
    ) -> Result<TakeId, Error> {
        use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
        let (mask, grant) =
            crate::launch_capability_abi::native_graphics_launch(launch, "audio.input")
                .ok_or(Error::ProviderMissing)?;
        let virtual_input = match mask & (AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK) {
            AUDIO_CONFORMANCE_MASK => true,
            AUDIO_SYSTEM_MASK => false,
            _ => return Err(Error::ProviderMissing),
        };
        if !virtual_input
            && (grant != Some(reml_mir::CapabilityStage::Stable) || !os_authorized())
        {
            return Err(Error::Denied);
        }
        let mut recording = self.prepare_input(frames)?;
        let mut raw = std::ptr::null_mut();
        check(unsafe { ah_create(virtual_input.into(), &mut raw) })?;
        recording.host = Some(NonNull::new(raw).ok_or(Error::Engine)?);
        let format = Format {
            rate: self.rate,
            channels: self.channels,
            period: 0,
        };
        check(unsafe {
            ah_open_input(
                raw,
                u32::MAX,
                format,
                capture,
                Arc::as_ptr(&recording.input).cast_mut().cast(),
            )
        })?;
        check(unsafe { ah_start(raw) })?;
        Ok(self.install_input(recording))
    }

    pub fn input_level(&self, id: TakeId) -> Result<(usize, f32), Error> {
        let r = self
            .recording
            .as_ref()
            .filter(|r| r.id == id)
            .ok_or(Error::StaleId)?;
        Ok((
            r.input.written.load(Ordering::Acquire) / r.input.channels,
            f32::from_bits(r.input.peak.swap(0, Ordering::AcqRel)),
        ))
    }

    /// 期限と手動停止を直列化する。待機は制御側だけで行い、入力の進捗が止まったら
    /// 所有者に制御を戻す。タイムアウト後も手動停止または取消しができる。
    pub fn finish_input(&mut self, id: TakeId, stop: Stop) -> Result<Option<Take>, Error> {
        if stop == Stop::Wait {
            return self
                .wait_input(id, std::time::Duration::from_secs(2))
                .map(Some);
        }
        self.poll_input(id, stop)
    }

    fn wait_input(&mut self, id: TakeId, timeout: std::time::Duration) -> Result<Take, Error> {
        use std::time::{Duration, Instant};
        let mut progress = Instant::now();
        let mut previous = 0;
        loop {
            if let Some(take) = self.poll_input(id, Stop::Poll)? {
                return Ok(take);
            }
            let r = self.recording.as_ref().ok_or(Error::StaleId)?;
            let written = r.input.written.load(Ordering::Acquire);
            if written != previous {
                previous = written;
                progress = Instant::now();
            } else if progress.elapsed() >= timeout {
                return Err(Error::TooLate);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn poll_input(&mut self, id: TakeId, stop: Stop) -> Result<Option<Take>, Error> {
        let r = self
            .recording
            .as_ref()
            .filter(|r| r.id == id)
            .ok_or(Error::StaleId)?;
        let reason = if stop == Stop::Cancel {
            Reason::Cancelled
        } else if r.interrupted() {
            Reason::Interrupted
        } else if r.input.written.load(Ordering::Acquire) == r.input.samples.len() {
            Reason::Limit
        } else if stop == Stop::Manual {
            Reason::Manual
        } else {
            return Ok(None);
        };
        Ok(Some(
            self.recording.take().unwrap().finish(self.rate, reason),
        ))
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn system_allowed() -> bool {
    use objc2::runtime::AnyClass;
    use objc2_foundation::{NSBundle, NSString};
    use std::sync::OnceLock;
    if NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("NSMicrophoneUsageDescription"))
        .is_none()
    {
        return false;
    }
    static AV: OnceLock<Option<libloading::Library>> = OnceLock::new();
    // OS の固定のフレームワークから読み取る。ライブラリはクラスより長く保持する。
    unsafe {
        let Some(av) = AV.get_or_init(|| {
            libloading::Library::new(
                "/System/Library/Frameworks/AVFoundation.framework/AVFoundation",
            )
            .ok()
        }) else {
            return false;
        };
        let Ok(symbol) = av.get::<*const *const NSString>(b"AVMediaTypeAudio\0") else {
            return false;
        };
        let Some(class) = AnyClass::get(c"AVCaptureDevice") else {
            return false;
        };
        let media = **symbol;
        if media.is_null() {
            return false;
        }
        let status: isize = objc2::msg_send![class, authorizationStatusForMediaType: media];
        status == 3 // AVAuthorizationStatusAuthorized
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn system_allowed() -> bool {
    // このホストはシステムの入力許可との照合が済むまで仮想入力に限定する。
    false
}

#[cfg(test)]
mod tests;
