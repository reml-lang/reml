//! `reml-profile-gui` の公開ハンドルと提供元 ABI。

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod appkit;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use appkit as desktop;
#[cfg(all(target_os = "linux", reml_gui_canvas))]
mod wayland;
#[cfg(all(target_os = "linux", reml_gui_canvas))]
use wayland as desktop;
#[cfg(all(windows, reml_gui_canvas))]
mod win32;
#[cfg(all(windows, reml_gui_canvas))]
use win32 as desktop;

#[cfg(reml_gui_canvas)]
pub mod frame;
pub mod space;

#[cfg(reml_gui_canvas)]
pub mod ui;

mod abi_v3;
#[cfg(reml_audio)]
pub(crate) fn audio_window(owner: *mut std::ffi::c_void) -> Result<Window, GuiError> {
    abi_v3::window_handle(owner)
}
pub mod edit;
pub mod game;
#[cfg(reml_gui_canvas)]
mod ime_client;
#[cfg(all(reml_gui_canvas, target_os = "linux"))]
mod ime_wayland;
mod inbox;
mod input;
mod renderer;
pub use inbox::{Received, Wait, Waker, WindowWaker};
pub use input::{CloseAction, CloseRequest, Event, Input, PointerPhase, WindowKey};
pub use renderer::{Reason, Renderer, Selection, Usage};

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::ThreadId;

use once_cell::sync::Lazy;
use reml_contracts::stdlib::v3::{GraphicsProfileProvider, GUI_CONFORMANCE_MASK, GUI_SYSTEM_MASK};

use crate::profile_graphics::{selected_provider, AvailabilityFailure};

