//! OS の待機は EventStream に任せる。OS の通知中はアプリへ再入しない。
use super::Button;
use super::{Error, Event, Game, Input, Stats};
use crate::profile_gui::{
    self as gui, EventStream, GuiError, GuiErrorKind, Received, Wait, Waker, Window,
};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
use std::{ffi::c_void, ptr::NonNull};
use std::{sync::Arc, time::Instant};

#[cfg(target_os = "macos")]
type NativeWindow = Retained<objc2_app_kit::NSWindow>;
#[cfg(any(target_os = "linux", windows))]
type NativeWindow = std::rc::Rc<gui::desktop::pacing::Signal>;

type Raw = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct PadEvent {
    device: u32,
    button: u16,
    kind: u8,
    down: bool,
}
#[cfg(target_os = "macos")]
extern "C" {
    fn gh_open(window: Raw, notify: extern "C" fn(Raw), data: Raw) -> Raw;
    fn gh_ready(session: Raw) -> bool;
    fn gh_pause(session: Raw, paused: bool);
    fn gh_fullscreen(session: Raw) -> bool;
}

extern "C" {
    #[cfg(target_os = "linux")]
    #[link_name = "gh_linux_pads"]
    fn gh_pads(notify: extern "C" fn(Raw), data: Raw) -> Raw;
    #[cfg(windows)]
    #[link_name = "gh_win32_pads"]
    fn gh_pads(notify: extern "C" fn(Raw), data: Raw) -> Raw;
    fn gh_release(session: Raw);
    fn gh_next(session: Raw, out: *mut PadEvent) -> bool;
    fn gh_sound_create(bytes: *const u8, count: usize) -> Raw;
    fn gh_sound_release(sound: Raw);
    fn gh_sound_play(sound: Raw) -> bool;
    fn gh_sound_pause(sound: Raw) -> bool;
    fn gh_sound_resume(sound: Raw) -> bool;
}

/// UI スレッドで生成・解放する。再生自体は描画の完了を待たない。
/// Linux では PCM WAV と OpenAL Soft が必要。初期化できない場合は None を返す。
pub struct Sound(NonNull<c_void>);
impl Sound {
    pub fn new(bytes: &[u8]) -> Option<Self> {
        // SAFETY: 生成中に全バイトをコピーする。主スレッド以外では失敗する。
        NonNull::new(unsafe { gh_sound_create(bytes.as_ptr(), bytes.len()) }).map(Self)
    }
    pub fn play(&mut self) -> bool {
        unsafe { gh_sound_play(self.0.as_ptr()) }
    }
    pub fn pause(&mut self) -> bool {
        unsafe { gh_sound_pause(self.0.as_ptr()) }
    }
    pub fn resume(&mut self) -> bool {
        unsafe { gh_sound_resume(self.0.as_ptr()) }
    }
}

#[path = "pull.rs"]
mod pull;
pub(in crate::profile_gui) use pull::Pump;
impl Drop for Sound {
    fn drop(&mut self) {
        unsafe { gh_sound_release(self.0.as_ptr()) }
    }
}

pub enum Control {
    Continue,
    Consumed,
    Pause(bool),
    Stop,
}

pub trait Delegate<A> {
    /// 全窓のイベントを渡す。メニューや編集欄が受け取ったキーは Consumed を返す。
    fn event(&mut self, event: &gui::Event) -> Result<Control, GuiError>;
    fn pad(&mut self, _event: Event) -> Control {
        Control::Continue
    }
    fn update(&mut self, number: u128, input: &Input<A>);
    fn draw(&mut self, window: &Window) -> Result<Control, GuiError>;
}

pub struct Runner<'a, A> {
    game: &'a mut Game<A>,
    window: &'a Window,
    stream: &'a EventStream,
    driver: Driver,
    pub skipped: u128,
}
struct Driver {
    start: Instant,
    origin: std::time::Duration,
    #[cfg(target_os = "macos")]
    session: NonNull<c_void>,
    #[cfg(any(target_os = "linux", windows))]
    session: Option<NonNull<c_void>>,
    waker: Arc<Waker>,
    _native: NativeWindow,
    #[cfg(windows)]
    last_draw: std::cell::Cell<Option<Instant>>,
    fullscreen: bool,
    minimized: bool,
    focused: bool,
    stopped: bool,
}

impl Driver {
    #[cfg(any(target_os = "linux", windows))]
    fn new(
        native: NativeWindow,
        waker: Waker,
        origin: std::time::Duration,
    ) -> Result<Self, GuiError> {
        let waker = Arc::new(waker);
        // SAFETY: Waker は別スレッドから起床可能。解放時に監視スレッドの終了を待つ。
        let session =
            NonNull::new(unsafe { gh_pads(notify, Arc::as_ptr(&waker).cast_mut().cast()) });
        Ok(Self {
            session,
            waker,
            start: Instant::now(),
            origin,
            #[cfg(windows)]
            last_draw: std::cell::Cell::new(None),
            focused: native.focused,
            minimized: false,
            fullscreen: native.fullscreen.get(),
            _native: native,
            stopped: false,
        })
    }

