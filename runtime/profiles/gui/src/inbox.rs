//! アプリ単位で発生順を決める。OS から借りた入力はここに入れるまでにコピーする。
use super::*;
use std::{collections::BTreeSet, time::Instant};

impl Window {
    /// 窓とアプリの寿命を延ばさず、同じ世代の受信箱だけを起こす。
    pub fn waker(&self) -> WindowWaker {
        WindowWaker { application: Arc::downgrade(&self.application), key: self.key() }
    }

    pub fn key(&self) -> WindowKey {
        WindowKey {
            id: self.id,
            generation: self.generation,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Wait {
    Poll,
    Until(Instant),
    Forever,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    Event(Event),
    Empty,
    End,
}

#[derive(Default, Debug)]
struct WindowState {
    activation_delivered: bool,
    revision: u64,
    epoch: u64,
    pending: Option<CloseRequest>,
    last_serial: u64,
    all_points: bool,
    keys: BTreeSet<u16>,
    captured: BTreeSet<u64>,
}

#[derive(Default, Debug)]
pub(super) struct Inbox {
    events: VecDeque<Event>,
    windows: BTreeMap<WindowKey, WindowState>,
    sequence: u64,
}

impl Input {
    fn reserved(&self) -> bool {
        matches!(
            self,
            Self::Close(_)
                | Self::Closed
                | Self::InputLost { .. }
                | Self::Redraw
                | Self::Resize { .. }
        )
    }
}

impl Inbox {
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.events.len()
    }
    pub(super) fn register(&mut self, key: WindowKey) {
        self.windows.entry(key).or_default();
    }
    pub(super) fn forget(&mut self, key: WindowKey) {
        if self.windows.remove(&key).is_some() {
            self.events.retain(|e| e.window != Some(key));
        }
    }
    pub(super) fn epoch(&mut self, key: WindowKey) -> Result<u64, GuiError> {
        Ok(self.state(key)?.epoch)
    }
    #[cfg(reml_gui_canvas)]
    pub(super) fn advance_revision(&mut self, key: WindowKey) -> Result<(), GuiError> {
        let state = self.state(key)?;
        state.revision = state.revision.wrapping_add(1);
        Ok(())
    }
    pub(super) fn set_revision(&mut self, key: WindowKey, revision: u64) -> Result<(), GuiError> {
        self.state(key)?.revision = revision;
        Ok(())
    }
    pub(super) fn validate(&mut self, key: WindowKey) -> Result<(), GuiError> {
        self.state(key).map(|_| ())
    }
    fn state(&mut self, key: WindowKey) -> Result<&mut WindowState, GuiError> {
        self.windows.get_mut(&key).ok_or_else(stale)
    }
    pub(super) fn pop(&mut self) -> Option<Event> {
        let event = self.events.pop_front()?;
        if matches!(event.input, Input::Activated(_)) {
            if let Some(state) = event.window.and_then(|key| self.windows.get_mut(&key)) {
                state.activation_delivered = true;
            }
        }
        Some(event)
    }

    // 操作を受け取った後の再構築だけが操作表を交換する。入力に先行する
    // 再描画や他の窓の更新では、未配送の操作を失わない。
    #[cfg(any(test, all(reml_gui_canvas, reml_gui_desktop)))]
    pub(super) fn controls_presented(&mut self, key: WindowKey) -> Result<(), GuiError> {
        if std::mem::take(&mut self.state(key)?.activation_delivered) {
            self.events.retain(|event| {
                event.window != Some(key) || !matches!(event.input, Input::Activated(_))
            });
        }
        Ok(())
    }

    fn append(&mut self, window: Option<WindowKey>, input: Input) -> Result<(), GuiError> {
        self.sequence = self.sequence.checked_add(1).ok_or_else(event_queue_limit)?;
        self.events.push_back(Event {
            sequence: self.sequence,
            window,
            input,
        });
        Ok(())
    }

    pub(super) fn push(&mut self, window: Option<WindowKey>, input: Input) -> Result<(), GuiError> {
        let all_points = match window {
            Some(key) => self.state(key)?.all_points,
            None => false,
        };
        match &input {
            Input::Wake if window.is_some()
                && self.events.iter().any(|e| e.window == window && e.input == Input::Wake) =>
            {
                return Ok(())
            }
            Input::Redraw
                if self
                    .events
                    .iter()
                    .any(|e| e.window == window && e.input == Input::Redraw) =>
            {
                return Ok(())
            }
            Input::Resize { .. } => self
                .events
                .retain(|e| e.window != window || !matches!(e.input, Input::Resize { .. })),
            Input::Pointer { id, phase: PointerPhase::Move, button, modifiers, .. }
                if !all_points && self.events.back().is_some_and(|last|{
                    last.window==window && matches!(&last.input,
                        Input::Pointer { id: previous, phase: PointerPhase::Move, button: b, modifiers: m, .. }
                        if previous==id && button==b && modifiers==m)
                }) => { self.events.pop_back(); }
            _ => {}
        }
        // 閉鎖と描画の通知は各窓に独立して確保し、通常の入力が溢れても失わない。
        // 窓ごとに一つに畳む Wake は通常入力の上限に含めない。
        if !input.reserved()
            && !(window.is_some() && matches!(&input, Input::Wake))
            && self.events.iter().filter(|e| {
                !e.input.reserved() && !(e.window.is_some() && e.input == Input::Wake)
            }).count() >= MAX_EVENT_QUEUE
        {
            for state in self.windows.values_mut() {
                state.keys.clear();
                state.captured.clear();
            }
            if let Some(Event {
                input: Input::InputLost { count },
                ..
            }) = self.events.back_mut()
            {
                *count = count.saturating_add(1);
            } else {
                self.append(None, Input::InputLost { count: 1 })?;
            }
            return Err(event_queue_limit());
        }
        if let Some(key) = window {
            let state = self.state(key)?;
            match &input {
                Input::Resize { .. } | Input::Close(_) => {
                    state.epoch = state.epoch.wrapping_add(1);
                }
                Input::Key {
                    code, down: true, ..
                } => {
                    state.keys.insert(*code);
                }
                Input::Key {
                    code, down: false, ..
                } => {
                    state.keys.remove(code);
                }
                Input::Pointer {
                    id,
                    phase: PointerPhase::Down,
                    ..
                } => {
                    state.captured.insert(*id);
                }
                Input::Pointer {
                    id,
                    phase: PointerPhase::Up,
                    ..
                } => {
                    state.captured.remove(id);
                }
                Input::Focus(false) => {
                    state.keys.clear();
                    state.captured.clear();
                }
                _ => {}
            }
        }
        self.append(window, input)
    }

    pub(super) fn request(
        &mut self,
        key: WindowKey,
        number: Option<u64>,
    ) -> Result<CloseRequest, GuiError> {
        let state = self.state(key)?;
        if let Some(request) = state.pending {
            return Ok(request);
        }
        let serial = number
            .or_else(|| state.last_serial.checked_add(1))
            .filter(|n| *n > state.last_serial)
            .ok_or_else(stale)?;
        let request = CloseRequest {
            window: key,
            serial,
            revision: state.revision,
        };
        self.push(Some(key), Input::Close(request))?;
        let state = self.state(key)?;
        state.pending = Some(request);
        state.last_serial = serial;
        Ok(request)
    }
    fn decide(
        &mut self,
        key: WindowKey,
        reply: CloseRequest,
        accept: bool,
    ) -> Result<CloseAction, GuiError> {
        let state = self.state(key)?;
        if state.pending != Some(reply) {
            return Ok(CloseAction::Ignore);
        }
        Ok(if accept && reply.revision == state.revision {
            CloseAction::Accept
        } else {
            CloseAction::Cancel
        })
    }
    fn cancel(&mut self, key: WindowKey) -> Result<(), GuiError> {
        self.state(key)?.pending = None;
        self.events
            .retain(|e| e.window != Some(key) || !matches!(e.input, Input::Close(_)));
        Ok(())
    }
    pub(super) fn closed(&mut self, key: WindowKey) -> Result<(), GuiError> {
        self.windows.remove(&key).ok_or_else(stale)?;
        self.events.retain(|e| e.window != Some(key));
        self.append(Some(key), Input::Closed)
    }
}

fn stale() -> GuiError {
    GuiError::new(
        GuiErrorKind::Closed,
        "profile.gui.stale_window",
        "窓の世代または閉鎖要求が無効です。",
    )
}

impl ApplicationState {
    pub(super) fn inbox<T>(
        &self,
        f: impl FnOnce(&mut Inbox) -> Result<T, GuiError>,
    ) -> Result<T, GuiError> {
        self.with_queues(|q| f(&mut q.events))
            .ok_or_else(closed_application)?
    }
    pub(super) fn post(&self, key: Option<WindowKey>, input: Input) -> Result<(), GuiError> {
        let result = self.inbox(|q| q.push(key, input));
        self.signal();
        result
    }
    pub(super) fn signal(&self) {
        self.ready.notify_one();
        #[cfg(reml_gui_desktop)]
        if self.provider == GraphicsProfileProvider::System {
            if self.thread != std::thread::current().id() {
                desktop::wake();
            } else {
                #[cfg(target_os = "macos")]
                desktop::wake_if_waiting();
            }
        }
    }
}

impl Window {
    pub fn set_revision(&self, revision: u64) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        self.application
            .inbox(|q| q.set_revision(self.key(), revision))
    }
    pub fn keep_all_points(&self, enabled: bool) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        self.application.inbox(|q| {
            q.state(self.key())?.all_points = enabled;
            Ok(())
        })
    }
    pub fn redraw(&self) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        self.application.post(Some(self.key()), Input::Redraw)
    }
    pub fn request_close(&self) -> Result<CloseRequest, GuiError> {
        check_thread(&self.application)?;
        if self.application.provider == GraphicsProfileProvider::System {
            #[cfg(all(reml_gui_desktop, reml_gui_canvas))]
            return with_native(&self.application, |native| native.request_close(self.key()));
            #[cfg(not(all(reml_gui_desktop, reml_gui_canvas)))]
            return Err(availability_error(AvailabilityFailure::ProviderMissing));
        }
        self.application.inbox(|q| q.request(self.key(), None))
    }
    pub fn reply(&self, request: CloseRequest, accept: bool) -> Result<CloseAction, GuiError> {
        check_thread(&self.application)?;
        let key = self.key();
        let action = self.application.inbox(|q| {
            if !q.windows.contains_key(&key) {
                return Ok(CloseAction::Ignore);
            }
            q.decide(key, request, accept)
        })?;
        if action == CloseAction::Ignore {
            return Ok(action);
        }
        // 解除前に OS を呼ぶ。同期の閉鎖確定コールバックでも同じキューを借りられる。
        if self.application.provider == GraphicsProfileProvider::System {
            #[cfg(all(reml_gui_desktop, reml_gui_canvas))]
            with_native(&self.application, |native| native.resolve(request, action))?;
            #[cfg(not(all(reml_gui_desktop, reml_gui_canvas)))]
            return Err(availability_error(AvailabilityFailure::ProviderMissing));
        } else if action == CloseAction::Accept {
            self.application.inbox(|q| q.closed(key))?;
        }
        if action == CloseAction::Cancel {
            self.application.inbox(|q| q.cancel(key))?;
        }
        Ok(action)
    }
}