const MAX_IDENTIFIER_BYTES: usize = 255;
const MAX_DISPLAY_NAME_BYTES: usize = 1024;
const MAX_WINDOW_EDGE: usize = 16_384;
const MAX_EVENT_QUEUE: usize = 256;
const MAX_NOTIFICATION_BYTES: usize = 65_536;
static NEXT_APPLICATION_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_WINDOW_ID: AtomicU64 = AtomicU64::new(1);
static LIVE_VALUES: AtomicUsize = AtomicUsize::new(0);
static CONFORMANCE_PRIMARY: Mutex<Weak<ApplicationState>> = Mutex::new(Weak::new());
static SYSTEM_PRIMARY: Mutex<Weak<ApplicationState>> = Mutex::new(Weak::new());

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationOptions {
    pub identifier: String,
    pub display_name: String,
    pub background: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowOptions {
    pub title: String,
    pub width: usize,
    pub height: usize,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum GuiEvent {
    Wake = 0,
    CloseRequested = 1,
    RedrawRequested = 2,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notification {
    pub title: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum GuiErrorKind {
    ProviderMissing = 0,
    Unsupported = 1,
    Unavailable = 2,
    Denied = 3,
    InvalidOptions = 4,
    WrongThread = 5,
    Closed = 6,
    LimitExceeded = 7,
    ProviderFailure = 8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuiError {
    pub kind: GuiErrorKind,
    pub code: &'static str,
    pub message: &'static str,
    pub context: BTreeMap<String, String>,
}

impl GuiError {
    fn new(kind: GuiErrorKind, code: &'static str, message: &'static str) -> Self {
        Self {
            kind,
            code,
            message,
            context: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
struct ApplicationState {
    id: u64,
    thread: ThreadId,
    options: ApplicationOptions,
    provider: GraphicsProfileProvider,
    closed: AtomicBool,
    stream_active: AtomicBool,
    queues: Mutex<Option<GuiQueues>>,
    ready: std::sync::Condvar,
}

#[derive(Debug, Default)]
struct GuiQueues {
    events: inbox::Inbox,
    notifications: Vec<Notification>,
}

impl ApplicationState {
    fn with_queues<T>(&self, operation: impl FnOnce(&mut GuiQueues) -> T) -> Option<T> {
        self.queues
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
            .map(operation)
    }

    fn release_queues(&self) {
        debug_assert_eq!(self.thread, std::thread::current().id());
        self.queues
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
}

struct OwnedApplication {
    state: Arc<ApplicationState>,
    #[cfg(reml_gui_desktop)]
    native: Option<desktop::Application>,
}

impl Drop for OwnedApplication {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        self.state.release_queues();
    }
}

thread_local! {
    static OWNER_APPLICATIONS: RefCell<Vec<OwnedApplication>> = {
        // スレッド終了時も AppKit の破棄中に自動解放プールを作れるよう、
        // objc2 のスレッドローカル領域を所有者リストより先に初期化する。
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        objc2::rc::autoreleasepool(|_| ());
        RefCell::new(Vec::new())
    };
}

fn release_closed_applications() {
    OWNER_APPLICATIONS.with(|applications| {
        let Ok(mut owned) = applications.try_borrow_mut() else {
            return;
        };
        owned.retain_mut(|application| {
            let keep = !application.state.closed.load(Ordering::Acquire)
                && Arc::strong_count(&application.state) > 1;
            #[cfg(reml_gui_desktop)]
            if keep {
                if let Some(native) = &mut application.native {
                    native.release_unused_windows();
                }
            }
            keep
        });
    });
}

#[cfg(reml_gui_desktop)]
fn with_native<T>(
    application: &ApplicationState,
    operation: impl FnOnce(&mut desktop::Application) -> Result<T, GuiError>,
) -> Result<T, GuiError> {
    let run = || {
        OWNER_APPLICATIONS.with(|applications| {
            let mut applications = applications.try_borrow_mut().map_err(|_| {
                GuiError::new(
                    GuiErrorKind::ProviderFailure,
                    "profile.gui.busy",
                    "GUI 操作中の再入はできません。",
                )
            })?;
            let native = applications
                .iter_mut()
                .find(|owner| owner.state.id == application.id)
                .and_then(|owner| owner.native.as_mut())
                .ok_or_else(closed_application)?;
            operation(native)
        })
    };
    #[cfg(target_os = "macos")]
    return objc2::rc::autoreleasepool(|_| run());
    #[cfg(any(target_os = "linux", windows))]
    run()
}

#[derive(Debug)]
pub struct Application(Arc<ApplicationState>);

#[derive(Clone, Debug)]
pub struct Window {
    id: u64,
    application: Arc<ApplicationState>,
    generation: u64,
    _lease: Arc<WindowLease>,
}

#[derive(Debug)]
struct WindowLease {
    app: Weak<ApplicationState>,
    key: WindowKey,
}
impl Drop for WindowLease {
    fn drop(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if app.provider == GraphicsProfileProvider::Conformance || !cfg!(reml_gui_canvas) {
            let _ = app.inbox(|q| {
                q.forget(self.key);
                Ok(())
            });
        }
        if app.provider == GraphicsProfileProvider::System {
            if app.thread == std::thread::current().id() {
                #[cfg(reml_gui_desktop)]
                let _ = OWNER_APPLICATIONS.try_with(|owners| {
                    if let Ok(mut owners) = owners.try_borrow_mut() {
                        if let Some(native) = owners
                            .iter_mut()
                            .find(|owner| owner.state.id == app.id)
                            .and_then(|owner| owner.native.as_mut())
                        {
                            native.release_unused_windows();
                        }
                    }
                });
            } else {
                app.signal();
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Clipboard {
    application: Arc<ApplicationState>,
}

#[derive(Debug)]
pub struct EventStream {
    application: Arc<ApplicationState>,
}

impl Drop for EventStream {
    fn drop(&mut self) {
        self.application
            .stream_active
            .store(false, Ordering::Release);
    }
}

impl Clipboard {
    pub fn application_id(&self) -> u64 {
        self.application.id
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccessibilityTree {
    pub root_role: String,
    pub node_count: usize,
    pub generation: u64,
    pub text: String,
}

fn check_thread(application: &ApplicationState) -> Result<(), GuiError> {
    release_closed_applications();
    if application.closed.load(Ordering::Acquire) {
        return Err(closed_application());
    }
    if std::thread::current().id() != application.thread {
        return Err(wrong_thread());
    }
    Ok(())
}

fn wrong_thread() -> GuiError {
    GuiError::new(
        GuiErrorKind::WrongThread,
        "profile.gui.wrong_thread",
        "GUI handle used outside its creating thread",
    )
}

#[cfg(reml_gui_desktop)]
fn closed_window() -> GuiError {
    GuiError::new(
        GuiErrorKind::Closed,
        "profile.gui.closed",
        "ウィンドウは閉じられています。",
    )
}

fn closed_application() -> GuiError {
    GuiError::new(
        GuiErrorKind::Closed,
        "profile.gui.closed",
        "application is closed",
    )
}

pub fn application(options: ApplicationOptions) -> Result<Application, GuiError> {
    application_for(GraphicsProfileProvider::Conformance, options)
}

fn application_for(
    provider: GraphicsProfileProvider,
    options: ApplicationOptions,
) -> Result<Application, GuiError> {
    release_closed_applications();
    if options.identifier.is_empty()
        || options.identifier.len() > MAX_IDENTIFIER_BYTES
        || options.identifier.contains('\0')
        || options.display_name.is_empty()
        || options.display_name.len() > MAX_DISPLAY_NAME_BYTES
    {
        return Err(GuiError::new(
            GuiErrorKind::InvalidOptions,
            "profile.gui.invalid_options",
            "application identifier or display name is invalid",
        ));
    }
    let primary = match provider {
        GraphicsProfileProvider::Conformance => &CONFORMANCE_PRIMARY,
        GraphicsProfileProvider::System => &SYSTEM_PRIMARY,
    };
    let mut primary = primary
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if primary
        .upgrade()
        .is_some_and(|app| !app.closed.load(Ordering::Acquire))
    {
        return Err(GuiError::new(
            GuiErrorKind::LimitExceeded,
            "profile.gui.primary_active",
            "この提供元には使用中のアプリケーションがあります。",
        ));
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let native = if provider == GraphicsProfileProvider::System {
        Some(objc2::rc::autoreleasepool(|_| {
            appkit::Application::open(options.background)
        })?)
    } else {
        None
    };
    #[cfg(all(any(target_os = "linux", windows), reml_gui_canvas))]
    let native = if provider == GraphicsProfileProvider::System {
        Some(desktop::Application::open()?)
    } else {
        None
    };
    #[cfg(not(reml_gui_desktop))]
    if provider == GraphicsProfileProvider::System {
        return Err(availability_error(AvailabilityFailure::Unsupported));
    }
    let application = Arc::new(ApplicationState {
        id: NEXT_APPLICATION_ID.fetch_add(1, Ordering::Relaxed),
        thread: std::thread::current().id(),
        options,
        provider,
        closed: AtomicBool::new(false),
        stream_active: AtomicBool::new(false),
        ready: std::sync::Condvar::new(),
        queues: Mutex::new(Some(GuiQueues::default())),
    });
    *primary = Arc::downgrade(&application);
    OWNER_APPLICATIONS.with(|applications| {
        applications.borrow_mut().push(OwnedApplication {
            state: Arc::clone(&application),
            #[cfg(reml_gui_desktop)]
            native,
        });
    });
    Ok(Application(application))
}

pub fn clipboard(application: &Application) -> Result<Clipboard, GuiError> {
    check_thread(&application.0)?;
    if application.0.provider == GraphicsProfileProvider::System {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        with_native(&application.0, appkit::Application::clipboard)?;
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        return Err(availability_error(AvailabilityFailure::Unsupported));
    }
    Ok(Clipboard {
        application: Arc::clone(&application.0),
    })
}

pub fn conformance_window(application: &Application) -> Result<Window, GuiError> {
    check_thread(&application.0)?;
    if application.0.provider != GraphicsProfileProvider::Conformance {
        return Err(availability_error(AvailabilityFailure::Unsupported));
    }
    let id = NEXT_WINDOW_ID.fetch_add(1, Ordering::Relaxed);
    application.0.inbox(|q| {
        q.register(WindowKey { id, generation: 1 });
        Ok(())
    })?;
    Ok(Window {
        id,
        application: Arc::clone(&application.0),
        generation: 1,
        _lease: Arc::new(WindowLease {
            app: Arc::downgrade(&application.0),
            key: WindowKey { id, generation: 1 },
        }),
    })
}

pub fn window(application: &mut Application, options: &WindowOptions) -> Result<Window, GuiError> {
    check_thread(&application.0)?;
    if options.title.contains('\0')
        || options.title.len() > MAX_DISPLAY_NAME_BYTES
        || options.width == 0
        || options.height == 0
        || options.width > MAX_WINDOW_EDGE
        || options.height > MAX_WINDOW_EDGE
    {
        return Err(GuiError::new(
            GuiErrorKind::InvalidOptions,
            "profile.gui.invalid_options",
            "window dimensions or title are invalid",
        ));
    }
    let id = NEXT_WINDOW_ID.fetch_add(1, Ordering::Relaxed);
    let key = WindowKey { id, generation: 1 };
    application.0.inbox(|q| {
        q.register(key);
        Ok(())
    })?;
    #[cfg(reml_gui_desktop)]
    if application.0.provider == GraphicsProfileProvider::System {
        let lease = Arc::new(WindowLease {
            app: Arc::downgrade(&application.0),
            key,
        });
        if let Err(error) = with_native(&application.0, |native| {
            native.window(id, options, &application.0, Arc::downgrade(&lease))
        }) {
            let _ = application.0.inbox(|q| {
                q.forget(key);
                Ok(())
            });
            return Err(error);
        }
        return Ok(Window {
            id,
            application: Arc::clone(&application.0),
            generation: 1,
            _lease: lease,
        });
    }
    let window = Window {
        id,
        application: Arc::clone(&application.0),
        generation: 1,
        _lease: Arc::new(WindowLease {
            app: Arc::downgrade(&application.0),
            key: WindowKey { id, generation: 1 },
        }),
    };
    if options.visible {
        window.redraw()?;
    }
    Ok(window)
}

pub fn events(application: &Application) -> Result<EventStream, GuiError> {
    check_thread(&application.0)?;
    if application.0.stream_active.swap(true, Ordering::AcqRel) {
        return Err(GuiError::new(
            GuiErrorKind::LimitExceeded,
            "profile.gui.event_stream_active",
            "このアプリケーションには使用中のイベントストリームがあります。",
        ));
    }
    let stream = EventStream {
        application: Arc::clone(&application.0),
    };
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if application.0.provider == GraphicsProfileProvider::System {
        with_native(&application.0, |native| {
            native.pump_events();
            Ok(())
        })?;
    }
    Ok(stream)
}

pub fn dispatch(application: &mut Application, event: GuiEvent) -> Result<(), GuiError> {
    check_thread(&application.0)?;
    enqueue_event(&application.0, event)?;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if application.0.provider == GraphicsProfileProvider::System {
        with_native(&application.0, |native| {
            native.dispatch(event);
            Ok(())
        })?;
    }
    Ok(())
}

fn event_queue_limit() -> GuiError {
    GuiError::new(
        GuiErrorKind::LimitExceeded,
        "profile.gui.event_queue_limit",
        "event queue limit reached",
    )
}

fn enqueue_event(application: &ApplicationState, event: GuiEvent) -> Result<(), GuiError> {
    application.post(
        None,
        match event {
            GuiEvent::Wake => Input::Wake,
            GuiEvent::CloseRequested => Input::CloseNotice,
            GuiEvent::RedrawRequested => Input::Redraw,
        },
    )
}

pub fn notify(application: &Application, notification: &Notification) -> Result<(), GuiError> {
    check_thread(&application.0)?;
    if notification.title.len() + notification.body.len() > MAX_NOTIFICATION_BYTES {
        return Err(GuiError::new(
            GuiErrorKind::LimitExceeded,
            "profile.gui.notification_limit",
            "notification text limit exceeded",
        ));
    }
    if application.0.provider == GraphicsProfileProvider::System {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return with_native(&application.0, |_| appkit::notify(notification));
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        return Err(availability_error(AvailabilityFailure::Unsupported));
    }
    application
        .0
        .with_queues(|queues| queues.notifications.push(notification.clone()))
        .ok_or_else(closed_application)
}

pub fn close(application: Application) -> Result<(), GuiError> {
    let already_closed = application.0.closed.swap(true, Ordering::AcqRel);
    // 待機に入る直前のスレッドとも同期する。
    application.0.with_queues(|_| ());
    application.0.signal();
    if std::thread::current().id() != application.0.thread {
        return Err(wrong_thread());
    }
    release_closed_applications();
    if already_closed {
        return Err(closed_application());
    }
    Ok(())
}

/// Deterministic observation point reserved for the event stream fixture.
pub fn conformance_next_event(stream: &EventStream) -> Option<GuiEvent> {
    check_thread(&stream.application).ok()?;
    if stream.application.provider != GraphicsProfileProvider::Conformance {
        return None;
    }
    stream
        .application
        .with_queues(|queues| queues.events.pop())
        .flatten()
        .map(|e| match e.input {
            Input::Redraw => GuiEvent::RedrawRequested,
            Input::Close(_) | Input::CloseNotice | Input::Closed => GuiEvent::CloseRequested,
            _ => GuiEvent::Wake,
        })
}

pub fn accessibility(window: &Window) -> Result<AccessibilityTree, GuiError> {
    check_thread(&window.application)?;
    window.application.inbox(|q| q.validate(window.key()))?;
    if window.application.provider == GraphicsProfileProvider::System {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return with_native(&window.application, |native| {
            native.accessibility(window.id)
        });
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        return Err(availability_error(AvailabilityFailure::Unsupported));
    }
    Ok(AccessibilityTree {
        root_role: "window".into(),
        node_count: 1,
        generation: window.generation,
        text: format!(
            "{}:{}:{}",
            window.application.id, window.application.options.display_name, window.id
        ),
    })
}

#[allow(
    dead_code,
    reason = "opaque clipboard payload is observed through lease lifetime and release"
)]
#[derive(Debug)]
enum GuiAbiValue {
    Application(Application),
    Window(Window),
    Clipboard(Clipboard),
    Canvas(abi_v3::Recording),
    EventStream(EventStream),
}

static ABI_OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> = Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_abi_value(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload_id = payload as usize;
    let mut owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let owner = owners
        .iter()
        .find_map(|(owner, registered)| (*registered == payload_id).then_some(*owner));
    if let Some(owner) = owner {
        owners.remove(&owner);
        drop(unsafe { Box::from_raw(payload.cast::<GuiAbiValue>()) });
        LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    }
}

fn abi_value(value: GuiAbiValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_abi_value as *mut c_void) };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<GuiAbiValue>()) });
        return std::ptr::null_mut();
    }
    ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(owner as usize, payload as usize);
    LIVE_VALUES.fetch_add(1, Ordering::Relaxed);
    owner
}

unsafe fn with_value_ref<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&GuiAbiValue) -> R,
) -> Option<R> {
    let owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let payload = *owners.get(&(pointer as usize))?;
    Some(operation(unsafe { &*(payload as *const GuiAbiValue) }))
}

unsafe fn with_value_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut GuiAbiValue) -> R,
) -> Option<R> {
    let owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let payload = *owners.get(&(pointer as usize))?;
    Some(operation(unsafe { &mut *(payload as *mut GuiAbiValue) }))
}

unsafe fn take_value(pointer: *mut c_void) -> Option<GuiAbiValue> {
    let payload = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(pointer as usize))?;
    unsafe { crate::dec_ref(pointer) };
    LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    Some(*unsafe { Box::from_raw(payload as *mut GuiAbiValue) })
}

unsafe fn string(value: *mut c_void) -> Option<String> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_STRING {
        return None;
    }
    Some(unsafe { crate::runtime_string_from_abi(crate::reml_unbox_string(value)) })
}

unsafe fn boolean(value: *mut c_void) -> Option<bool> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { crate::reml_unbox_bool(value) })
}

