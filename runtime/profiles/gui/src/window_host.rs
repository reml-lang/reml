//! libwindowhost の通知中に Reml を呼ばず、借りた値だけをコピーする。
#[cfg(reml_gui_ax)]
#[path = "accessibility.rs"]
mod accessibility;
#[cfg(any(target_os = "macos", windows))]
#[path = "ime_binding.rs"]
mod ime;
#[cfg(target_os = "linux")]
#[path = "wayland/ime.rs"]
mod ime;
#[path = "surfaces.rs"]
mod surfaces;
use super::super::{CloseAction, CloseRequest, Input, PointerPhase, WindowKey};
use super::*;
use std::{cell::RefCell, rc::Rc};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    ptr,
};
pub(in crate::profile_gui) use surfaces::Surfaces;

type Raw = *mut c_void;
#[repr(C)]
struct Options {
    title: *const c_char,
    width: f64,
    height: f64,
    owner: Raw,
    handler: unsafe extern "C" fn(Raw, *const Notice, Raw),
    data: Raw,
}
#[repr(C)]
struct State {
    shown: bool,
    focused: bool,
    minimized: bool,
    closed: bool,
    pending: u64,
}
#[repr(C)]
struct Metrics {
    width: f64,
    height: f64,
    pixel_width: u32,
    pixel_height: u32,
    scale: f64,
}
#[repr(C)]
struct Notice {
    kind: i32,
    state: State,
    metrics: Metrics,
}
#[repr(C)]
struct Key {
    code: u16,
    modifiers: u32,
    characters: *const c_char,
    repeat: bool,
}
#[repr(C)]
struct Pointer {
    kind: i32,
    x: f64,
    y: f64,
    modifiers: u32,
    clicks: i32,
    button: u32,
}
#[repr(C)]
struct Scroll {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    precise: bool,
    modifiers: u32,
}
#[repr(C)]
struct Callbacks {
    key: unsafe extern "C" fn(Raw, *const Key) -> bool,
    command: unsafe extern "C" fn(Raw, i32, bool) -> bool,
    pointer: unsafe extern "C" fn(Raw, *const Pointer),
    scroll: unsafe extern "C" fn(Raw, *const Scroll),
    focus: unsafe extern "C" fn(Raw, bool),
}
extern "C" {
    fn wh_context_create(out: *mut Raw) -> i32;
    fn wh_context_destroy(host: Raw) -> i32;
    fn wh_window_create(host: Raw, options: *const Options, out: *mut Raw) -> i32;
    fn wh_window_destroy(window: Raw) -> i32;
    fn wh_window_set_shown(window: Raw, shown: bool) -> i32;
    #[cfg(target_os = "linux")]
    fn wh_wayland_fullscreen(window: Raw) -> bool;
    #[cfg(target_os = "linux")]
    fn wh_wayland_set_fullscreen(window: Raw, enabled: bool) -> i32;
    #[cfg(windows)]
    fn wh_win32_window(window: Raw) -> Raw;
    #[cfg(windows)]
    fn wh_win32_fullscreen(window: Raw) -> bool;
    #[cfg(windows)]
    fn wh_win32_set_fullscreen(window: Raw, enabled: bool) -> i32;
    #[cfg(windows)]
    fn wh_window_request_focus(window: Raw) -> i32;
    fn wh_window_request_close(window: Raw, request: *mut u64) -> i32;
    fn wh_window_resolve_close(window: Raw, request: u64, decision: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn wh_macos_window(window: Raw) -> *mut NSWindow;
    #[cfg(any(target_os = "linux", windows))]
    fn wh_input_set_key_priority(input: Raw, first: bool) -> i32;
    fn wh_input_set_key_release(input: Raw, release: unsafe extern "C" fn(Raw, *const Key)) -> i32;
    fn wh_input_create(window: Raw, callbacks: *const Callbacks, data: Raw, out: *mut Raw) -> i32;
    #[cfg(target_os = "macos")]
    fn libcocoa_application_activate();
    #[cfg(any(target_os = "macos", windows))]
    fn wh_input_take_focus(input: Raw) -> i32;
    fn wh_input_destroy(input: Raw);
}

pub(super) fn check(status: i32) -> Result<(), GuiError> {
    match status {
        0 => Ok(()),
        2 => Err(wrong_thread()),
        3 | 4 => Err(closed_window()),
        _ => {
            let mut err = GuiError::new(
                GuiErrorKind::ProviderFailure,
                "profile.gui.windowhost",
                "窓または入力の操作に失敗しました。",
            );
            err.context.insert("wh_result".into(), status.to_string());
            Err(err)
        }
    }
}
pub(super) struct Context(Raw);
impl Context {
    pub(super) fn open() -> Result<Self, GuiError> {
        let mut raw = ptr::null_mut();
        // SAFETY: OS 側を初期化した UI スレッド。
        check(unsafe { wh_context_create(&mut raw) })?;
        Ok(Self(raw))
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: Application が先に各窓を解放する。
        unsafe {
            wh_context_destroy(self.0);
        }
    }
}

fn ime_failure(status: i32) -> GuiError {
    let mut e = GuiError::new(
        match status {
            1 | 5 | 6 | 8 => GuiErrorKind::InvalidOptions,
            2 | 10 => GuiErrorKind::LimitExceeded,
            9 => GuiErrorKind::WrongThread,
            _ => GuiErrorKind::ProviderFailure,
        },
        "profile.gui.ime",
        "入力欄への操作を適用できません。",
    );
    e.context.insert("ime_result".into(), status.to_string());
    e
}

pub(super) struct Sink {
    app: Weak<ApplicationState>,
    pub(super) key: WindowKey,
    closed: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    #[cfg(all(reml_gui_ax, not(windows)))]
    adapter: Cell<Raw>,
    #[cfg(any(target_os = "macos", windows))]
    ime: Cell<Raw>,
    #[cfg(any(target_os = "linux", windows))]
    focused: Cell<bool>,
    #[cfg(target_os = "linux")]
    editor: RefCell<Option<crate::profile_gui::ime_wayland::Binding>>,
    minimized: Cell<bool>,
    epoch: Cell<u64>,
    #[cfg(target_os = "linux")]
    pending_present: Cell<Option<u64>>,
}

impl Sink {
    fn send(&self, input: Input) -> bool {
        self.app
            .upgrade()
            .is_some_and(|app| app.post(Some(self.key), input).is_ok())
    }
}

// SAFETY: data は Window 内の Rc のアドレス。wh_window_destroy 復帰まで移動・解放しない。
unsafe extern "C" fn notice(_: Raw, event: *const Notice, data: Raw) {
    let sink = unsafe { &*data.cast::<Sink>() };
    let Some(app) = sink.app.upgrade() else {
        return;
    };
    let e = unsafe { &*event };
    #[cfg(target_os = "linux")]
    sink.focused.set(e.state.focused);
    sink.generation.fetch_add(1, Ordering::Release);
    if e.kind != 3 || e.state.minimized != sink.minimized.get() {
        sink.epoch.set(sink.epoch.get().wrapping_add(1));
    }
    match e.kind {
        0 => {
            let _ = app.inbox(|q| q.request(sink.key, Some(e.state.pending)));
            app.signal();
        }
        1 => {
            sink.closed.store(true, Ordering::Release);
            let _ = app.inbox(|q| q.closed(sink.key));
            app.signal();
        }
        2 | 3 => {
            let changed = sink.minimized.replace(e.state.minimized) != e.state.minimized;
            if e.kind == 2 || changed {
                let (width, height) = if e.state.minimized {
                    (0, 0)
                } else {
                    (e.metrics.pixel_width, e.metrics.pixel_height)
                };
                sink.send(Input::Resize {
                    width,
                    height,
                    scale: e.metrics.scale,
                });
                if width != 0 && height != 0 {
                    sink.send(Input::Redraw);
                }
            }
        }
        _ => {}
    }
}
unsafe extern "C" fn key(data: Raw, e: *const Key) -> bool {
    unsafe { send_key(data, e, true) }
}
unsafe extern "C" fn release(data: Raw, e: *const Key) {
    unsafe {
        send_key(data, e, false);
    }
}
unsafe fn send_key(data: Raw, e: *const Key, down: bool) -> bool {
    let e = unsafe { &*e };
    let characters = if e.characters.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(e.characters) }
            .to_string_lossy()
            .into_owned()
    };
    unsafe { &*data.cast::<Sink>() }.send(Input::Key {
        code: e.code,
        modifiers: e.modifiers,
        characters,
        repeat: e.repeat,
        down,
    })
}
unsafe extern "C" fn command(data: Raw, code: i32, extend: bool) -> bool {
    unsafe { &*data.cast::<Sink>() }.send(Input::Command { code, extend })
}
unsafe extern "C" fn pointer(data: Raw, e: *const Pointer) {
    let e = unsafe { &*e };
    let phase = match e.kind {
        0 => PointerPhase::Down,
        1 => PointerPhase::Move,
        2 => PointerPhase::Up,
        _ => return,
    };
    unsafe { &*data.cast::<Sink>() }.send(Input::Pointer {
        id: 0,
        phase,
        x: e.x,
        y: e.y,
        button: e.button,
        modifiers: e.modifiers,
        clicks: e.clicks,
    });
}
unsafe extern "C" fn scroll(data: Raw, e: *const Scroll) {
    let e = unsafe { &*e };
    unsafe { &*data.cast::<Sink>() }.send(Input::Scroll {
        x: e.x,
        y: e.y,
        dx: e.dx,
        dy: e.dy,
        precise: e.precise,
        modifiers: e.modifiers,
    });
}
unsafe extern "C" fn focus(data: Raw, focused: bool) {
    let sink = unsafe { &*data.cast::<Sink>() };
    #[cfg(windows)]
    sink.focused.set(focused);
    #[cfg(all(reml_gui_ax, not(windows)))]
    if !sink.adapter.get().is_null() {
        #[cfg(target_os = "macos")]
        unsafe {
            accessibility::ab_macos_focus(sink.adapter.get(), focused)
        }
        #[cfg(target_os = "linux")]
        unsafe {
            accessibility::ab_linux_set_focus(sink.adapter.get(), focused);
        }
    }
    #[cfg(any(target_os = "macos", windows))]
    ime::focus_changed(sink.ime.get(), focused);
    #[cfg(target_os = "linux")]
    ime::focus_changed(sink, focused);
    sink.send(Input::Focus(focused));
}

