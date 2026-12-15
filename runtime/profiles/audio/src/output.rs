//! 機器は用意済みの PCM だけを受け取る。制御側のミキサーや所有者表には触れない。
use super::{Error, Session};
use std::ffi::{c_int, c_void};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub mod input;
mod wake;

#[cfg(test)]
mod timing;

#[repr(C)]
#[derive(Clone, Copy)]
struct Format {
    rate: u32,
    channels: u32,
    period: u32,
}

extern "C" {
    fn ah_create(provider: c_int, out: *mut *mut c_void) -> c_int;
    fn ah_open(
        host: *mut c_void,
        index: u32,
        request: Format,
        render: unsafe extern "C" fn(*mut c_void, *mut f32, u32, u32),
        user: *mut c_void,
    ) -> c_int;
    fn ah_start(host: *mut c_void) -> c_int;
    fn ah_stop(host: *mut c_void) -> c_int;
    fn ah_take_events(host: *mut c_void) -> u32;
    fn ah_destroy(host: *mut c_void);
    fn am_limit(samples: *mut f32, count: usize) -> u64;
}

fn check(code: i32) -> Result<(), Error> {
    Err(match code {
        0 => return Ok(()),
        1 => Error::Invalid,
        2 => Error::NoDevice,
        5 => Error::Interrupted,
        6 => Error::Capacity,
        _ => Error::Engine,
    })
}

// 書き手は制御側一つ、読み手は機器一つ。連続した完全なフレームだけを公開する。
struct Queue {
    data: Box<[AtomicU32]>,
    channels: usize,
    write: AtomicU64,
    read: AtomicU64,
    missing: AtomicU64,
    #[cfg(test)]
    probe: std::sync::OnceLock<timing::Probe>,
}

impl Queue {
    fn new(frames: u32, channels: u32) -> Self {
        let n = frames as usize * channels as usize;
        Self {
            data: (0..n).map(|_| AtomicU32::new(0)).collect(),
            channels: channels as usize,
            write: AtomicU64::new(0),
            read: AtomicU64::new(0),
            missing: AtomicU64::new(0),
            #[cfg(test)]
            probe: std::sync::OnceLock::new(),
        }
    }

    fn free(&self) -> usize {
        let sent = self.read.load(Ordering::Acquire);
        self.data.len() - (self.write.load(Ordering::Relaxed) - sent) as usize
    }

    fn push(&self, input: &[f32]) {
        let write = self.write.load(Ordering::Relaxed);
        for (i, value) in input.iter().enumerate() {
            self.data[(write as usize + i) % self.data.len()]
                .store(value.to_bits(), Ordering::Relaxed);
        }
        self.write
            .store(write + input.len() as u64, Ordering::Release);
    }

    fn pull(&self, output: &mut [f32]) {
        let read = self.read.load(Ordering::Relaxed);
        let count = output
            .len()
            .min((self.write.load(Ordering::Acquire) - read) as usize);
        for (i, value) in output[..count].iter_mut().enumerate() {
            *value = f32::from_bits(
                self.data[(read as usize + i) % self.data.len()].load(Ordering::Relaxed),
            );
        }
        output[count..].fill(0.0);
        self.read.store(read + count as u64, Ordering::Release);
        self.missing.fetch_add(
            ((output.len() - count) / self.channels) as u64,
            Ordering::Relaxed,
        );
    }
}