unsafe fn int(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn options(value: *mut c_void) -> Option<ApplicationOptions> {
    Some(ApplicationOptions {
        identifier: unsafe { string(crate::reml_field_access(value, c"identifier".as_ptr())) }?,
        display_name: unsafe { string(crate::reml_field_access(value, c"display_name".as_ptr())) }?,
        background: unsafe { boolean(crate::reml_field_access(value, c"background".as_ptr())) }?,
    })
}

unsafe fn window_options(value: *mut c_void) -> Option<WindowOptions> {
    Some(WindowOptions {
        title: unsafe { string(crate::reml_field_access(value, c"title".as_ptr())) }?,
        width: unsafe { int(crate::reml_field_access(value, c"width".as_ptr())) }?,
        height: unsafe { int(crate::reml_field_access(value, c"height".as_ptr())) }?,
        visible: unsafe { boolean(crate::reml_field_access(value, c"visible".as_ptr())) }?,
    })
}

unsafe fn gui_event(value: *mut c_void) -> Option<GuiEvent> {
    if unsafe { crate::reml_is_ctor_tag(value, GuiEvent::Wake as i32) } {
        Some(GuiEvent::Wake)
    } else if unsafe { crate::reml_is_ctor_tag(value, GuiEvent::CloseRequested as i32) } {
        Some(GuiEvent::CloseRequested)
    } else if unsafe { crate::reml_is_ctor_tag(value, GuiEvent::RedrawRequested as i32) } {
        Some(GuiEvent::RedrawRequested)
    } else {
        None
    }
}

unsafe fn notification(value: *mut c_void) -> Option<Notification> {
    Some(Notification {
        title: unsafe { string(crate::reml_field_access(value, c"title".as_ptr())) }?,
        body: unsafe { string(crate::reml_field_access(value, c"body".as_ptr())) }?,
    })
}

unsafe fn gui_error_value(error: GuiError) -> *mut c_void {
    unsafe {
        crate::profile_graphics::error_record(
            error.kind as i32,
            error.code,
            error.message,
            error.context,
        )
    }
}

unsafe fn availability_error_value(error: GuiError) -> *mut c_void {
    let capability = unsafe { crate::runtime_box_string("profile.gui.clipboard") };
    let profile = unsafe { crate::runtime_box_string("reml-profile-gui") };
    let tag = |value| unsafe { crate::reml_adt_new(value, std::ptr::null_mut()) };
    let denial = if error.kind == GuiErrorKind::Denied {
        tag(1)
    } else {
        std::ptr::null_mut()
    };
    let unavailable = match error.kind {
        GuiErrorKind::ProviderMissing => tag(0),
        GuiErrorKind::Unavailable => tag(2),
        GuiErrorKind::ProviderFailure => tag(3),
        _ => std::ptr::null_mut(),
    };
    let value = unsafe {
        crate::availability_abi::p50_errors_availability_error(
            error.code,
            capability,
            profile,
            error.message,
            denial,
            unavailable,
        )
    };
    unsafe {
        // プロファイルの直接呼び出しでも AvailabilityError のフィールド名を保持する。
        if !value.is_null() {
            let schema =
                b"code\x1fcapability\x1fprofile\x1fmessage\x1fdenial_reason\x1funavailable_reason";
            crate::reml_source_metadata_register_record(
                value,
                schema.as_ptr(),
                schema.len() as i64,
            );
        }
        crate::dec_ref(capability);
        crate::dec_ref(profile);
        crate::dec_ref(denial);
        crate::dec_ref(unavailable);
    }
    value
}

unsafe fn result<T>(value: Result<T, GuiError>, ok: impl FnOnce(T) -> *mut c_void) -> *mut c_void {
    match value {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(gui_error_value(error)) },
    }
}