pub(super) struct Window {
    #[cfg(target_os = "macos")]
    pub(super) native: Retained<NSWindow>,
    pub(super) lease: Weak<WindowLease>,
    pub(super) closed: Arc<AtomicBool>,
    pub(super) generation: Arc<AtomicU64>,
    pub(super) sink: Rc<Sink>,
    raw: Raw,
    input: Raw,
    #[cfg(reml_gui_ax)]
    publication: Option<accessibility::Publication>,
    #[cfg(any(target_os = "macos", windows))]
    editor: Option<ime::Binding>,
    #[cfg(any(target_os = "linux", windows))]
    clock: Option<pacing::Clock>,
    game: Option<Rc<RefCell<crate::profile_gui::game::Pump>>>,
    controls: Option<Rc<RefCell<crate::profile_gui::ui::Ui<u64>>>>,
}

impl Window {
    #[cfg(target_os = "linux")]
    pub(super) fn refresh_fullscreen(&self) {
        if let Some(clock) = &self.clock {
            // SAFETY: UI スレッドから、この窓が保持するハンドルだけを照会する。
            clock.update_fullscreen(unsafe { wh_wayland_fullscreen(self.raw) });
        }
    }

    fn release_input(&mut self) {
        self.game.take();
        #[cfg(windows)]
        self.clock.take();
        #[cfg(target_os = "linux")]
        {
            self.clock.take();
            self.sink.editor.take();
        }
        #[cfg(reml_gui_ax)]
        self.publication.take();
        #[cfg(any(target_os = "macos", windows))]
        self.editor.take();
        if !self.input.is_null() {
            // SAFETY: 閉鎖処理と Drop のうち先に来た方だけが破棄する。
            unsafe {
                wh_input_destroy(self.input);
            }
            self.input = ptr::null_mut();
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        self.release_input();
        // SAFETY: 入力と描画先を外した後、通知先を保持したまま窓を破棄する。
        unsafe {
            wh_window_destroy(self.raw);
        }
    }
}

impl Application {
    pub(in crate::profile_gui) fn window(
        &mut self,
        id: u64,
        options: &WindowOptions,
        state: &Arc<ApplicationState>,
        lease: Weak<WindowLease>,
    ) -> Result<(), GuiError> {
        #[cfg(target_os = "macos")]
        require_session()?;
        let key_id = WindowKey { id, generation: 1 };
        let title = CString::new(options.title.as_str()).map_err(|_| {
            GuiError::new(
                GuiErrorKind::InvalidOptions,
                "profile.gui.invalid_options",
                "窓名に NUL は使えません。",
            )
        })?;
        let sink = Rc::new(Sink {
            app: Arc::downgrade(state),
            key: key_id,
            closed: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(1)),
            #[cfg(all(reml_gui_ax, not(windows)))]
            adapter: Cell::new(ptr::null_mut()),
            #[cfg(any(target_os = "macos", windows))]
            ime: Cell::new(ptr::null_mut()),
            #[cfg(any(target_os = "linux", windows))]
            focused: Cell::new(false),
            #[cfg(target_os = "linux")]
            editor: RefCell::new(None),
            minimized: Cell::new(false),
            epoch: Cell::new(0),
            #[cfg(target_os = "linux")]
            pending_present: Cell::new(None),
        });
        let data = ptr::from_ref(&*sink).cast_mut().cast();
        let args = Options {
            title: title.as_ptr(),
            width: options.width as f64,
            height: options.height as f64,
            owner: ptr::null_mut(),
            handler: notice,
            data,
        };
        let mut raw = ptr::null_mut();
        // SAFETY: タイトルとコールバック表は C が複製する。通知先は窓の生存中保持する。
        unsafe {
            check(wh_window_create(self.host.0, &args, &mut raw))?;
            #[cfg(target_os = "macos")]
            let Some(native) = Retained::retain(wh_macos_window(raw)) else {
                wh_window_destroy(raw);
                return Err(closed_window());
            };
            let mut window = Window {
                #[cfg(target_os = "macos")]
                native,
                lease,
                closed: sink.closed.clone(),
                generation: sink.generation.clone(),
                sink,
                raw,
                input: ptr::null_mut(),
                #[cfg(reml_gui_ax)]
                publication: None,
                #[cfg(any(target_os = "macos", windows))]
                editor: None,
                #[cfg(any(target_os = "linux", windows))]
                clock: None,
                game: None,
                controls: None,
            };
            let callbacks = Callbacks {
                key,
                command,
                pointer,
                scroll,
                focus,
            };
            check(wh_input_create(raw, &callbacks, data, &mut window.input))?;
            check(wh_input_set_key_release(window.input, release))?;
            if options.visible {
                check(wh_window_set_shown(raw, true))?;
                #[cfg(target_os = "macos")]
                {
                    // orderFront だけではキー窓にならず、最初のゲームが休止したままになる。
                    if !state.options.background
                        && !self.windows.values().any(|w| w.native.isVisible())
                    {
                        libcocoa_application_activate();
                        window.native.makeKeyAndOrderFront(None);
                    }
                    check(wh_input_take_focus(window.input))?;
                }
                #[cfg(target_os = "linux")]
                super::wait_configure(raw)?;
                #[cfg(windows)]
                if !state.options.background {
                    check(wh_window_request_focus(raw))?;
                    check(wh_input_take_focus(window.input))?;
                }
                state.post(Some(key_id), Input::Redraw)?;
            }
            self.windows.insert(id, window);
        }
        Ok(())
    }

