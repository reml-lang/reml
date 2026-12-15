//! Wayland の接続とイベント待機。窓・入力・描画は AppKit と同じホスト処理を使う。
#[path = "window_host.rs"]
mod host;
pub(super) mod pacing;

use super::{
    closed_window, wrong_thread, ApplicationState, GuiError, GuiErrorKind, WindowLease,
    WindowOptions,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, Weak,
    },
    time::{Duration, Instant},
};

extern "C" {
    fn wh_wayland_initialize() -> i32;
    fn wh_wayland_display() -> *mut c_void;
    fn wh_wayland_configured(window: *mut c_void) -> bool;
    fn wh_wayland_dispatch(timeout_ms: i32) -> i32;
    fn wh_wayland_wake() -> i32;
    fn wh_wayland_shutdown() -> i32;
}

// 接続の開始と終了を他スレッドからの起床と直列化する。待機中はロックを持たない。
static CONNECTION: Mutex<bool> = Mutex::new(false);
struct Connection;
impl Connection {
    fn open() -> Result<Self, GuiError> {
        let mut active = CONNECTION.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: 自分で作成した接続だけを終了する。別スレッドの接続は C 側でも拒否される。
        if *active || !unsafe { wh_wayland_display() }.is_null() {
            return Err(GuiError::new(
                GuiErrorKind::LimitExceeded,
                "profile.gui.primary_active",
                "Wayland 接続は使用中です。",
            ));
        }
        match unsafe { wh_wayland_initialize() } {
            0 => {
                *active = true;
                Ok(Self)
            }
            2 => Err(wrong_thread()),
            _ => Err(GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.session_unavailable",
                "Wayland セッションを初期化できません。",
            )),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut active = CONNECTION.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: UI スレッドで全窓とコンテキストの破棄後に呼ぶ。
        let status = unsafe { wh_wayland_shutdown() };
        *active = status != 0;
        debug_assert_eq!(status, 0);
    }
}

pub(super) fn wake() {
    let active = CONNECTION.lock().unwrap_or_else(|e| e.into_inner());
    if *active {
        // SAFETY: 別スレッドから呼べる起床専用の入口。呼び出し中は接続を保持する。
        unsafe {
            wh_wayland_wake();
        }
    }
}

fn milliseconds(timeout: Option<Duration>) -> i32 {
    timeout.map_or(-1, |t| {
        t.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32
    })
}

fn dispatch(timeout: Option<Duration>) -> Result<(), GuiError> {
    let ms = milliseconds(timeout);
    // SAFETY: 接続を保持中の UI スレッド。通知先は値のコピーだけを実行する。
    host::check(unsafe { wh_wayland_dispatch(ms) })
}

fn wait_configure(window: *mut c_void) -> Result<(), GuiError> {
    let deadline = Instant::now() + Duration::from_secs(5);
    // SAFETY: window は作成中の窓。閉鎖応答は通知から戻ってから処理する。
    while !unsafe { wh_wayland_configured(window) } {
        let Some(timeout) = deadline.checked_duration_since(Instant::now()) else {
            return Err(GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.configure_timeout",
                "Wayland の初回の寸法通知が届きません。",
            ));
        };
        dispatch(Some(timeout))?;
    }
    Ok(())
}

/// 宣言順に描画先、窓、コンテキスト、接続を解放する。
pub(super) struct Application {
    pub(super) surfaces: host::Surfaces,
    windows: BTreeMap<u64, host::Window>,
    seat: std::rc::Weak<super::ime_wayland::Seat>,
    host: host::Context,
    _connection: Connection,
}
impl Application {
    pub(super) fn open() -> Result<Self, GuiError> {
        let connection = Connection::open()?;
        Ok(Self {
            surfaces: host::Surfaces::default(),
            windows: BTreeMap::new(),
            seat: std::rc::Weak::new(),
            host: host::Context::open()?,
            _connection: connection,
        })
    }

