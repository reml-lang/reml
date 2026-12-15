//! ゲームが保持するのは描画許可だけ。窓は通知の取り消しと接続の寿命を管理する。
use super::*;
use crate::profile_gui::Waker;
use std::{ptr, rc::Rc};

type Raw = *mut c_void;
extern "C" {
    fn wh_wayland_surface(window: Raw) -> Raw;
    fn gh_wayland_request(surface: Raw, notify: extern "C" fn(Raw), data: Raw) -> Raw;
    fn gh_wayland_cancel(frame: Raw);
}

pub(in crate::profile_gui) struct Signal {
    pub(in crate::profile_gui) focused: bool,
    pub(in crate::profile_gui) fullscreen: Cell<bool>,
    pub(in crate::profile_gui) ready: Cell<bool>,
    pub(in crate::profile_gui) paused: Cell<bool>,
    pending: Cell<Raw>,
    waker: Waker,
}
pub(super) struct Clock(Rc<Signal>);

extern "C" fn done(data: Raw) {
    // SAFETY: Clock が通知を取り消すまで Signal のアドレスを維持する。
    let signal = unsafe { &*data.cast::<Signal>() };
    signal.pending.set(ptr::null_mut());
    if !signal.paused.get() {
        signal.ready.set(true);
        let _ = signal.waker.wake();
    }
}

impl Clock {
    pub(super) fn new(focused: bool, fullscreen: bool, waker: Waker) -> Self {
        Self(Rc::new(Signal {
            focused,
            fullscreen: Cell::new(fullscreen),
            ready: Cell::new(true),
            paused: Cell::new(false),
            pending: Cell::new(ptr::null_mut()),
            waker,
        }))
    }
    pub(super) fn update_fullscreen(&self, fullscreen: bool) {
        if self.0.fullscreen.replace(fullscreen) != fullscreen && self.busy() {
            // 寸法が変わらない遷移も、ゲームが休止中でも通知する。
            let _ = self.0.waker.wake();
        }
    }
    pub(super) fn busy(&self) -> bool {
        Rc::strong_count(&self.0) > 1
    }
    pub(super) fn signal(&self) -> Rc<Signal> {
        self.0.clone()
    }
    pub(super) unsafe fn schedule(&self, window: Raw) -> Result<(), GuiError> {
        if !self.busy() || self.0.paused.get() || !self.0.pending.get().is_null() {
            return Ok(());
        }
        // SAFETY: UI スレッドで生存中の窓に対し、提示前に1回だけ予約する。
        let frame = unsafe {
            gh_wayland_request(
                wh_wayland_surface(window),
                done,
                Rc::as_ptr(&self.0).cast_mut().cast(),
            )
        };
        if frame.is_null() {
            return Err(GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.display_link",
                "Wayland の表示更新通知を登録できません。",
            ));
        }
        self.0.pending.set(frame);
        Ok(())
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        // SAFETY: 通知済みなら NULL。窓と接続が有効なうちに取り消す。
        unsafe { gh_wayland_cancel(self.0.pending.replace(ptr::null_mut())) }
    }
}