    fn pause(&self, paused: bool) {
        #[cfg(target_os = "macos")]
        unsafe {
            gh_pause(self.session.as_ptr(), paused)
        };
        #[cfg(any(target_os = "linux", windows))]
        self._native.paused.set(paused);
        #[cfg(target_os = "linux")]
        self._native.ready.set(!paused);
        #[cfg(windows)]
        self.last_draw.set(None);
    }
    fn ready(&self) -> bool {
        #[cfg(target_os = "macos")]
        return unsafe { gh_ready(self.session.as_ptr()) };
        #[cfg(target_os = "linux")]
        return self._native.ready.replace(false);
        #[cfg(windows)]
        {
            // 固定更新の期限で起床する。連続した GUI 入力だけで描画を加速させない。
            let now = Instant::now();
            if self._native.paused.get()
                || self
                    .last_draw
                    .get()
                    .is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(15))
            {
                return false;
            }
            self.last_draw.set(Some(now));
            true
        }
    }

    #[cfg(target_os = "macos")]
    fn new(
        native: NativeWindow,
        waker: Waker,
        origin: std::time::Duration,
    ) -> Result<Self, GuiError> {
        let waker = Arc::new(waker);
        // SAFETY: Driver 保有中は窓と通知先が生存し、同じ UI スレッドで解放する。
        let session = NonNull::new(unsafe {
            gh_open(
                Retained::as_ptr(&native).cast_mut().cast(),
                notify,
                Arc::as_ptr(&waker).cast_mut().cast(),
            )
        })
        .ok_or_else(|| {
            GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.display_link",
                "この窓の表示更新通知を開始できません。",
            )
        })?;
        let fullscreen = unsafe { gh_fullscreen(session.as_ptr()) };
        let focused = native.isKeyWindow();
        let minimized = native.isMiniaturized();

        Ok(Self {
            session,
            origin,
            start: Instant::now(),
            waker,
            _native: native,
            fullscreen,
            minimized,
            focused,
            stopped: false,
        })
    }
    fn wait<A: Copy + Ord>(&self, game: &Game<A>) -> Wait {
        game.next_deadline()
            .and_then(|at| self.start.checked_add(at.saturating_sub(self.origin)))
            .map_or(Wait::Forever, Wait::Until)
    }
}
extern "C" fn notify(raw: Raw) {
    // SAFETY: Arc は gh_release で通知を解除するまで固定される。
    let _ = unsafe { &*raw.cast::<Waker>() }.wake();
}
impl<A: Copy + Ord> Game<A> {
    pub fn runner<'a>(
        &'a mut self,
        window: &'a Window,
        stream: &'a EventStream,
    ) -> Result<Runner<'a, A>, GuiError> {
        gui::check_thread(&window.application)?;
        if !Arc::ptr_eq(&window.application, &stream.application) {
            return Err(GuiError::new(
                GuiErrorKind::InvalidOptions,
                "profile.gui.game_stream",
                "窓とイベント列が別のアプリに属しています。",
            ));
        }
        let native = gui::with_native(&window.application, |app| app.game_window(window.key()))?;
        let driver = Driver::new(native, stream.waker(), self.cursor)?;
        self.consume(Event::Focus(driver.focused && !driver.minimized));
        driver.pause(!self.running());
        Ok(Runner {
            driver,
            game: self,
            window,
            stream,
            skipped: 0,
        })
    }

    /// 単独実行。戻り値は追いつき上限によって省いた更新の合計。
    pub fn run(
        &mut self,
        window: &Window,
        stream: &EventStream,
        delegate: &mut impl Delegate<A>,
    ) -> Result<u128, GuiError> {
        let mut runner = self.runner(window, stream)?;
        while !runner.driver.stopped {
            let wait = runner.driver.wait(runner.game);
            runner.once(wait, delegate)?;
        }
        Ok(runner.skipped)
    }
}

fn failure(error: Error) -> GuiError {
    match error {
        Error::QueueFull => GuiError::new(
            GuiErrorKind::LimitExceeded,
            "profile.gui.game_queue",
            "ゲーム入力が上限に達しました。",
        ),
        Error::NonMonotonic => GuiError::new(
            GuiErrorKind::InvalidOptions,
            "profile.gui.game_time",
            "ゲーム入力の時刻が逆転しました。",
        ),
    }
}

