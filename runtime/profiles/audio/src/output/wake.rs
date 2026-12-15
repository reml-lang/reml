//! 通知先は制御側だけが所有する。機器のコールバックには追加の呼び出しを置かない。
use super::{Error, Queue, Session};
use crate::profile_gui::{Window, WindowWaker};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const IDLE: u64 = u64::MAX;
const END: u64 = u64::MAX - 1;

pub(super) struct Notifier {
    key: crate::profile_gui::WindowKey,
    target: Arc<AtomicU64>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Notifier {
    fn drop(&mut self) {
        self.target.store(END, Ordering::Release);
        if let Some(thread) = self.worker.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

impl Notifier {
    fn new(
        queue: Arc<Queue>,
        window: WindowWaker,
        key: crate::profile_gui::WindowKey,
    ) -> Result<Self, Error> {
        let target = Arc::new(AtomicU64::new(IDLE));
        let requested = target.clone();
        let worker = thread::Builder::new()
            .name("reml-audio-wake".into())
            .spawn(move || {
                let mut last = None;
                let mut since = Instant::now();
                loop {
                    let frame = requested.load(Ordering::Acquire);
                    if frame == END {
                        break;
                    }
                    if frame == IDLE {
                        last = None;
                        thread::park();
                        continue;
                    }
                    let read = queue.read.load(Ordering::Acquire);
                    if last != Some((frame, read)) {
                        since = Instant::now();
                        last = Some((frame, read));
                    }
                    // 不通のときも制御側を起こし、機器の状態を検査できるようにする。
                    if read < frame && since.elapsed() < Duration::from_secs(2) {
                        thread::park_timeout(Duration::from_millis(2));
                        continue;
                    }
                    if requested
                        .compare_exchange(frame, IDLE, Ordering::AcqRel, Ordering::Relaxed)
                        .is_ok()
                        && window.wake().is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|_| Error::Engine)?;
        Ok(Self {
            key,
            target,
            worker: Some(worker),
        })
    }
}

impl Session {
    pub fn watch_window(&mut self, window: &Window) -> Result<(), Error> {
        let out = self.output.as_mut().ok_or(Error::NoDevice)?;
        if !out.wake.as_ref().is_some_and(|n| n.key == window.key()) {
            out.wake = Some(Notifier::new(
                out.queue.clone(),
                window.waker(),
                window.key(),
            )?);
        }
        Ok(())
    }

    /// 待機開始前でも読出し済みなら通知する。通知を受けたら poll で全件取り出す。
    pub fn wake_at_remaining(&mut self, frames: u32) -> Result<(), Error> {
        let out = self.output.as_mut().ok_or(Error::NoDevice)?;
        out.available()?;
        let wake = out.wake.as_ref().ok_or(Error::Invalid)?;
        let worker = wake.worker.as_ref().ok_or(Error::Invalid)?;
        if worker.is_finished() {
            return Err(Error::StaleId);
        }
        let threshold = u64::from(frames) * out.queue.channels as u64;
        let target = out
            .queue
            .write
            .load(Ordering::Acquire)
            .saturating_sub(threshold);
        wake.target.store(target, Ordering::Release);
        worker.thread().unpark();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_audio::{Cue, EventKind};
    use crate::profile_gui::{self as gui, ApplicationOptions, Input, Received, Wait};
    use reml_contracts::stdlib::v3::GraphicsProfileProvider;

    #[test]
    fn completion_wakes_an_idle_window_without_losing_events() {
        let app = gui::application(ApplicationOptions {
            identifier: "test.sound.wake".into(),
            display_name: "音声通知".into(),
            background: true,
        })
        .unwrap();
        let win = gui::conformance_window(&app).unwrap();
        let other = gui::conformance_window(&app).unwrap();
        let stream = gui::events(&app).unwrap();
        while stream.receive(Wait::Poll).unwrap() != Received::Empty {}
        let mut s = Session::offline(48000, 1, 1, 1, 1).unwrap();
        s.connect_interpreted_output(GraphicsProfileProvider::Conformance, false)
            .unwrap();
        s.watch_window(&other).unwrap();
        s.watch_window(&win).unwrap();
        let clip = s.clip(vec![0.0; 320]).unwrap();
        for drained in [false, true] {
            s.play(clip, Cue::at(s.next_frame())).unwrap();
            assert_eq!(s.pump(320), Ok(320));
            if drained {
                s.wait_output(0).unwrap();
            }
            s.wake_at_remaining(0).unwrap();
            let Received::Event(event) = stream
                .receive(Wait::Until(Instant::now() + Duration::from_secs(2)))
                .unwrap()
            else {
                panic!("通知なし")
            };
            assert_eq!((event.window, event.input), (Some(win.key()), Input::Wake));
            assert_eq!(s.poll().unwrap().kind, EventKind::Started);
            assert_eq!(s.poll().unwrap().kind, EventKind::Ended);
            assert!(s.poll().is_none());
        }
        drop(win);
        s.wake_at_remaining(0).unwrap();
        assert_eq!(
            stream
                .receive(Wait::Until(Instant::now() + Duration::from_millis(20)))
                .unwrap(),
            Received::Empty
        );
        s.watch_window(&other).unwrap();
        s.wake_at_remaining(0).unwrap();
        let Received::Event(event) = stream
            .receive(Wait::Until(Instant::now() + Duration::from_secs(2)))
            .unwrap()
        else {
            panic!("切り替え先に通知なし")
        };
        assert_eq!(
            (event.window, event.input),
            (Some(other.key()), Input::Wake)
        );
        s.disconnect_output().unwrap();
        assert_eq!(s.wake_at_remaining(0), Err(Error::NoDevice));
        drop(other);
        gui::close(app).unwrap();
    }
}
