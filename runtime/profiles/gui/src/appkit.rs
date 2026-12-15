//! macOSのGUIセッションに固定されたAppKit資源。

#[cfg(reml_gui_canvas)]
#[path = "window_host.rs"]
mod host;
mod notifications;
#[cfg(reml_gui_canvas)]
use host::Window;

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
#[cfg(not(reml_gui_canvas))]
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

#[cfg(not(reml_gui_canvas))]
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
#[cfg(not(reml_gui_canvas))]
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{msg_send, sel, MainThreadMarker};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSApplicationActivationPolicy, NSEventMask, NSPasteboard,
    NSWindow,
};
use objc2_core_foundation::{CFBoolean, CFString, CFType, CGPoint};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSString};
#[cfg(not(reml_gui_canvas))]
use {
    super::enqueue_event,
    objc2_app_kit::{
        NSBackingStoreType, NSWindowDidUpdateNotification, NSWindowStyleMask,
        NSWindowWillCloseNotification,
    },
    objc2_core_foundation::{CGRect, CGSize},
    objc2_foundation::{NSNotification, NSNotificationCenter},
};

use super::{
    closed_window, wrong_thread, AccessibilityTree, ApplicationState, GuiError, GuiErrorKind,
    GuiEvent, WindowLease, WindowOptions, MAX_EVENT_QUEUE,
};
pub(super) use notifications::notify;

const MAX_ACCESSIBILITY_NODES: usize = 4096;
const MAX_ACCESSIBILITY_TEXT_BYTES: usize = 1_048_576;