#[derive(Clone)]
pub struct WindowWaker {
    application: Weak<ApplicationState>,
    key: WindowKey,
}

impl WindowWaker {
    pub fn wake(&self) -> Result<(), GuiError> {
        let app = self.application.upgrade()
            .filter(|a| !a.closed.load(Ordering::Acquire))
            .ok_or_else(closed_application)?;
        app.post(Some(self.key), Input::Wake)
    }
}

#[derive(Clone)]
pub struct Waker(pub(super) Weak<ApplicationState>);
impl Waker {
    pub fn wake(&self) -> Result<(), GuiError> {
        let app = self
            .0
            .upgrade()
            .filter(|a| !a.closed.load(Ordering::Acquire))
            .ok_or_else(closed_application)?;
        app.post(None, Input::Wake)
    }
}
impl EventStream {
    pub fn waker(&self) -> Waker {
        Waker(Arc::downgrade(&self.application))
    }
    pub fn receive(&self, wait: Wait) -> Result<Received, GuiError> {
        receive_on(&self.application, wait)
    }
}

pub(super) fn receive_on(app: &Arc<ApplicationState>, wait: Wait) -> Result<Received, GuiError> {
    if app.thread != std::thread::current().id() {
        return Err(wrong_thread());
    }
    #[cfg(reml_gui_desktop)]
    let mut pumped = false;
    #[cfg(not(reml_gui_desktop))]
    let pumped = false;
    loop {
        if app.closed.load(Ordering::Acquire) {
            release_closed_applications();
            return Ok(Received::End);
        }
        let mut queues = app
            .queues
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if app.closed.load(Ordering::Acquire) {
            return Ok(Received::End);
        }
        let Some(current) = queues.as_mut() else {
            return Ok(Received::End);
        };
        if let Some(event) = current.events.pop() {
            return Ok(Received::Event(event));
        }
        let timeout = match wait {
            Wait::Poll if pumped || app.provider == GraphicsProfileProvider::Conformance => {
                return Ok(Received::Empty)
            }
            Wait::Poll => Some(std::time::Duration::ZERO),
            Wait::Until(deadline) => match deadline.checked_duration_since(Instant::now()) {
                Some(duration) => Some(duration),
                None => return Ok(Received::Empty),
            },
            Wait::Forever => None,
        };
        if app.provider == GraphicsProfileProvider::System {
            drop(queues);
            #[cfg(reml_gui_desktop)]
            {
                with_native(app, |native| {
                    #[cfg(target_os = "macos")]
                    {
                        native.step(timeout);
                        Ok(())
                    }
                    #[cfg(any(target_os = "linux", windows))]
                    native.step(timeout)
                })?;
                pumped = true;
                continue;
            }
            #[cfg(not(reml_gui_desktop))]
            return Err(availability_error(AvailabilityFailure::Unsupported));
        }
        if let Some(duration) = timeout {
            drop(
                app.ready
                    .wait_timeout(queues, duration)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        } else {
            drop(
                app.ready
                    .wait(queues)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn fixture() -> (Application, EventStream, Window, Window) {
        let mut app = application(ApplicationOptions {
            identifier: "test.inbox".into(),
            display_name: "受信試験".into(),
            background: true,
        })
        .unwrap();
        let stream = events(&app).unwrap();
        let options = WindowOptions {
            title: "編集".into(),
            width: 160,
            height: 80,
            visible: true,
        };
        let a = window(&mut app, &options).unwrap();
        let b = window(&mut app, &options).unwrap();
        (app, stream, a, b)
    }
    fn next(s: &EventStream) -> Event {
        let Received::Event(e) = s.receive(Wait::Poll).unwrap() else {
            panic!("イベントが必要です")
        };
        e
    }
    fn motion(id: u64, x: f64) -> Input {
        Input::Pointer {
            id,
            phase: PointerPhase::Move,
            x,
            y: 2.,
            button: 0,
            modifiers: 0,
            clicks: 1,
        }
    }
    #[test]
    fn replacing_actions_keeps_other_windows_and_redraws() {
        let (_app, _events, first, second) = fixture();
        let (a, b) = (first.key(), second.key());
        let mut queue = Inbox::default();
        queue.register(a);
        queue.register(b);
        queue.push(Some(a), Input::Activated(2)).unwrap();
        queue.push(Some(a), Input::Activated(3)).unwrap();
        queue.push(Some(b), Input::Activated(3)).unwrap();
        queue.push(Some(a), Input::Redraw).unwrap();
        queue.controls_presented(a).unwrap();
        assert_eq!(queue.pop().unwrap().input, Input::Activated(2));
        queue.controls_presented(a).unwrap();
        queue.push(Some(a), Input::Activated(3)).unwrap();
        let event = queue.pop().unwrap();
        assert_eq!(event.window, Some(b));
        assert_eq!(event.input, Input::Activated(3));
        assert_eq!(queue.pop().unwrap().input, Input::Redraw);
        assert_eq!(queue.pop().unwrap().input, Input::Activated(3));
        assert!(queue.pop().is_none());
    }

    #[test]
    fn ordered_per_window_and_preserve_pen_samples() {
        let (app, s, a, b) = fixture();
        a.redraw().unwrap();
        assert_eq!(next(&s).window, Some(a.key()));
        assert_eq!(next(&s).window, Some(b.key()));
        b.keep_all_points(true).unwrap();
        for (win, id, x) in [
            (&a, 1, 1.),
            (&a, 1, 2.),
            (&a, 2, 3.),
            (&b, 2, 4.),
            (&b, 2, 5.),
        ] {
            app.0.post(Some(win.key()), motion(id, x)).unwrap();
        }
        let mut seq = 0;
        for (id, x) in [(1, 2.), (2, 3.), (2, 4.), (2, 5.)] {
            let event = next(&s);
            assert!(event.sequence > seq);
            seq = event.sequence;
            assert_eq!(event.input, motion(id, x));
        }
        assert_eq!(s.receive(Wait::Poll), Ok(Received::Empty));
        close(app).unwrap();
        assert_eq!(s.receive(Wait::Forever), Ok(Received::End));
    }
    #[test]
    fn window_wakes_coalesce_without_crossing_generations() {
        let (app, s, a, b) = fixture();
        while s.receive(Wait::Poll).unwrap() != Received::Empty {}
        let first = a.waker();
        first.wake().unwrap();
        b.waker().wake().unwrap();
        first.wake().unwrap();
        assert_eq!(next(&s).window, Some(a.key()));
        assert_eq!(next(&s).window, Some(b.key()));
        assert_eq!(s.receive(Wait::Poll), Ok(Received::Empty));
        first.wake().unwrap();
        drop(a);
        assert!(first.wake().is_err());
        assert_eq!(s.receive(Wait::Poll), Ok(Received::Empty));
        close(app).unwrap();
        assert!(b.waker().wake().is_err());
    }

    #[test]
    fn wait_deadline_and_wake() {
        let (app, s, _, _) = fixture();
        while s.receive(Wait::Poll).unwrap() != Received::Empty {}
        let deadline = Instant::now() + Duration::from_millis(5);
        assert_eq!(s.receive(Wait::Until(deadline)), Ok(Received::Empty));
        assert!(Instant::now() >= deadline);
        let waker = s.waker();
        let task = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            waker.wake().unwrap();
        });
        let Received::Event(event) = s
            .receive(Wait::Until(Instant::now() + Duration::from_secs(2)))
            .unwrap()
        else {
            panic!("起床できません")
        };
        assert_eq!((event.window, event.input), (None, Input::Wake));
        task.join().unwrap();
        close(app).unwrap();
        assert_eq!(s.waker().wake().unwrap_err().kind, GuiErrorKind::Closed);
    }
    #[test]
    fn overflow_resets_capture_without_losing_close() {
        let (app, s, a, _) = fixture();
        while s.receive(Wait::Poll).unwrap() != Received::Empty {}
        let key = Some(a.key());
        app.0
            .post(
                key,
                Input::Key {
                    code: 7,
                    modifiers: 0,
                    down: true,
                    repeat: false,
                    characters: "あ".into(),
                },
            )
            .unwrap();
        app.0
            .post(
                key,
                Input::Pointer {
                    id: 3,
                    phase: PointerPhase::Down,
                    x: 0.,
                    y: 0.,
                    button: 1,
                    modifiers: 0,
                    clicks: 1,
                },
            )
            .unwrap();
        for _ in 2..MAX_EVENT_QUEUE {
            app.0.post(None, Input::Wake).unwrap();
        }
        for _ in 0..2 {
            assert_eq!(
                app.0.post(None, Input::Wake).unwrap_err().kind,
                GuiErrorKind::LimitExceeded
            );
        }
        let r = a.request_close().unwrap();
        app.0
            .inbox(|q| {
                let state = q.state(a.key())?;
                assert!(state.keys.is_empty() && state.captured.is_empty());
                Ok(())
            })
            .unwrap();
        for _ in 0..MAX_EVENT_QUEUE {
            next(&s);
        }
        assert_eq!(next(&s).input, Input::InputLost { count: 2 });
        assert_eq!(next(&s).input, Input::Close(r));
        assert_eq!(a.request_close(), Ok(r));
        assert_eq!(s.receive(Wait::Poll), Ok(Received::Empty));
        close(app).unwrap();
    }
    #[test]
    fn close_once_if_window_generation_serial_and_revision_match() {
        let (app, s, a, b) = fixture();
        a.set_revision(7).unwrap();
        let r = a.request_close().unwrap();
        for stale in [
            CloseRequest {
                window: b.key(),
                ..r
            },
            CloseRequest {
                window: WindowKey {
                    generation: 2,
                    ..a.key()
                },
                ..r
            },
            CloseRequest { serial: 0, ..r },
            CloseRequest { revision: 6, ..r },
        ] {
            assert_eq!(a.reply(stale, true), Ok(CloseAction::Ignore));
        }
        a.set_revision(8).unwrap();
        assert_eq!(a.reply(r, true), Ok(CloseAction::Cancel));
        assert_eq!(a.reply(r, true), Ok(CloseAction::Ignore));
        let again = a.request_close().unwrap();
        assert_ne!(r.serial, again.serial);
        assert_eq!(a.reply(again, true), Ok(CloseAction::Accept));
        assert_eq!(a.reply(again, true), Ok(CloseAction::Ignore));
        assert_eq!(next(&s).window, Some(b.key()));
        assert_eq!(next(&s).input, Input::Closed);
        assert_eq!(a.redraw().unwrap_err().kind, GuiErrorKind::Closed);
        b.redraw().unwrap();
        close(app).unwrap();
    }
}
