//! 描画・入力と同じ部品を AccessKit に公開する。操作は UI スレッドで受け取る。
use super::*;
use crate::profile_gui::{
    check_thread,
    frame::Rect,
    ui::{Action, Ui},
    with_native, MAX_EVENT_QUEUE,
};
use std::{cell::RefCell, collections::VecDeque};

#[repr(C)]
struct Node {
    id: u64,
    parent: u64,
    name: *const c_char,
    role: i32,
    bounds: Rect,
    state: u32,
    actions: u32,
}
extern "C" {
    fn ab_create(handler: unsafe extern "C" fn(Raw, u64, i32) -> bool, data: Raw) -> Raw;
    fn ab_destroy(bridge: Raw) -> i32;
    fn ab_replace(bridge: Raw, nodes: *const Node, n: usize, root: u64, focus: u64) -> i32;
    #[cfg(windows)]
    fn ab_win32_attach(bridge: Raw, hwnd: Raw) -> Raw;
    #[cfg(windows)]
    fn ab_win32_detach(adapter: Raw) -> i32;
    #[cfg(target_os = "macos")]
    fn ab_macos_attach(bridge: Raw, view: Raw, focused: bool) -> Raw;
    #[cfg(target_os = "macos")]
    fn ab_macos_detach(adapter: Raw) -> i32;
    #[cfg(target_os = "macos")]
    pub(super) fn ab_macos_focus(adapter: Raw, focused: bool);
    #[cfg(target_os = "macos")]
    fn wh_macos_input_view(input: Raw) -> Raw;
}
#[cfg(target_os = "linux")]
#[repr(C)]
struct Watch {
    fd: i32,
    readable: bool,
}

#[cfg(target_os = "linux")]
extern "C" {
    fn ab_linux_attach(bridge: Raw, focused: bool) -> Raw;
    fn ab_linux_detach(adapter: Raw) -> i32;
    pub(super) fn ab_linux_set_focus(adapter: Raw, focused: bool) -> i32;
    fn ab_linux_event_fd(adapter: Raw) -> i32;
    fn ab_linux_dispatch(adapter: Raw) -> i32;
    fn wh_wayland_dispatch_watching(timeout: i32, extra: *mut Watch, count: usize) -> i32;
}

fn error() -> GuiError {
    GuiError::new(
        GuiErrorKind::ProviderFailure,
        "profile.gui.accessibility_publish",
        "部品を支援技術へ公開できません。",
    )
}
struct Delivery {
    sink: Rc<Sink>,
    queue: RefCell<VecDeque<(u64, i32)>>,
}
unsafe extern "C" fn deliver(data: Raw, id: u64, action: i32) -> bool {
    // SAFETY: メインスレッドで登録から切断まで Delivery は生存する。
    let delivery = unsafe { &*data.cast::<Delivery>() };
    let Ok(mut queue) = delivery.queue.try_borrow_mut() else {
        return false;
    };
    if !matches!(action, 1 | 2) || queue.len() >= MAX_EVENT_QUEUE {
        return false;
    }
    queue.push_back((id, action));
    drop(queue);
    delivery.sink.send(Input::Redraw);
    true
}

pub(super) struct Publication {
    bridge: Raw,
    adapter: Raw,
    delivery: Rc<Delivery>,
    identity: Option<Rc<Cell<u64>>>,
    // 部品 ID から公開 ID と前回の有効状態を引く。
    ids: BTreeMap<u64, (u64, bool)>,
    last: u64,
}
impl Drop for Publication {
    fn drop(&mut self) {
        // SAFETY: 窓と入力を外すより前に、遅延操作の届け先も無効にする。
        #[cfg(not(windows))]
        self.delivery.sink.adapter.set(ptr::null_mut());
        unsafe {
            if !self.adapter.is_null() {
                #[cfg(target_os = "macos")]
                ab_macos_detach(self.adapter);
                #[cfg(windows)]
                ab_win32_detach(self.adapter);
                #[cfg(target_os = "linux")]
                ab_linux_detach(self.adapter);
            }
            if ab_destroy(self.bridge) != 0 {
                let _ = Rc::into_raw(self.delivery.clone());
            }
        }
    }
}
impl Publication {
    fn new(sink: Rc<Sink>) -> Result<Self, GuiError> {
        let delivery = Rc::new(Delivery {
            sink,
            queue: RefCell::new(VecDeque::new()),
        });
        let bridge = unsafe { ab_create(deliver, Rc::as_ptr(&delivery).cast_mut().cast()) };
        if bridge.is_null() {
            return Err(error());
        }
        Ok(Self {
            bridge,
            adapter: ptr::null_mut(),
            delivery,
            identity: None,
            ids: BTreeMap::new(),
            last: 1,
        })
    }