    pub(in crate::profile_gui) fn game_pump(
        &mut self,
        key: WindowKey,
    ) -> Result<Rc<RefCell<crate::profile_gui::game::Pump>>, GuiError> {
        let window = self.find(key)?;
        if let Some(game) = &window.game {
            return Ok(game.clone());
        }
        let waker = crate::profile_gui::Waker(window.sink.app.clone());
        let native = self.game_window(key)?;
        let pump = crate::profile_gui::game::Pump::new(native, waker)?;
        let window = self.find(key)?;
        let game = Rc::new(RefCell::new(pump));
        window.game = Some(game.clone());
        Ok(game)
    }
    pub(in crate::profile_gui) fn stop_game(&mut self, key: WindowKey) -> Result<(), GuiError> {
        let window = self.find(key)?;
        let Some(_game) = window.game.take() else {
            return Ok(());
        };
        #[cfg(any(target_os = "linux", windows))]
        {
            window.clock.take();
            // 部品を表示中なら Tab と Enter は引き続き部品が処理する。
            if window.controls.is_none() {
                check(unsafe { wh_input_set_key_priority(window.input, false) })?;
            }
        }
        Ok(())
    }
    pub(in crate::profile_gui) fn fullscreen(&mut self, key: WindowKey) -> Result<bool, GuiError> {
        let window = self.find(key)?;
        #[cfg(target_os = "macos")]
        return Ok(window
            .native
            .styleMask()
            .contains(objc2_app_kit::NSWindowStyleMask::FullScreen));
        #[cfg(target_os = "linux")]
        return Ok(unsafe { wh_wayland_fullscreen(window.raw) });
        #[cfg(windows)]
        Ok(unsafe { wh_win32_fullscreen(window.raw) })
    }

