//! Win32 の UI スレッドで窓を管理し、別スレッドからは待機の解除だけを許す。
#[path = "window_host.rs"]
mod host;

use super::{
    closed_window, wrong_thread, ApplicationState, GuiError, GuiErrorKind, WindowLease,
    WindowOptions,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::c_void,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, Weak,
    },
    time::Duration,
};

type Handle = *mut c_void;
extern "C" {
    fn wh_win32_initialize() -> i32;
    fn wh_win32_loop_open(out: *mut Handle) -> i32;
    fn wh_win32_loop_dispatch(handle: Handle, timeout: i32) -> i32;
    fn wh_win32_loop_wake(handle: Handle) -> i32;
    fn wh_win32_loop_close(handle: Handle) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn SetThreadDpiAwarenessContext(context: Handle) -> Handle;
}

// SAFETY: 起床専用ハンドルの有効期間は WAKE のロックで保護する。
struct Wake(Handle);
unsafe impl Send for Wake {}
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);
pub(super) fn wake() {
    let guard = WAKE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = guard.as_ref() {
        unsafe {
            wh_win32_loop_wake(handle.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::profile_gui::*;
    use std::time::{Duration, Instant};

    #[link(name = "user32")]
    extern "system" {
        fn SendMessageW(window: *mut std::ffi::c_void, message: u32, w: usize, l: isize) -> isize;
    }

    #[cfg(reml_gui_ax)]
    fn invoke_button(first: &Window, second: &Window, stream: &EventStream) {
        use std::process::Command;
        use ui::{Size, Ui, View};
        let size = Size {
            width: 160.,
            height: 44.,
        };
        let mut ui = Ui::new().unwrap();
        ui.rebuild(size, View::item(1, "枚数を増やす", Some(1), size))
            .unwrap();
        first.publish("チケット", &ui).unwrap();
        second.publish("編集", &ui).unwrap();
        let hwnd = with_native(&first.application, |host| host.test_hwnd(first.key())).unwrap();
        // 別プロセスからこの試験の最初の窓だけを操作する。待機中も UI スレッドを回す。
        let mut client = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", r#"
                $ErrorActionPreference = 'Stop'
                Add-Type -AssemblyName UIAutomationClient
                $root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr][long]$env:REML_TEST_HWND)
                if ($root.Current.ProcessId -ne [int]$env:REML_TEST_OWNER) { throw '対象の窓が異なります' }
                $condition = [System.Windows.Automation.PropertyCondition]::new(
                    [System.Windows.Automation.AutomationElement]::NameProperty, '枚数を増やす')
                $button = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
                if (!$button.Current.IsEnabled -or
                    $button.Current.ControlType -ne [System.Windows.Automation.ControlType]::Button -or
                    $button.Current.BoundingRectangle.Width -le 0) { throw 'ボタンを取得できません' }
                $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
            "#])
            .env("REML_TEST_HWND", (hwnd as usize).to_string())
            .env("REML_TEST_OWNER", std::process::id().to_string())
            .spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut count = 0;
        loop {
            let now = Instant::now();
            if now >= deadline {
                let _ = client.kill();
                let _ = client.wait();
                panic!("UI Automation の操作が届きません");
            }
            let _ = stream
                .receive(Wait::Until(now + Duration::from_millis(50)))
                .unwrap();
            while let Some(action) = first.accessibility_action(&ui).unwrap() {
                count += ui.input(action).message().unwrap_or(0);
            }
            assert!(second.accessibility_action(&ui).unwrap().is_none());
            if let Some(result) = client.try_wait().unwrap() {
                assert!(result.success());
                if count != 0 {
                    assert_eq!(count, 1);
                    break;
                }
            }
        }
    }

    #[test]
    #[ignore = "Windows の対話セッションと DirectWrite 対応の Reskia を使う"]
    fn desktop_lifecycle() {
        let mut app = application_for(
            GraphicsProfileProvider::System,
            ApplicationOptions {
                identifier: "org.reml.win32".into(),
                display_name: "Reml".into(),
                background: false,
            },
        )
        .unwrap();
        let stream = events(&app).unwrap();
        let options = WindowOptions {
            title: "得点".into(),
            width: 320,
            height: 200,
            visible: true,
        };
        let first = window(&mut app, &options).unwrap();
        let second = window(&mut app, &options).unwrap();
        assert_eq!(
            first.configure_renderer(Usage::Gui, None).unwrap().renderer,
            Renderer::Cpu
        );
        #[cfg(reml_gui_gpu)]
        {
            let path = std::env::var_os("REML_GUI_EGL").expect("試験用 libEGL.dll の絶対パス");
            unsafe { app.install_egl(std::path::Path::new(&path)) }.unwrap();
            assert_eq!(
                second
                    .configure_renderer(Usage::Game, Some(Renderer::Gpu))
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
                    c.fill(0., 0., 320., 200., 0xff0000ff);
                    c.text(text, 8., 48., 0xffffffff)
                })
                .unwrap()
                .unwrap();
        }
        let field = edit::Field::new(edit::Document::new("", 32).unwrap());
        let bounds = frame::Rect {
            x: 8.,
            y: 12.,
            width: 120.,
            height: 20.,
        };
        second.set_text_field(Some(&field), bounds, 16.).unwrap();
        with_native(&app.0, |host| {
            let hwnd = host.test_hwnd(second.key())?;
            // 自分の窓にだけ、確定済みの UTF-16 文字を送る。
            unsafe {
                for unit in "日🚀".encode_utf16() {
                    SendMessageW(hwnd, 0x0102, unit as usize, 1);
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(field.snapshot().text, "日🚀");
        assert!(second.undo_text().unwrap());
        assert_eq!(field.snapshot().text, "日");
        second.set_text_field(None, bounds, 16.).unwrap();

        #[cfg(reml_gui_ax)]
        invoke_button(&first, &second, &stream);

        let waker = stream.waker();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            waker.wake().unwrap();
        });
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match stream.receive(Wait::Until(until)).unwrap() {
                Received::Event(e) if e.input == Input::Wake => break,
                Received::Event(_) => (),
                result => panic!("起床失敗 {result:?}"),
            }
        }
        worker.join().unwrap();
        for enabled in [true, false] {
            second.request_fullscreen(enabled).unwrap();
            assert_eq!(second.is_fullscreen().unwrap(), enabled);
            assert!(!first.is_fullscreen().unwrap());
        }
        let stale = first.request_close().unwrap();
        first.set_revision(1).unwrap();
        assert_eq!(first.reply(stale, true).unwrap(), CloseAction::Cancel);
        let current = first.request_close().unwrap();
        assert_eq!(first.reply(stale, true).unwrap(), CloseAction::Ignore);
        assert_eq!(first.reply(current, true).unwrap(), CloseAction::Accept);
        assert_eq!(first.reply(current, true).unwrap(), CloseAction::Ignore);
        let close = second.request_close().unwrap();
        assert_eq!(second.reply(close, true).unwrap(), CloseAction::Accept);
    }
}

struct Connection {
    handle: Handle,
    dpi: Handle,
}
impl Connection {
    fn open() -> Result<Self, GuiError> {
        let mut slot = WAKE.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err(GuiError::new(
                GuiErrorKind::LimitExceeded,
                "profile.gui.primary_active",
                "Win32 の待機処理は既に使用中です。",
            ));
        }
        let mut handle = ptr::null_mut();
        // SAFETY: 初期化したスレッドで開き、窓とコンテキストの解放後に閉じる。
        unsafe {
            host::check(wh_win32_initialize())?;
            host::check(wh_win32_loop_open(&mut handle))?;
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2。このスレッドだけに適用する。
            let dpi = SetThreadDpiAwarenessContext((-4isize) as Handle);
            if dpi.is_null() {
                wh_win32_loop_close(handle);
                return Err(GuiError::new(
                    GuiErrorKind::Unavailable,
                    "profile.gui.dpi",
                    "モニター別の表示倍率を設定できません。",
                ));
            }
            *slot = Some(Wake(handle));
            Ok(Self { handle, dpi })
        }
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        let mut slot = WAKE.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
        unsafe {
            wh_win32_loop_close(self.handle);
            SetThreadDpiAwarenessContext(self.dpi);
        }
    }
}