thread_local! {
    static LAUNCHED: Cell<bool> = const { Cell::new(false) };
    static WAITING_FOR_EVENT: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Application {
    app: Retained<NSApplication>,
    #[cfg(reml_gui_canvas)]
    host: host::Context,
    #[cfg(reml_gui_canvas)]
    pub(super) surfaces: host::Surfaces,
    #[cfg(not(reml_gui_canvas))]
    marker: MainThreadMarker,
    previous_policy: NSApplicationActivationPolicy,
    windows: BTreeMap<u64, Window>,
    pasteboard: Option<Retained<NSPasteboard>>,
}

impl Application {
    pub(super) fn open(background: bool) -> Result<Self, GuiError> {
        let marker = MainThreadMarker::new().ok_or_else(wrong_thread)?;
        require_session()?;
        let app = NSApplication::sharedApplication(marker);
        #[cfg(reml_gui_canvas)]
        let host = host::Context::open()?;
        let previous_policy = app.activationPolicy();
        let policy = if background {
            NSApplicationActivationPolicy::Accessory
        } else {
            NSApplicationActivationPolicy::Regular
        };
        if previous_policy != policy && !app.setActivationPolicy(policy) {
            return Err(GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.activation_unavailable",
                "AppKitでアプリケーションの起動方式を設定できません。",
            ));
        }
        LAUNCHED.with(|launched| {
            if !launched.replace(true) && !app.isRunning() {
                app.finishLaunching();
            }
        });
        Ok(Self {
            app,
            #[cfg(reml_gui_canvas)]
            host,
            #[cfg(reml_gui_canvas)]
            surfaces: host::Surfaces::default(),
            #[cfg(not(reml_gui_canvas))]
            marker,
            previous_policy,
            windows: BTreeMap::new(),
            pasteboard: None,
        })
    }

    pub(super) fn clipboard(&mut self) -> Result<(), GuiError> {
        require_session()?;
        self.pasteboard
            .get_or_insert_with(NSPasteboard::generalPasteboard);
        Ok(())
    }

    #[cfg(not(reml_gui_canvas))]
    pub(super) fn window(
        &mut self,
        id: u64,
        options: &WindowOptions,
        state: &Arc<ApplicationState>,
        lease: Weak<WindowLease>,
    ) -> Result<(), GuiError> {
        require_session()?;
        let bounds = CGRect::new(
            CGPoint::ZERO,
            CGSize::new(options.width as f64, options.height as f64),
        );
        let style =
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable;
        // AppKitのメインスレッドで生成し、closeによる暗黙のreleaseを無効にする。
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                self.marker.alloc(),
                bounds,
                style,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str(&options.title));
        window.center();
        let window = Window::new(window, state, lease);
        if options.visible {
            enqueue_event(state, GuiEvent::RedrawRequested)?;
            window.native.orderFront(None);
        }
        window.native.displayIfNeeded();
        self.windows.insert(id, window);
        Ok(())
    }

    pub(super) fn step(&mut self, timeout: Option<std::time::Duration>) {
        let until = match timeout {
            Some(d) if d.is_zero() => NSDate::distantPast(),
            Some(d) => NSDate::dateWithTimeIntervalSinceNow(d.as_secs_f64()),
            None => NSDate::distantFuture(),
        };
        // nextEvent の内側でメインキューやフォーカスの通知だけが届くことがある。
        WAITING_FOR_EVENT.set(timeout != Some(std::time::Duration::ZERO));
        let event = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&until),
            unsafe { NSDefaultRunLoopMode },
            true,
        );
        WAITING_FOR_EVENT.set(false);
        if let Some(event) = event {
            self.app.sendEvent(&event);
        }
        self.release_unused_windows();
    }

    pub(super) fn pump_events(&mut self) {
        let past = NSDate::distantPast();
        let mode = unsafe { NSDefaultRunLoopMode };
        for _ in 0..MAX_EVENT_QUEUE {
            let Some(event) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&past),
                mode,
                true,
            ) else {
                break;
            };
            self.app.sendEvent(&event);
        }
        self.release_unused_windows();
    }

    pub(super) fn release_unused_windows(&mut self) {
        autoreleasepool(|_| {
            self.windows.retain(|_, window| {
                let keep =
                    window.lease.strong_count() != 0 && !window.closed.load(Ordering::Acquire);
                #[cfg(reml_gui_canvas)]
                if !keep {
                    self.surfaces.remove(window.sink.key);
                }
                keep
            });
        });
    }

    pub(super) fn dispatch(&mut self, event: GuiEvent) {
        if event == GuiEvent::RedrawRequested {
            for window in self.windows.values() {
                if let Some(view) = window.native.contentView() {
                    view.setNeedsDisplay(true);
                }
                window.native.displayIfNeeded();
            }
        }
        self.pump_events();
    }

    pub(super) fn accessibility(&self, id: u64) -> Result<AccessibilityTree, GuiError> {
        let window = self
            .windows
            .get(&id)
            .filter(|window| !window.closed.load(Ordering::Acquire))
            .ok_or_else(closed_window)?;
        require_session()?;
        let role = window.native.accessibilityRole().ok_or_else(|| {
            GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.accessibility_unavailable",
                "AppKitからウィンドウのアクセシビリティ情報を取得できません。",
            )
        })?;
        // NSWindowもNSArrayの子要素も、同じObjective-Cの所有参照として保持する。
        let root =
            unsafe { Retained::cast_unchecked::<AnyObject>(Retained::clone(&window.native)) };
        let mut pending = vec![root];
        let mut visited = HashSet::new();
        let mut text = String::new();
        while let Some(element) = pending.pop() {
            if !visited.insert(Retained::as_ptr(&element)) {
                continue;
            }
            if visited.len() > MAX_ACCESSIBILITY_NODES {
                return Err(accessibility_limit());
            }
            append_accessibility_text(&element, &mut text)?;
            // AppKitのアクセシビリティ子要素はNSArrayとして返る。セレクターの存在を
            // 検査してから呼び出し、現在のプロセスが所有するツリーだけを辿る。
            let children: Option<Retained<NSArray<AnyObject>>> = unsafe {
                if element.class().responds_to(sel!(accessibilityChildren)) {
                    msg_send![&*element, accessibilityChildren]
                } else {
                    None
                }
            };
            if let Some(children) = children {
                if children.len() > MAX_ACCESSIBILITY_NODES - pending.len() {
                    return Err(accessibility_limit());
                }
                pending.extend(children.to_vec().into_iter().rev());
            }
        }
        Ok(AccessibilityTree {
            root_role: role.to_string(),
            node_count: visited.len(),
            generation: window.generation.load(Ordering::Acquire),
            text,
        })
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            #[cfg(reml_gui_canvas)]
            drop(std::mem::take(&mut self.surfaces));
            self.windows.clear();
            self.pasteboard.take();
            if self.app.activationPolicy() != self.previous_policy {
                self.app.setActivationPolicy(self.previous_policy);
            }
        });
    }
}

#[cfg(not(reml_gui_canvas))]
struct Window {
    native: Retained<NSWindow>,
    center: Retained<NSNotificationCenter>,
    observers: [Retained<ProtocolObject<dyn NSObjectProtocol>>; 2],
    closed: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    lease: Weak<WindowLease>,
}

