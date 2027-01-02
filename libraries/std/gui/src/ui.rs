//! 部品の配置を一度決め、表示・操作・支援技術で共有する。
mod interaction;
mod native;
use interaction::Interaction;

use native::*;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    ffi::{c_void, CString},
    ptr,
    rc::Rc,
};

#[derive(Default, Debug, Copy, Clone, PartialEq)]
#[repr(C)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}
#[derive(Default, Debug, Copy, Clone, PartialEq)]
#[repr(C)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
#[derive(Default, Debug, Copy, Clone, PartialEq)]
#[repr(i32)]
pub enum Direction {
    #[default]
    Leaf,
    Row,
    Column,
    Stack,
}

#[derive(Debug)]
pub struct View<M> {
    pub content: Content<M>,
    pub preferred: Size,
    pub minimum: Size,
    pub padding: f32,
    pub gap: f32,
    pub grow: f32,
    pub scroll: Option<f32>,
    pub scroll_key: Option<u64>,
    pub text_input: bool,
}

#[derive(Debug)]
pub enum Content<M> {
    Spacer,
    Group(Direction, Vec<View<M>>),
    Item {
        key: u64,
        label: String,
        enabled: bool,
        on_press: Option<M>,
    },
}

impl<M> View<M> {
    pub fn spacer(preferred: Size, grow: f32) -> Self {
        Self {
            content: Content::Spacer,
            preferred,
            minimum: Size::default(),
            padding: 0.,
            gap: 0.,
            grow,
            scroll: None,
            scroll_key: None,
            text_input: false,
        }
    }

    pub fn item(key: u64, label: impl Into<String>, on_press: Option<M>, preferred: Size) -> Self {
        Self {
            content: Content::Item {
                key,
                label: label.into(),
                enabled: true,
                on_press,
            },
            preferred,
            minimum: Size::default(),
            padding: 0.,
            gap: 0.,
            grow: 0.,
            scroll: None,
            scroll_key: None,
            text_input: false,
        }
    }

    pub fn group(direction: Direction, children: Vec<Self>) -> Self {
        Self {
            content: Content::Group(direction, children),
            preferred: Size::default(),
            minimum: Size::default(),
            padding: 0.,
            gap: 0.,
            grow: 0.,
            scroll: None,
            scroll_key: None,
            text_input: false,
        }
    }

    // 各階層の配列は C の配置処理が終わるまで移動も解放もしない。
    fn prepare(
        &self,
        depth: usize,
        storage: &mut Vec<Vec<Layout>>,
        keys: &mut BTreeSet<u64>,
    ) -> Result<Layout, Error> {
        if depth > 128 {
            return Err(Error::InvalidLayout);
        }
        if let Some(key) = self.scroll_key {
            if !keys.insert(key) {
                return Err(Error::DuplicateKey(key));
            }
        }
        let mut node = Layout {
            preferred: self.preferred,
            minimum: self.minimum,
            padding: self.padding,
            gap: self.gap,
            grow: self.grow,
            scroll: self.scroll.is_some(),
            offset: self.scroll.unwrap_or_default(),
            ..Layout::default()
        };
        match &self.content {
            Content::Spacer => {}
            Content::Group(direction, children) => {
                if *direction == Direction::Leaf {
                    return Err(Error::InvalidLayout);
                }
                let mut nodes = children
                    .iter()
                    .map(|c| c.prepare(depth + 1, storage, keys))
                    .collect::<Result<Vec<_>, _>>()?;
                node.direction = *direction;
                node.children = nodes.as_mut_ptr();
                node.count = nodes.len();
                storage.push(nodes);
            }
            Content::Item { key, label, .. } => {
                if !keys.insert(*key) {
                    return Err(Error::DuplicateKey(*key));
                }
                if label.contains('\0') {
                    return Err(Error::InvalidLabel);
                }
            }
        }
        Ok(node)
    }