pub(super) struct Application {
    pub(super) surfaces: host::Surfaces,
    windows: BTreeMap<u64, host::Window>,
    host: host::Context,
    connection: Connection,
}
impl Application {
    pub(super) fn open() -> Result<Self, GuiError> {
        let connection = Connection::open()?;
        Ok(Self {
            surfaces: host::Surfaces::default(),
            windows: BTreeMap::new(),
            host: host::Context::open()?,
            connection,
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
        let ms = timeout.map_or(-1, |d| {
            d.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32
        });
        // SAFETY: ハンドルはこの UI スレッドが所有。通知先は値だけをキューに入れる。
        let status = unsafe { wh_win32_loop_dispatch(self.connection.handle, ms) };
        self.release_unused_windows();
        host::check(status)
    }
}

pub(super) mod pacing {
    use std::{cell::Cell, rc::Rc};
    pub(in crate::profile_gui) struct Signal {
        pub(in crate::profile_gui) focused: bool,
        pub(in crate::profile_gui) fullscreen: Cell<bool>,
        pub(in crate::profile_gui) paused: Cell<bool>,
    }
    pub(super) struct Clock(Rc<Signal>);
    impl Clock {
        pub(super) fn new(focused: bool, fullscreen: bool, _: crate::profile_gui::Waker) -> Self {
            Self(Rc::new(Signal {
                focused,
                fullscreen: Cell::new(fullscreen),
                paused: Cell::new(false),
            }))
        }
        pub(super) fn busy(&self) -> bool {
            Rc::strong_count(&self.0) > 1
        }
        pub(super) fn signal(&self) -> Rc<Signal> {
            self.0.clone()
        }
    }
}