unsafe extern "C" fn render(user: *mut c_void, dst: *mut f32, frames: u32, channels: u32) {
    if frames == 0 {
        return;
    }
    // ah_open は要求したチャンネル数で、ah_destroy が戻るまでの間だけ呼ぶ。
    let queue = unsafe { &*user.cast::<Queue>() };
    #[cfg(test)]
    let timing = queue
        .probe
        .get()
        .map(|p| (p, Instant::now(), queue.missing.load(Ordering::Relaxed)));
    let out = unsafe { std::slice::from_raw_parts_mut(dst, frames as usize * channels as usize) };
    if channels as usize == queue.channels {
        queue.pull(out)
    } else {
        out.fill(0.0)
    }
    #[cfg(test)]
    if let Some((probe, begin, missing)) = timing {
        probe.record(
            frames,
            begin.elapsed(),
            queue.missing.load(Ordering::Relaxed) != missing,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Device {
    System,
    Virtual,
}

pub struct Output {
    wake: Option<wake::Notifier>,
    host: NonNull<c_void>,
    queue: Arc<Queue>,
    discarded: u64,
    scratch: Vec<f32>,
    session: u64,
    started: bool,
    lost: bool,
    clipped: u64,
}

impl Drop for Output {
    fn drop(&mut self) {
        drop(self.wake.take());
        unsafe { ah_destroy(self.host.as_ptr()) };
    }
}

impl Output {
    pub fn open(
        session: &Session,
        provider: Device,
        launch: u64,
        capacity: u32,
    ) -> Result<Self, Error> {
        use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
        let (mask, grant) =
            crate::launch_capability_abi::native_graphics_launch(launch, "audio.output")
                .ok_or(Error::ProviderMissing)?;
        let expected = if provider == Device::System {
            AUDIO_SYSTEM_MASK
        } else {
            AUDIO_CONFORMANCE_MASK
        };
        if mask & (AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK) != expected {
            return Err(Error::ProviderMissing);
        }
        if provider == Device::System && grant != Some(reml_mir::CapabilityStage::Stable)
        {
            return Err(Error::Denied);
        }
        if capacity == 0 || capacity > session.rate {
            return Err(Error::Invalid);
        }
        let mut host = std::ptr::null_mut();
        check(unsafe { ah_create((provider == Device::Virtual).into(), &mut host) })?;
        let out = Self {
            wake: None,
            host: NonNull::new(host).ok_or(Error::Engine)?,
            queue: Arc::new(Queue::new(capacity, session.channels)),
            discarded: 0,
            scratch: vec![0.0; capacity as usize * session.channels as usize],
            session: session.id,
            started: false,
            lost: false,
            clipped: 0,
        };
        let format = Format {
            rate: session.rate,
            channels: session.channels,
            period: 0,
        };
        check(unsafe {
            ah_open(
                host,
                u32::MAX,
                format,
                render,
                Arc::as_ptr(&out.queue).cast_mut().cast(),
            )
        })?;
        Ok(out)
    }

    fn available(&mut self) -> Result<(), Error> {
        if unsafe { ah_take_events(self.host.as_ptr()) } & (1 | 4) != 0 {
            self.lost = true;
        }
        if self.lost {
            return Err(Error::Interrupted);
        }
        Ok(())
    }

    pub fn fill(&mut self, session: &mut Session, frames: u32) -> Result<u32, Error> {
        self.fill_track(session, frames, false)
    }

    fn fill_track(&mut self, session: &mut Session, frames: u32, wait: bool) -> Result<u32, Error> {
        if self.session != session.id {
            return Err(Error::StaleId);
        }
        self.available()?;
        let count = (self.queue.free() / self.queue.channels).min(frames as usize);
        if count == 0 {
            return Ok(0);
        }
        let pcm = &mut self.scratch[..count * self.queue.channels];
        session.render_into(pcm, wait)?;
        self.clipped += unsafe { am_limit(pcm.as_mut_ptr(), pcm.len()) };
        self.queue.push(pcm);
        if !self.started {
            check(unsafe { ah_start(self.host.as_ptr()) })?;
            self.started = true;
        }
        Ok(count as u32)
    }

    #[cfg(test)]
    pub(super) fn recent_samples(&self, count: usize) -> Vec<f32> {
        let size = self.queue.data.len();
        let end = self.queue.write.load(Ordering::Acquire) as usize;
        assert!(count <= size && count <= end);
        (end - count..end)
            .map(|i| f32::from_bits(self.queue.data[i % size].load(Ordering::Relaxed)))
            .collect()
    }

    pub fn delivered(&self) -> u64 {
        (self.queue.read.load(Ordering::Acquire) - self.discarded) / self.queue.channels as u64
    }
    pub fn missing(&self) -> u64 {
        self.queue.missing.load(Ordering::Acquire)
    }
    pub fn clipped(&self) -> u64 {
        self.clipped
    }

    /// 機器からの読出しを止め、まだ受け取られていない標本を残す。
    pub fn pause(&mut self) -> Result<(), Error> {
        self.available()?;
        if !self.started {
            return Err(Error::Invalid);
        }
        check(unsafe { ah_stop(self.host.as_ptr()) })?;
        self.started = false;
        Ok(())
    }

    /// 既に供給した範囲から再開する。空の状態で再開するには fill を使う。
    pub fn resume(&mut self) -> Result<(), Error> {
        self.available()?;
        if self.started || self.queue.free() == self.queue.data.len() {
            return Err(Error::Invalid);
        }
        check(unsafe { ah_start(self.host.as_ptr()) })?;
        self.started = true;
        Ok(())
    }

    pub fn wait(&mut self, timeout: Duration) -> Result<(), Error> {
        let start = Instant::now();
        while self.queue.free() != self.queue.data.len() {
            self.available()?;
            if start.elapsed() >= timeout {
                return Err(Error::TooLate);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.available()
    }

    pub fn stop(&mut self) -> Result<(), Error> {
        drop(self.wake.take());
        check(unsafe { ah_stop(self.host.as_ptr()) })?;
        self.started = false;
        let written = self.queue.write.load(Ordering::Relaxed);
        self.discarded += written - self.queue.read.swap(written, Ordering::AcqRel);
        Ok(())
    }
}

impl Session {
    /// 各経路で解決済みの起動情報を受け取り、別の機器への暗黙の切替を許さない。
    pub fn connect_output(&mut self, launch: u64) -> Result<(), Error> {
        use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
        let (mask, _) =
            crate::launch_capability_abi::native_graphics_launch(launch, "audio.output")
                .ok_or(Error::ProviderMissing)?;
        let provider = match mask & (AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK) {
            AUDIO_SYSTEM_MASK => Device::System,
            AUDIO_CONFORMANCE_MASK => Device::Virtual,
            _ => return Err(Error::ProviderMissing),
        };
        if self.output.is_some() {
            return Err(Error::Invalid);
        }
        self.output = Some(Output::open(self, provider, launch, self.rate / 10)?);
        Ok(())
    }

    /// MIR の実行ホストが検査した提供元と権限だけを使う。親プロセスの権限は継承しない。
    pub fn connect_interpreted_output(
        &mut self,
        provider: reml_contracts::stdlib::v3::GraphicsProfileProvider,
        granted: bool,
    ) -> Result<(), Error> {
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
        let grants = if granted { "audio.output@stable" } else { "" };
        let launch = with_native_launch_capabilities(grants.into(), || {
            reml_capture_graphics_launch_v5(mask)
        });
        let result = self.connect_output(launch);
        reml_release_launch_capabilities_v1(launch);
        result
    }

    /// 空き容量を超える要求では、受け付けたフレーム数だけ時刻を進める。
    pub fn pump(&mut self, frames: u32) -> Result<u32, Error> {
        self.supply(frames, false)
    }

    fn supply(&mut self, frames: u32, wait: bool) -> Result<u32, Error> {
        let mut output = self.output.take().ok_or(Error::NoDevice)?;
        let result = output.fill_track(self, frames, wait);
        self.output = Some(output);
        result
    }

    /// CLI 用。機器が進まなければ失敗を返し、無期限には待たない。
    pub fn wait_output(&mut self, frames: u32) -> Result<(), Error> {
        self.queue_output(frames)?;
        self.output
            .as_mut()
            .ok_or(Error::NoDevice)?
            .wait(Duration::from_secs(2))
    }

    /// 次の区間を予約できるよう、送信済みの音を消費し切る前に戻る。
    pub fn queue_output(&mut self, mut frames: u32) -> Result<(), Error> {
        const TIMEOUT: Duration = Duration::from_secs(2);
        let mut progress = Instant::now();
        while frames > 0 {
            // 待機型の再生では読み込み待ちを欠落扱いにしない。
            let count = self.supply(frames, true)?;
            if count > 0 {
                frames -= count;
                progress = Instant::now();
            } else if progress.elapsed() >= TIMEOUT {
                return Err(Error::TooLate);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(())
    }

    pub fn disconnect_output(&mut self) -> Result<(), Error> {
        self.output.take().ok_or(Error::NoDevice)?.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_capability_abi::{
        reml_capture_graphics_launch_v5 as capture, reml_release_launch_capabilities_v1 as release,
        with_native_launch_capabilities,
    };
    use crate::profile_audio::Cue;
    use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};

    #[test]
    fn variable_blocks_wrap_and_fill_missing_frames() {
        let q = Queue::new(3, 2);
        q.push(&[0.0, 1.0, 2.0, 3.0]);
        let mut one = [0.0; 2];
        q.pull(&mut one);
        assert_eq!(one, [0.0, 1.0]);
        q.push(&[4.0, 5.0, 6.0, 7.0]);
        let mut four = [1.0; 8];
        q.pull(&mut four);
        assert_eq!(four, [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 0.0, 0.0]);
        assert_eq!(q.missing.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn output_session_waits_stops_and_reopens() {
        let mut s = Session::offline(48000, 2, 1, 1, 1).unwrap();
        let launch =
            with_native_launch_capabilities(String::new(), || capture(AUDIO_CONFORMANCE_MASK));
        assert_eq!(s.pump(1), Err(Error::NoDevice));
        s.connect_output(launch).unwrap();
        assert_eq!(s.render_wav(4), Err(Error::Invalid));
        assert_eq!(s.connect_output(launch), Err(Error::Invalid));
        let clip = s.clip(vec![0.25; 24000]).unwrap();
        let voice = s.play(clip, Cue::at(0)).unwrap();
        assert_eq!(s.pump(5000), Ok(4800));
        let out = s.output.as_mut().unwrap();
        assert_eq!(out.resume(), Err(Error::Invalid));
        out.pause().unwrap();
        assert_eq!(out.pause(), Err(Error::Invalid));
        let paused = out.delivered();
        std::thread::sleep(Duration::from_millis(15));
        assert_eq!(out.delivered(), paused);
        out.resume().unwrap();
        s.stop(voice, 5120).unwrap();
        s.wait_output(5300).unwrap();
        assert_eq!(s.next_frame(), 10100);
        assert_eq!(s.output.as_ref().unwrap().delivered(), 10100);
        assert_eq!(s.poll().unwrap().kind, super::super::EventKind::Started);
        assert_eq!(s.poll().unwrap().frame, 5120);
        s.output.as_mut().unwrap().lost = true;
        assert_eq!(s.wait_output(1), Err(Error::Interrupted));
        s.disconnect_output().unwrap();
        s.connect_output(launch).unwrap();
        s.wait_output(1).unwrap();
        s.disconnect_output().unwrap();
        assert_eq!(s.next_frame(), 10101);
        release(launch);
    }

    #[test]
    fn output_checks_grants_before_opening_and_can_reconnect() {
        let mut s = Session::offline(48000, 2, 1, 1, 1).unwrap();
        let real = with_native_launch_capabilities(String::new(), || capture(AUDIO_SYSTEM_MASK));
        assert!(matches!(
            Output::open(&s, Device::System, real, 512),
            Err(Error::Denied)
        ));
        assert!(matches!(
            Output::open(&s, Device::Virtual, real, 512),
            Err(Error::ProviderMissing)
        ));
        release(real);

        let launch =
            with_native_launch_capabilities(String::new(), || capture(AUDIO_CONFORMANCE_MASK));
        let clip = s.clip(vec![1.5, -1.5]).unwrap();
        let mut out = Output::open(&s, Device::Virtual, launch, 512).unwrap();
        s.play(clip, Cue::at(63)).unwrap();
        assert_eq!(out.fill(&mut s, 320), Ok(320));
        out.wait(Duration::from_secs(2)).unwrap();
        assert_eq!(out.delivered(), 320);
        assert_eq!(out.clipped(), 2);
        out.lost = true;
        assert_eq!(out.fill(&mut s, 64), Err(Error::Interrupted));
        assert_eq!(s.next_frame(), 320);
        drop(out);
        let mut next = Output::open(&s, Device::Virtual, launch, 512).unwrap();
        assert_eq!(next.fill(&mut s, 127), Ok(127));
        next.wait(Duration::from_secs(2)).unwrap();
        assert_eq!(next.clipped(), 0);
        next.stop().unwrap();
        release(launch);
    }
}