fn boundary_error() -> *mut c_void {
    unsafe {
        result::<()>(
            Err(GuiError::new(
                GuiErrorKind::ProviderFailure,
                "profile.gui.provider_failure",
                "invalid profile.gui ABI value",
            )),
            |_| std::ptr::null_mut(),
        )
    }
}

#[export_name = "reml_profile_gui_application_v1"]
pub extern "C" fn application_v1(value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        application_for_abi(GraphicsProfileProvider::Conformance, value)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn application_for_abi(provider: GraphicsProfileProvider, value: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(options) = options(value) else {
            return boundary_error();
        };
        let opened = application_for(provider, options);
        #[cfg(reml_gui_gpu)]
        let opened = opened.and_then(|app| {
            if provider == GraphicsProfileProvider::System {
                // AOT 用ホストの構築時に固定した実装だけを使い、Reml からパスを受け取らない。
                app.install_build_egl()?;
            }
            Ok(app)
        });
        result(opened, |application| {
            abi_value(GuiAbiValue::Application(application))
        })
    }
}

fn availability_error(failure: AvailabilityFailure) -> GuiError {
    let (kind, code) = match failure {
        AvailabilityFailure::ProviderMissing => (
            GuiErrorKind::ProviderMissing,
            "profile.gui.provider_missing",
        ),
        AvailabilityFailure::Unsupported => (GuiErrorKind::Unsupported, "profile.gui.unsupported"),
        AvailabilityFailure::Unavailable => (GuiErrorKind::Unavailable, "profile.gui.unavailable"),
        AvailabilityFailure::Denied => (GuiErrorKind::Denied, "profile.gui.denied"),
    };
    let mut error = GuiError::new(kind, code, failure.message());
    if kind == GuiErrorKind::Denied {
        error.context.insert("capability".into(), "gui".into());
    }
    error
}