    fn place(self, layout: &Layout, items: &mut Vec<Item<M>>, next: &mut Interaction) {
        if let Some(key) = self.scroll_key {
            next.place_scroll(key, layout);
        }
        match self.content {
            Content::Spacer => {}
            Content::Group(_, children) => {
                // SAFETY: prepare が用意した同じ長さの配列。C は木の構成を変えない。
                for (i, child) in children.into_iter().enumerate() {
                    child.place(unsafe { &*layout.children.add(i) }, items, next);
                }
            }
            Content::Item {
                key,
                label,
                enabled,
                on_press,
            } => items.push(Item {
                key,
                label,
                enabled,
                on_press,
                text_input: self.text_input,
                bounds: layout.bounds,
                clip: layout.clip,
            }),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Error {
    DuplicateKey(u64),
    InvalidLayout,
    InvalidLabel,
    Allocation,
}

struct Item<M> {
    text_input: bool,
    key: u64,
    label: String,
    enabled: bool,
    on_press: Option<M>,
    bounds: Rect,
    clip: Rect,
}
struct Mounted<M> {
    id: u64,
    item: Item<M>,
}

/// 描画・支援技術用の同じスナップショット。画面外の項目は列挙されない。
#[derive(Debug)]
pub struct Component<'a> {
    pub id: u64,
    pub key: u64,
    pub label: &'a str,
    pub bounds: Rect,
    pub clip: Rect,
    pub actionable: bool,
    pub text_input: bool,
    pub enabled: bool,
    pub focused: bool,
    pub pressed: bool,
    pub hovered: bool,
}

#[derive(Debug, Copy, Clone)]
#[repr(i32)]
pub enum Key {
    Tab,
    BackTab,
    Space,
    Enter,
    Escape,
    Left,
    Right,
    Up,
    Down,
}
#[derive(Debug, Copy, Clone)]
#[repr(i32)]
pub enum Pointer {
    Move,
    Down,
    Up,
    Leave,
}
pub enum Action {
    Pointer(Pointer, f32, f32),
    Key { key: Key, down: bool, repeat: bool },
    Activate(u64),
    Focus(u64),
    Cancel,
}

#[derive(Debug)]
pub struct Response<M> {
    pub handled: bool,
    activation: Option<(u64, M)>,
}
impl<M> Response<M> {
    pub fn message(self) -> Option<M> {
        self.activation.map(|(_, m)| m)
    }
    pub fn pressed(&mut self, key: u64) -> bool {
        if !self.activation.as_ref().is_some_and(|(k, _)| *k == key) {
            return false;
        }
        self.activation.take();
        true
    }
}

pub struct Ui<M> {
    context: Context,
    pub(super) activated: Rc<Cell<u64>>,
    pub(super) size: Size,
    live: BTreeMap<u64, Mounted<M>>,
    order: Vec<u64>,
    pub(super) interaction: Interaction,
}

unsafe extern "C" fn activate(_: Context, id: u64, kind: i32, data: *mut c_void) -> bool {
    if kind != 0 {
        return false;
    }
    // SAFETY: 登録から uic_destroy の復帰まで Ui が Cell を保持する。
    unsafe { &*data.cast::<Cell<u64>>() }.set(id);
    true
}
static BUTTON: Behavior = Behavior {
    action: activate,
    dispose: None,
};

impl<M> Drop for Ui<M> {
    fn drop(&mut self) {
        unsafe { uic_destroy(self.context) }
    }
}

impl<M> Ui<M> {
    pub fn new() -> Result<Self, Error> {
        let context = unsafe { uic_create(0., 0.) };
        if context.is_null() {
            return Err(Error::Allocation);
        }
        Ok(Self {
            context,
            activated: Rc::new(Cell::new(0)),
            size: Size::default(),
            live: BTreeMap::new(),
            order: Vec::new(),
            interaction: Interaction::default(),
        })
    }

    pub fn rebuild(&mut self, size: Size, mut view: View<M>) -> Result<(), Error> {
        let mut next = Interaction::default();
        self.interaction.prepare(&mut view, &mut next)?;
        let mut storage = Vec::new();
        let mut keys = BTreeSet::new();
        let mut layout = view.prepare(1, &mut storage, &mut keys)?;
        let viewport = Rect {
            x: 0.,
            y: 0.,
            width: size.width,
            height: size.height,
        };
        if !unsafe { uic_layout(&mut layout, viewport) } {
            return Err(Error::InvalidLayout);
        }
        let mut items = Vec::with_capacity(keys.len());
        view.place(&layout, &mut items, &mut next);
        let ui = self.context;
        // SAFETY: 単一スレッドで所有する有効なコンテキスト。ラベルは C が複製する。
        unsafe {
            uic_resize(ui, size.width, size.height);
            self.size = size;
            self.live.retain(|k, old| {
                if keys.contains(k) {
                    return true;
                }
                uic_remove(ui, old.id);
                false
            });
            self.order.clear();
            for item in items {
                let key = item.key;
                let label = CString::new(item.label.as_str()).map_err(|_| Error::InvalidLabel)?;
                let button = item.on_press.is_some();
                let existing = self.live.get(&key).filter(|m| {
                    m.item.on_press.is_some() == button && m.item.text_input == item.text_input
                });
                let id = if let Some(old) = existing {
                    if old.item.label != item.label && !uic_set_label(ui, old.id, label.as_ptr()) {
                        return Err(Error::Allocation);
                    }
                    uic_set_bounds(ui, old.id, item.clip);
                    uic_move_before(ui, old.id, 0);
                    old.id
                } else {
                    let id = uic_add(
                        ui,
                        Node {
                            parent: 0,
                            bounds: item.clip,
                            label: label.as_ptr(),
                            clip_children: false,
                            behavior: if button || item.text_input {
                                &BUTTON
                            } else {
                                ptr::null()
                            },
                            data: Rc::as_ptr(&self.activated).cast_mut().cast(),
                        },
                    );
                    if id == 0 {
                        return Err(Error::Allocation);
                    }
                    if let Some(old) = self.live.get(&key) {
                        uic_remove(ui, old.id)
                    }
                    id
                };
                uic_set_enabled(ui, id, item.enabled);
                self.order.push(key);
                self.live.insert(key, Mounted { id, item });
            }
        }
        self.interaction = next;
        Ok(())
    }

    /// 配置結果を入力と同じ順に描く。部分表示でも原点は変えずクリップだけを適用する。
    pub fn paint(
        &self,
        canvas: &mut super::frame::Canvas<'_>,
        mut draw: impl FnMut(
            &mut super::frame::Canvas<'_>,
            Component<'_>,
        ) -> Result<(), super::frame::FrameError>,
    ) -> Result<(), super::frame::FrameError> {
        for item in self.components() {
            let r = item.clip;
            canvas.save();
            canvas.clip(r.x, r.y, r.width, r.height);
            let result = draw(canvas, item);
            canvas.restore();
            result?;
        }
        Ok(())
    }

    pub fn components(&self) -> impl Iterator<Item = Component<'_>> {
        self.order.iter().filter_map(|key| {
            let Mounted { id, item } = self.live.get(key)?;
            let mut state = Entry::default();
            if !unsafe { uic_inspect(self.context, *id, &mut state) } {
                return None;
            }
            Some(Component {
                id: *id,
                key: *key,
                label: &item.label,
                bounds: item.bounds,
                clip: item.clip,
                actionable: item.on_press.is_some(),
                text_input: item.text_input,
                enabled: state.enabled,
                focused: state.focused,
                pressed: state.pressed,
                hovered: state.hovered,
            })
        })
    }
}

impl<M: Clone> Ui<M> {
    /// コールバックが返った後に一つの入力に対応する一つの結果を所有値で返す。
    pub fn input(&mut self, event: Action) -> Response<M> {
        let ui = self.context;
        // SAFETY: 操作中に呼ばれるのは activate のみ。木の再構築は復帰後に行う。
        let handled = unsafe {
            match event {
                Action::Pointer(phase, x, y) => uic_pointer(ui, phase as i32, x, y),
                Action::Key { key, down, repeat } => uic_key(ui, key as i32, down, repeat),
                Action::Focus(id) => uic_set_focus(ui, id),
                Action::Activate(id) => uic_activate(ui, id),
                Action::Cancel => {
                    uic_cancel_input(ui);
                    false
                }
            }
        };
        let id = self.activated.replace(0);
        let activation = if id == 0 {
            None
        } else {
            self.live
                .values()
                .find(|m| m.id == id)
                .and_then(|m| Some((m.item.key, m.item.on_press.clone()?)))
        };
        Response {
            handled,
            activation,
        }
    }
}

#[cfg(test)]
mod tests;