    pub(super) fn release_unused_windows(&mut self) {
        self.windows.retain(|_, window| {
            let keep = window.lease.strong_count() != 0 && !window.closed.load(Ordering::Acquire);
            if !keep {
                self.surfaces.remove(window.sink.key);
            }
            keep
        });
    }

    pub(super) fn step(&mut self, timeout: Option<Duration>) -> Result<(), GuiError> {
        #[cfg(reml_gui_ax)]
        self.dispatch_accessible(milliseconds(timeout))?;
        #[cfg(not(reml_gui_ax))]
        dispatch(timeout)?;
        self.release_unused_windows();
        for window in self.windows.values() {
            window.refresh_fullscreen();
        }
        self.flush_presentations()
    }
}

#[cfg(test)]
mod tests {
    use crate::profile_gui::*;
    use std::time::{Duration, Instant};

    fn wait_for(stream: &EventStream, mut matches: impl FnMut(&Event) -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match stream.receive(Wait::Until(until)).unwrap() {
                Received::Event(event) if matches(&event) => return,
                Received::Event(_) => (),
                other => panic!("期限内に通知が届きませんでした {other:?}"),
            }
        }
    }

    #[test]
    #[ignore = "専用の Weston desktop-shell を使う"]
    fn desktop_lifecycle() {
        let mut app = application_for(
            GraphicsProfileProvider::System,
            ApplicationOptions {
                identifier: "org.reml.wayland".into(),
                display_name: "Reml".into(),
                background: false,
            },
        )
        .unwrap();
        let stream = events(&app).unwrap();
        let options = WindowOptions {
            title: "得点".into(),
            width: 192,
            height: 128,
            visible: true,
        };
        let first = window(&mut app, &options).unwrap();
        let second = window(&mut app, &options).unwrap();
        // 未接続の OS 機能が検証用の状態を返さないことを確認する。
        let notice = Notification {
            title: "得点".into(),
            body: "42".into(),
        };
        for error in [
            clipboard(&app).unwrap_err(),
            notify(&app, &notice).unwrap_err(),
            accessibility(&first).unwrap_err(),
        ] {
            assert_eq!(error.kind, GuiErrorKind::Unsupported);
            assert_eq!(error.code, "profile.gui.unsupported");
        }
        assert_eq!(
            first.configure_renderer(Usage::Gui, None).unwrap().renderer,
            Renderer::Cpu
        );
        #[cfg(reml_gui_gpu)]
        if let Some(path) = std::env::var_os("REML_GUI_EGL") {
            // SAFETY: 試験環境で照合済みの EGL を絶対パスで指定する。
            unsafe { app.install_egl(std::path::Path::new(&path)) }.unwrap();
            assert_eq!(
                second
                    .configure_renderer(Usage::Game, None)
                    .unwrap()
                    .renderer,
                Renderer::Gpu
            );
        }
        for target in [&first, &second] {
            let text = target
                .with_resources(|r| {
                    let font = r.font(None, 16.)?;
                    r.text(font, "得点 42")
                })
                .unwrap();
            target
                .with_frame(None, |c| {
                    c.fill(0., 0., 192., 128., 0xff0000ff);
                    c.text(text, 8., 48., 0xffffffff)
                })
                .unwrap()
                .unwrap();
            wait_for(&stream, |e| {
                e.window == Some(target.key())
                    && matches!(e.input, Input::Resize { width:384, height:256, scale } if scale == 2.)
            });
        }
        // 解放通知を処理せずにバッファ数を超える描画を重ねても失敗しない。
        for x in 0..8 {
            first
                .with_frame(None, |c| {
                    c.fill(x as f32, 0., 4., 4., 0xff00ff00);
                    Ok(())
                })
                .unwrap()
                .expect("描画対象");
        }
        with_native(&app.0, |host| {
            assert!(host.pending_presentation(first.key()));
            let deadline = Instant::now() + Duration::from_secs(5);
            while host.pending_presentation(first.key()) {
                let remaining = deadline.checked_duration_since(Instant::now()).unwrap();
                host.step(Some(remaining))?;
            }
            Ok(())
        })
        .unwrap();
        // 専用 Weston には text-input-v3 がない。未対応時に欄を占有しない。
        let field = edit::Field::new(edit::Document::new("日", 32).unwrap());
        let bounds = frame::Rect {
            x: 8.,
            y: 12.,
            width: 120.,
            height: 20.,
        };
        let unavailable = first.set_text_field(Some(&field), bounds, 16.).unwrap_err();
        assert_eq!(unavailable.code, "profile.gui.ime_unavailable");
        assert!(!field.1.get());
        first.set_text_field(None, bounds, 16.).unwrap();

        let waker = stream.waker();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            waker.wake().unwrap();
        });
        wait_for(&stream, |e| e.input == Input::Wake);
        worker.join().unwrap();

        // ヘッドレス Weston には物理キーボードがないため、ゲームへのフォーカスだけを模擬する。
        let pump = with_native(&app.0, |host| host.game_pump(second.key())).unwrap();
        app.0.post(Some(second.key()), Input::Focus(true)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let (_, frame) = pump.borrow_mut().next(&second, false).unwrap();
            if frame.running && frame.draw {
                break;
            }
            assert!(Instant::now() < deadline);
        }
        second
            .with_frame(None, |c| {
                c.fill(0., 0., 192., 128., 0xff004080);
                Ok(())
            })
            .unwrap()
            .unwrap();
        wait_for(&stream, |e| e.input == Input::Wake);
        let (_, next) = pump.borrow_mut().next(&second, false).unwrap();
        assert!(next.draw);
        let (_, paused) = pump.borrow_mut().next(&second, true).unwrap();
        assert!(paused.reset && !paused.running);
        let (_, resumed) = pump.borrow_mut().next(&second, false).unwrap();
        assert!(resumed.reset && resumed.running);
        assert!(!second.is_fullscreen().unwrap());
        for target in [true, false] {
            second.request_fullscreen(target).unwrap();
            assert_ne!(second.is_fullscreen().unwrap(), target);
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                let (_, state) = pump.borrow_mut().next(&second, false).unwrap();
                if second.is_fullscreen().unwrap() == target {
                    assert!(state.reset, "全画面の確定で入力を解除する");
                    assert!(state.draw);
                    break;
                }
                assert!(Instant::now() < until);
            }
            assert!(!first.is_fullscreen().unwrap());
            second
                .with_frame(None, |c| {
                    c.fill(0., 0., 192., 128., 0xff0080ff);
                    Ok(())
                })
                .unwrap()
                .unwrap();
        }
        // 次の通知の前に窓を閉じ、通知先の解放順も確認する。
        second
            .with_frame(None, |c| {
                c.fill(8., 8., 16., 16., 0xffff0000);
                Ok(())
            })
            .unwrap()
            .unwrap();
        let stale = second.request_close().unwrap();
        second.set_revision(1).unwrap();
        assert_eq!(second.reply(stale, true).unwrap(), CloseAction::Cancel);
        let close_id = second.request_close().unwrap();
        assert_eq!(second.reply(stale, true).unwrap(), CloseAction::Ignore);
        assert_eq!(second.reply(close_id, true).unwrap(), CloseAction::Accept);
        assert_eq!(second.reply(close_id, true).unwrap(), CloseAction::Ignore);
        wait_for(&stream, |e| {
            e.window == Some(second.key()) && e.input == Input::Closed
        });
        assert!(second.request_fullscreen(true).is_err());
        assert!(second.is_fullscreen().is_err());
        first
            .with_frame(None, |c| {
                c.fill(8., 8., 16., 16., 0xffff0000);
                Ok(())
            })
            .unwrap()
            .unwrap();
        close(app).unwrap();
        assert_eq!(stream.receive(Wait::Poll).unwrap(), Received::End);
        assert!(first.redraw().is_err());
    }
}