fn launch_provider(launch: u64) -> Result<GraphicsProfileProvider, GuiError> {
    match selected_provider(launch, reml_contracts::stdlib::v3::PROFILE_GUI_ID, "gui")
        .map_err(availability_error)?
    {
        GUI_CONFORMANCE_MASK => Ok(GraphicsProfileProvider::Conformance),
        GUI_SYSTEM_MASK => Ok(GraphicsProfileProvider::System),
        _ => Err(availability_error(AvailabilityFailure::Unavailable)),
    }
}

/// ネイティブの起動ラッパーで選択した提供元と権限を照合する。
pub fn application_from_launch(
    launch: u64,
    options: ApplicationOptions,
) -> Result<Application, GuiError> {
    application_for(launch_provider(launch)?, options)
}

#[export_name = "reml_profile_gui_application_v2"]
pub extern "C" fn application_v2(value: *mut c_void, launch: u64) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| match launch_provider(launch) {
        Ok(provider) => application_for_abi(provider, value),
        Err(error) => unsafe { result::<()>(Err(error), |_| std::ptr::null_mut()) },
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_clipboard_v1"]
pub extern "C" fn clipboard_v1(application: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = with_value_ref(application, |value| match value {
            GuiAbiValue::Application(application) => clipboard(application),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        match outcome {
            Ok(clipboard) => {
                crate::reml_result_ok_payload(abi_value(GuiAbiValue::Clipboard(clipboard)))
            }
            Err(error) => crate::reml_result_err_payload(availability_error_value(error)),
        }
    }))
    .unwrap_or_else(|_| unsafe {
        crate::reml_result_err_payload(availability_error_value(GuiError::new(
            GuiErrorKind::ProviderFailure,
            "profile.gui.provider_failure",
            "invalid profile.gui clipboard ABI value",
        )))
    })
}