    fn replace<M>(
        &mut self,
        #[cfg(not(target_os = "linux"))] target: Raw,
        name: &str,
        ui: &Ui<M>,
        #[cfg(target_os = "macos")] focused: bool,
    ) -> Result<(), GuiError> {
        let same = self
            .identity
            .as_ref()
            .is_some_and(|id| Rc::ptr_eq(id, &ui.activated));
        let mut names = vec![CString::new(name).map_err(|_| error())?];
        let mut nodes = vec![Node {
            id: 1,
            parent: 0,
            name: names[0].as_ptr(),
            role: 0,
            bounds: Rect {
                x: 0.,
                y: 0.,
                width: ui.size.width as f64,
                height: ui.size.height as f64,
            },
            state: 0,
            actions: 0,
        }];
        let mut ids = BTreeMap::new();
        let mut focus = 1;
        for item in ui.components() {
            // 一度外した AX ID は再利用しない。スクロールで再表示された部品も同様。
            // AT-SPI 側は操作インターフェイスの有無を公開 ID ごとに保持する。
            // 無効化・再有効化でボタンの操作が増減するときは、新しい要素として伝える。
            let id = match self.ids.get(&item.id).filter(|_| same) {
                Some(&(id, enabled))
                    if !cfg!(target_os = "linux")
                        || !(item.actionable || item.text_input)
                        || enabled == item.enabled =>
                {
                    id
                }
                _ => {
                    self.last = self.last.checked_add(1).ok_or_else(error)?;
                    self.last
                }
            };
            ids.insert(item.id, (id, item.enabled));
            if item.focused {
                focus = id
            }
            let r = item.clip;
            let label = CString::new(item.label).map_err(|_| error())?;
            nodes.push(Node {
                id,
                parent: 1,
                name: label.as_ptr(),
                role: i32::from(item.actionable),
                bounds: Rect {
                    x: r.x as f64,
                    y: r.y as f64,
                    width: r.width as f64,
                    height: r.height as f64,
                },
                state: u32::from(!item.enabled),
                actions: if item.actionable {
                    1 | 2
                } else if item.text_input {
                    2
                } else {
                    0
                },
            });
            names.push(label);
        }
        // SAFETY: ab_replace はノードと名前を復帰前に複製する。
        if unsafe { ab_replace(self.bridge, nodes.as_ptr(), nodes.len(), 1, focus) } != 0 {
            return Err(error());
        }
        self.identity = Some(ui.activated.clone());
        self.ids = ids;
        if self.adapter.is_null() {
            // SAFETY: この窓で所有するビューまたは HWND。Win32 はフォーカスを自ら監視する。
            self.adapter = unsafe {
                #[cfg(target_os = "macos")]
                {
                    ab_macos_attach(self.bridge, wh_macos_input_view(target), focused)
                }
                #[cfg(windows)]
                {
                    ab_win32_attach(self.bridge, wh_win32_window(target))
                }
                #[cfg(target_os = "linux")]
                {
                    ab_linux_attach(self.bridge, self.delivery.sink.focused.get())
                }
            };
            if self.adapter.is_null() {
                return Err(error());
            }
            #[cfg(not(windows))]
            self.delivery.sink.adapter.set(self.adapter);
        }
        Ok(())
    }
    fn next<M>(&self, ui: &Ui<M>) -> Option<Action> {
        if !self
            .identity
            .as_ref()
            .is_some_and(|id| Rc::ptr_eq(id, &ui.activated))
        {
            return None;
        }
        while let Some((target, op)) = self.delivery.queue.borrow_mut().pop_front() {
            if let Some(item) = ui.components().find(|item| {
                (item.actionable || (item.text_input && op == 2))
                    && item.enabled
                    && self.ids.get(&item.id).map(|entry| entry.0) == Some(target)
            }) {
                return Some(if op == 1 {
                    Action::Activate(item.id)
                } else {
                    Action::Focus(item.id)
                });
            }
        }
        None
    }
}

impl Application {
    #[cfg(target_os = "linux")]
    pub(in crate::profile_gui::wayland) fn dispatch_accessible(
        &self,
        ms: i32,
    ) -> Result<(), GuiError> {
        // SAFETY: C の通知中は窓を破棄せず、各アダプターが所有する fd を借用する。
        // 両方の走査で窓の順序は不変。閉鎖通知を反映するのはこの関数の復帰後。
        let adapters = || {
            self.windows
                .values()
                .filter_map(|w| w.publication.as_ref())
                .map(|p| p.adapter)
                .filter(|p| !p.is_null())
        };
        let mut watches: Vec<_> = adapters()
            .map(|adapter| Watch {
                fd: unsafe { ab_linux_event_fd(adapter) },
                readable: false,
            })
            .collect();
        check(unsafe { wh_wayland_dispatch_watching(ms, watches.as_mut_ptr(), watches.len()) })?;
        for (adapter, watch) in adapters().zip(watches) {
            if watch.readable && unsafe { ab_linux_dispatch(adapter) } != 0 {
                return Err(error());
            }
        }
        Ok(())
    }

    pub(in crate::profile_gui) fn control_action(
        &mut self,
        key: WindowKey,
        ui: &Ui<u64>,
    ) -> Option<Action> {
        self.find(key).ok()?.publication.as_ref()?.next(ui)
    }
}

impl crate::profile_gui::Window {
    pub fn publish<M>(&self, name: &str, ui: &Ui<M>) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            let window = native.find(self.key())?;
            if window.publication.is_none() {
                window.publication = Some(Publication::new(window.sink.clone())?)
            }
            window.publication.as_mut().unwrap().replace(
                #[cfg(target_os = "macos")]
                window.input,
                #[cfg(windows)]
                window.raw,
                name,
                ui,
                #[cfg(target_os = "macos")]
                window.native.isKeyWindow(),
            )
        })
    }
    /// Redraw で起床したら空になるまで取り出し、他の入力と同じ Ui::input に渡す。
    pub fn accessibility_action<M>(&self, ui: &Ui<M>) -> Result<Option<Action>, GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            Ok(native
                .find(self.key())?
                .publication
                .as_ref()
                .and_then(|p| p.next(ui)))
        })
    }
}