    pub(in crate::profile_gui) fn request_fullscreen(
        &mut self,
        key: WindowKey,
        enabled: bool,
    ) -> Result<(), GuiError> {
        #[cfg(target_os = "macos")]
        {
            if self.fullscreen(key)? != enabled {
                self.find(key)?.native.toggleFullScreen(None);
            }
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            let window = self.find(key)?;
            // SAFETY: UI スレッド上の生存中の窓。状態は configure を待って確定する。
            check(unsafe { wh_wayland_set_fullscreen(window.raw, enabled) })
        }
        #[cfg(windows)]
        {
            let window = self.find(key)?;
            check(unsafe { wh_win32_set_fullscreen(window.raw, enabled) })?;
            if let Some(clock) = &window.clock {
                clock
                    .signal()
                    .fullscreen
                    .set(unsafe { wh_win32_fullscreen(window.raw) });
            }
            window.sink.send(Input::Redraw);
            Ok(())
        }
    }

    #[cfg(target_os = "macos")]
    pub(in crate::profile_gui) fn game_window(
        &mut self,
        key: WindowKey,
    ) -> Result<Retained<NSWindow>, GuiError> {
        self.ensure_surface(key, crate::profile_gui::Usage::Game)?;
        Ok(self.find(key)?.native.clone())
    }
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::profile_gui) fn game_window(
        &mut self,
        key: WindowKey,
    ) -> Result<Rc<pacing::Signal>, GuiError> {
        self.ensure_surface(key, crate::profile_gui::Usage::Game)?;
        let window = self.find(key)?;
        if window.clock.as_ref().is_some_and(pacing::Clock::busy) {
            return Err(GuiError::new(
                GuiErrorKind::LimitExceeded,
                "profile.gui.busy",
                "ゲームは既に実行中です。",
            ));
        }
        // SAFETY: 入力を取り付けた同じ UI スレッド。ゲームには編集コマンドより先にキーを渡す。
        check(unsafe { wh_input_set_key_priority(window.input, true) })?;
        let clock = pacing::Clock::new(
            window.sink.focused.get(),
            #[cfg(target_os = "linux")]
            unsafe {
                wh_wayland_fullscreen(window.raw)
            },
            #[cfg(windows)]
            unsafe {
                wh_win32_fullscreen(window.raw)
            },
            crate::profile_gui::Waker(window.sink.app.clone()),
        );
        let signal = clock.signal();
        window.clock = Some(clock);
        Ok(signal)
    }
    #[cfg(all(test, windows))]
    pub(super) fn test_hwnd(&mut self, key: WindowKey) -> Result<Raw, GuiError> {
        Ok(unsafe { wh_win32_window(self.find(key)?.raw) })
    }
    fn find(&mut self, key: WindowKey) -> Result<&mut Window, GuiError> {
        self.windows
            .get_mut(&key.id)
            .filter(|w| w.sink.key == key && !w.closed.load(Ordering::Acquire))
            .ok_or_else(closed_window)
    }
    pub(in crate::profile_gui) fn request_close(
        &mut self,
        key: WindowKey,
    ) -> Result<CloseRequest, GuiError> {
        let window = self.find(key)?;
        let mut serial = 0;
        // SAFETY: 生存確認済み。同期通知時に要求が登録される。
        check(unsafe { wh_window_request_close(window.raw, &mut serial) })?;
        window
            .sink
            .app
            .upgrade()
            .ok_or_else(closed_window)?
            .inbox(|q| q.request(key, Some(serial)))
    }
    pub(in crate::profile_gui) fn resolve(
        &mut self,
        request: CloseRequest,
        action: CloseAction,
    ) -> Result<(), GuiError> {
        let accept = action == CloseAction::Accept;
        self.find(request.window)?;
        if accept {
            self.surfaces.remove(request.window);
        }
        let window = self.find(request.window)?;
        if accept {
            window.release_input();
        }
        // SAFETY: 要求番号を確認したメインスレッド上で同期解決。WH_CLOSED が届くまで窓を保持する。
        check(unsafe { wh_window_resolve_close(window.raw, request.serial, i32::from(accept)) })?;
        self.release_unused_windows();
        Ok(())
    }
}