#[cfg(not(reml_gui_canvas))]
impl Window {
    fn new(
        native: Retained<NSWindow>,
        state: &Arc<ApplicationState>,
        lease: Weak<WindowLease>,
    ) -> Self {
        let center = NSNotificationCenter::defaultCenter();
        let closed = Arc::new(AtomicBool::new(false));
        let generation = Arc::new(AtomicU64::new(1));
        let observe = |name, event| {
            let closed = Arc::clone(&closed);
            let generation = Arc::clone(&generation);
            let state = Arc::downgrade(state);
            let callback = RcBlock::new(move |_: NonNull<NSNotification>| {
                if event == GuiEvent::CloseRequested {
                    closed.store(true, Ordering::Release);
                }
                generation.fetch_add(1, Ordering::Release);
                if let Some(state) = state.upgrade() {
                    if !state.closed.load(Ordering::Acquire) {
                        let _ = enqueue_event(&state, event);
                    }
                }
            });
            // objectを生成したNSWindowに限定し、Share可能なRust状態だけをblockに渡す。
            unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    Some(native.as_ref()),
                    None,
                    &callback,
                )
            }
        };
        let observers = [
            observe(
                unsafe { NSWindowWillCloseNotification },
                GuiEvent::CloseRequested,
            ),
            observe(
                unsafe { NSWindowDidUpdateNotification },
                GuiEvent::RedrawRequested,
            ),
        ];
        Self {
            native,
            center,
            observers,
            closed,
            generation,
            lease,
        }
    }
}

#[cfg(not(reml_gui_canvas))]
impl Drop for Window {
    fn drop(&mut self) {
        for observer in &self.observers {
            // 生成時に同じNSNotificationCenterへ登録したobserverを一度だけ取り除く。
            unsafe { self.center.removeObserver(observer.as_ref()) };
        }
        if !self.closed.load(Ordering::Acquire) {
            self.native.close();
        }
    }
}

// 同じ待機中に何件届いても、待機を解除するイベントは1つで足りる。
pub(super) fn wake_if_waiting() {
    if WAITING_FOR_EVENT.replace(false) {
        wake();
    }
}

// メインキューで空のイベントを送り AppKit の待機を終える。
pub(super) fn wake() {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use std::ffi::c_void;
    extern "C" {
        static _dispatch_main_q: u8;
        fn dispatch_async_f(
            queue: *const u8,
            context: *mut c_void,
            work: extern "C" fn(*mut c_void),
        );
    }
    extern "C" fn post(_: *mut c_void) {
        let Some(marker) = MainThreadMarker::new() else {
            return;
        };
        autoreleasepool(|_| {
            if let Some(event)=NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::ApplicationDefined,CGPoint::ZERO,NSEventModifierFlags::empty(),0.,0,None,0,0,0){
                NSApplication::sharedApplication(marker).postEvent_atStart(&event,true);
            }
        });
    }
    // SAFETY: libdispatch の静的メインキュー。借用データは渡さない。
    unsafe {
        dispatch_async_f(
            std::ptr::addr_of!(_dispatch_main_q),
            std::ptr::null_mut(),
            post,
        )
    }
}

fn require_session() -> Result<(), GuiError> {
    let logged_in = CGSessionCopyCurrentDictionary().is_some_and(|session| {
        let key = CFString::from_str("kCGSessionLoginDoneKey");
        // SDKのセッション辞書にはCFStringキーとCF型の値が入る。
        let session = unsafe {
            objc2_core_foundation::CFRetained::cast_unchecked::<
                objc2_core_foundation::CFDictionary<CFString, CFType>,
            >(session)
        };
        session
            .get(&key)
            .and_then(|value| value.downcast_ref::<CFBoolean>().map(CFBoolean::value))
            .unwrap_or(false)
    });
    if !logged_in {
        return Err(GuiError::new(
            GuiErrorKind::Unavailable,
            "profile.gui.session_unavailable",
            "利用可能なmacOSのGUIセッションがありません。",
        ));
    }
    Ok(())
}

fn accessibility_limit() -> GuiError {
    GuiError::new(
        GuiErrorKind::LimitExceeded,
        "profile.gui.accessibility_limit",
        "アクセシビリティスナップショットの上限を超えています。",
    )
}

fn append_accessibility_text(element: &AnyObject, output: &mut String) -> Result<(), GuiError> {
    let label: Option<Retained<NSString>> = unsafe {
        if element.class().responds_to(sel!(accessibilityLabel)) {
            msg_send![element, accessibilityLabel]
        } else {
            None
        }
    };
    let label: Option<Retained<NSString>> =
        label.filter(|label| !label.is_empty()).or_else(|| unsafe {
            if element.class().responds_to(sel!(accessibilityTitle)) {
                msg_send![element, accessibilityTitle]
            } else {
                None
            }
        });
    if let Some(label) = label {
        if label.len() > MAX_ACCESSIBILITY_TEXT_BYTES - output.len() {
            return Err(accessibility_limit());
        }
        let label = label.to_string();
        let separator = usize::from(!output.is_empty() && !label.is_empty());
        if label.len() + separator > MAX_ACCESSIBILITY_TEXT_BYTES - output.len() {
            return Err(accessibility_limit());
        }
        if separator != 0 {
            output.push('\n');
        }
        output.push_str(&label);
    }
    Ok(())
}