impl<A: Copy + Ord> Runner<'_, A> {
    /// 埋め込み用。待機せず、最大1件の GUI イベントとその時点の固定更新を処理する。
    pub fn poll(&mut self, delegate: &mut impl Delegate<A>) -> Result<Option<Stats>, GuiError> {
        self.once(Wait::Poll, delegate)
    }
    fn once(&mut self, wait: Wait, d: &mut impl Delegate<A>) -> Result<Option<Stats>, GuiError> {
        if self.driver.stopped {
            return Ok(None);
        }
        let received = self.stream.receive(wait)?;
        let result = self.driver.once(self.game, self.window, &received, d)?;
        self.skipped += result.unwrap_or_default().skipped;
        Ok(result)
    }
}

impl Driver {
    fn once<A: Copy + Ord>(
        &mut self,
        game: &mut Game<A>,
        window: &Window,
        received: &Received,
        d: &mut impl Delegate<A>,
    ) -> Result<Option<Stats>, GuiError> {
        let at = self.origin.saturating_add(self.start.elapsed());
        let mut redraw = false;
        let was_running = game.running();
        match received {
            Received::End => self.stopped = true,
            Received::Empty => (),
            Received::Event(e) => {
                let own = e.window == Some(window.key());
                let control = d.event(e)?;
                if own {
                    match &e.input {
                        gui::Input::Closed => self.stopped = true,
                        gui::Input::Redraw => redraw = true,
                        gui::Input::Focus(focus) => {
                            self.focused = *focus;
                            game.schedule(at, Event::Focus(*focus && !self.minimized))
                                .map_err(failure)?;
                        }
                        gui::Input::Resize { width, height, .. } => {
                            self.minimized = *width == 0 || *height == 0;
                            game.schedule(at, Event::Focus(self.focused && !self.minimized))
                                .map_err(failure)?;
                        }
                        gui::Input::InputLost { .. } | gui::Input::Key { down: false, .. } => {
                            game.gui(at, &e.input).map_err(failure)?
                        }
                        _ if matches!(control, Control::Continue) => {
                            game.gui(at, &e.input).map_err(failure)?
                        }
                        _ => (),
                    }
                }
                match control {
                    Control::Pause(value) => {
                        game.schedule(at, Event::Pause(value)).map_err(failure)?;
                        redraw = true;
                    }
                    Control::Stop => self.stopped = true,
                    _ => (),
                }
            }
        }
        if self.stopped {
            return Ok(None);
        }
        #[cfg(target_os = "macos")]
        let fullscreen = unsafe { gh_fullscreen(self.session.as_ptr()) };
        #[cfg(any(target_os = "linux", windows))]
        let fullscreen = self._native.fullscreen.get();
        if self.fullscreen != fullscreen {
            game.schedule(at, Event::FullScreenChanged)
                .map_err(failure)?;
            self.fullscreen = fullscreen;
            redraw = true;
        }
        #[cfg(target_os = "macos")]
        let pads = Some(self.session);
        #[cfg(any(target_os = "linux", windows))]
        let pads = self.session;
        if let Some(session) = pads {
            let mut pad = PadEvent::default();
            // 連続入力でも OS イベントと固定更新へ制御を戻す。
            for number in 0..256 {
                if !unsafe { gh_next(session.as_ptr(), &mut pad) } {
                    break;
                }
                if number == 255 {
                    // 待機中のメニューでも残った列を次の受信で処理する。
                    let _ = self.waker.wake();
                }
                if !self.focused || self.minimized {
                    continue;
                }
                let event = match pad.kind {
                    0 => Event::Button(
                        Button::Pad {
                            device: pad.device,
                            button: pad.button,
                        },
                        pad.down,
                    ),
                    1 => Event::Disconnect(pad.device),
                    _ => Event::InputLost,
                };
                match d.pad(event) {
                    Control::Stop => {
                        self.stopped = true;
                        return Ok(None);
                    }
                    Control::Pause(value) => {
                        game.schedule(at, Event::Pause(value)).map_err(failure)?;
                        redraw = true;
                    }
                    Control::Consumed if matches!(event, Event::Button(_, true)) => (),
                    _ => game.schedule(at, event).map_err(failure)?,
                }
            }
        }
        let stats = game.step(at, |n, i| d.update(n, i)).map_err(failure)?;
        if was_running != game.running() {
            self.pause(!game.running());
        }
        let ready = self.ready();
        if !self.minimized && (ready || redraw) {
            match d.draw(window)? {
                Control::Stop => self.stopped = true,
                Control::Pause(value) => {
                    game.consume(Event::Pause(value));
                    self.pause(!game.running());
                }
                _ => (),
            }
        }
        Ok((!self.stopped).then_some(stats))
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        unsafe {
            gh_release(self.session.as_ptr())
        };
        #[cfg(any(target_os = "linux", windows))]
        if let Some(session) = self.session {
            unsafe { gh_release(session.as_ptr()) };
        }
    }
}