#[export_name = "reml_profile_gui_accessibility_v1"]
pub extern "C" fn accessibility_v1(window: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = with_value_ref(window, |value| match value {
            GuiAbiValue::Window(window) => accessibility(window),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "window handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "window handle is invalid",
            ))
        });
        result(outcome, |tree| {
            crate::profile_graphics::named_record(
                vec![
                    crate::runtime_box_string(&tree.root_role),
                    crate::reml_box_i64(tree.node_count as i64),
                    crate::reml_box_i64(tree.generation as i64),
                    crate::runtime_box_string(&tree.text),
                ],
                b"root_role\x1fnode_count\x1fgeneration\x1ftext",
            )
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_window_v1"]
pub extern "C" fn window_v1(application: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(options) = window_options(options) else {
            return boundary_error();
        };
        let outcome = with_value_mut(application, |value| match value {
            GuiAbiValue::Application(application) => window(application, &options),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        result(outcome, |window| abi_value(GuiAbiValue::Window(window)))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_events_v1"]
pub extern "C" fn events_v1(application: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = with_value_ref(application, |value| match value {
            GuiAbiValue::Application(application) => events(application),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        result(outcome, |stream| {
            abi_value(GuiAbiValue::EventStream(stream))
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_dispatch_v1"]
pub extern "C" fn dispatch_v1(application: *mut c_void, event: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(event) = gui_event(event) else {
            return boundary_error();
        };
        let outcome = with_value_mut(application, |value| match value {
            GuiAbiValue::Application(application) => dispatch(application, event),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        result(outcome, |()| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_notify_v1"]
pub extern "C" fn notify_v1(application: *mut c_void, value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(notification) = notification(value) else {
            return boundary_error();
        };
        let outcome = with_value_ref(application, |value| match value {
            GuiAbiValue::Application(application) => notify(application, &notification),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        result(outcome, |()| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_close_v1"]
pub extern "C" fn close_v1(application: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(GuiAbiValue::Application(application)) = take_value(application) else {
            return result::<()>(Err(closed_application()), |_| std::ptr::null_mut());
        };
        result(close(application), |()| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

/// Entry point reserved for the ahead-of-time accessibility conformance fixture.
#[export_name = "reml_profile_gui_conformance_window_v1"]
pub extern "C" fn conformance_window_v1(application: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = with_value_ref(application, |value| match value {
            GuiAbiValue::Application(application) => conformance_window(application),
            _ => Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.closed",
                "application handle is invalid",
            ))
        });
        result(outcome, |window| abi_value(GuiAbiValue::Window(window)))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gui_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if !ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains_key(&(value as usize))
    {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> ApplicationOptions {
        ApplicationOptions {
            identifier: "dev.reml.fixture".into(),
            display_name: "Fixture".into(),
            background: true,
        }
    }

    #[test]
    fn application_preserves_borrow_child_leases_and_snapshots() {
        let application = application(options()).unwrap();
        let clipboard = clipboard(&application).unwrap();
        let window = conformance_window(&application).unwrap();
        let tree = accessibility(&window).unwrap();
        assert_eq!(tree.node_count, 1);
        assert!(Arc::strong_count(&application.0) >= 3);
        drop(application);
        assert_eq!(clipboard.application.options.display_name, "Fixture");
        assert_eq!(tree.root_role, "window");
    }

    #[test]
    fn gui_distinguishes_invalid_options_from_wrong_thread() {
        assert_eq!(
            application(ApplicationOptions {
                identifier: String::new(),
                display_name: "x".into(),
                background: false
            })
            .unwrap_err()
            .kind,
            GuiErrorKind::InvalidOptions
        );
        let application = application(options()).unwrap();
        let error = std::thread::spawn(move || clipboard(&application).unwrap_err())
            .join()
            .unwrap();
        assert_eq!(error.kind, GuiErrorKind::WrongThread);
    }

    #[test]
    fn window_events_notifications_and_close_preserve_state_transitions() {
        let mut application = application(options()).unwrap();
        let stream = events(&application).unwrap();
        let window = window(
            &mut application,
            &WindowOptions {
                title: "Fixture".into(),
                width: 640,
                height: 480,
                visible: true,
            },
        )
        .unwrap();
        assert_eq!(
            conformance_next_event(&stream),
            Some(GuiEvent::RedrawRequested)
        );
        dispatch(&mut application, GuiEvent::Wake).unwrap();
        assert_eq!(conformance_next_event(&stream), Some(GuiEvent::Wake));
        notify(
            &application,
            &Notification {
                title: "Reml".into(),
                body: "conformance".into(),
            },
        )
        .unwrap();
        assert_eq!(
            application
                .0
                .with_queues(|queues| queues.notifications.len()),
            Some(1)
        );
        assert_eq!(accessibility(&window).unwrap().root_role, "window");
        close(application).unwrap();
        assert_eq!(
            accessibility(&window).unwrap_err().kind,
            GuiErrorKind::Closed
        );
        assert_eq!(conformance_next_event(&stream), None);
    }

    #[test]
    fn only_one_stream_is_active_and_dropping_it_allows_a_new_stream() {
        let application = application(options()).unwrap();
        let stream = events(&application).unwrap();
        let duplicate = events(&application).unwrap_err();
        assert_eq!(duplicate.code, "profile.gui.event_stream_active");
        drop(stream);
        assert!(events(&application).is_ok());
    }

    #[test]
    fn primary_lease_rejects_duplicate_and_nul_identifier() {
        let mut invalid = options();
        invalid.identifier.push('\0');
        assert_eq!(
            application(invalid).unwrap_err().kind,
            GuiErrorKind::InvalidOptions
        );
        let app = application(options()).unwrap();
        let child = clipboard(&app).unwrap();
        drop(app);
        assert_eq!(
            application(options()).unwrap_err().code,
            "profile.gui.primary_active"
        );
        drop(child);
        assert!(application(options()).is_ok());
    }

    #[test]
    fn clipboard_failure_projects_availability_without_changing_the_gui_code() {
        unsafe {
            let denied = availability_error_value(GuiError::new(
                GuiErrorKind::Denied,
                "profile.gui.denied",
                "denied",
            ));
            assert_eq!(
                crate::reml_field_access(denied, c"code".as_ptr()),
                crate::reml_field_access(denied, c"0".as_ptr())
            );
            let reason = crate::reml_field_access(denied, c"4".as_ptr());
            assert!(crate::reml_is_ctor_tag(reason, 1));
            assert!(crate::reml_field_access(denied, c"5".as_ptr()).is_null());
            crate::dec_ref(denied);
            let closed = clipboard_v1(std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(closed, 1));
            let value = crate::reml_adt_payload(closed);
            let code = crate::reml_field_access(value, c"0".as_ptr());
            assert_eq!(
                crate::runtime_string_from_abi(crate::reml_unbox_string(code)),
                "profile.gui.closed"
            );
            assert!(crate::reml_field_access(value, c"5".as_ptr()).is_null());
            crate::dec_ref(closed);
        }
    }

    #[test]
    fn close_from_another_thread_ends_children_and_owner_releases_the_queues() {
        let mut application = application(options()).unwrap();
        let window = conformance_window(&application).unwrap();
        let stream = events(&application).unwrap();
        dispatch(&mut application, GuiEvent::Wake).unwrap();
        let owner = abi_value(GuiAbiValue::Application(application)) as usize;
        std::thread::spawn(move || {
            let result = close_v1(owner as *mut c_void);
            unsafe {
                assert!(crate::reml_is_ctor_tag(result, 1));
                let error = crate::reml_adt_payload(result);
                let kind = crate::reml_field_access(error, c"kind".as_ptr());
                assert!(crate::reml_is_ctor_tag(
                    kind,
                    GuiErrorKind::WrongThread as i32
                ));
                crate::dec_ref(result);
            }
        })
        .join()
        .unwrap();
        assert!(!value_release_v1(owner as *mut c_void));
        assert_eq!(
            window.application.with_queues(|queues| queues.events.len()),
            Some(1)
        );
        assert_eq!(
            accessibility(&window).unwrap_err().kind,
            GuiErrorKind::Closed
        );
        assert_eq!(conformance_next_event(&stream), None);
        assert_eq!(
            window.application.with_queues(|queues| queues.events.len()),
            None
        );
    }

    #[test]
    fn leaving_the_owner_thread_ends_children_and_drains_the_queues() {
        let (application, window) = std::thread::spawn(|| {
            let application = application(options()).unwrap();
            let window = conformance_window(&application).unwrap();
            (application, window)
        })
        .join()
        .unwrap();
        assert_eq!(
            application.0.with_queues(|queues| queues.events.len()),
            None
        );
        assert_eq!(
            accessibility(&window).unwrap_err().kind,
            GuiErrorKind::Closed
        );
    }

    #[test]
    fn opaque_gui_abi_owner_is_released_once() {
        let baseline = LIVE_VALUES.load(Ordering::Relaxed);
        let owner = abi_value(GuiAbiValue::Application(application(options()).unwrap()));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline + 1);
        assert!(value_release_v1(owner));
        assert!(!value_release_v1(owner));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
    }
}
