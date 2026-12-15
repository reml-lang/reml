//! libuicomponents の公開ヘッダーに対応する配置と入力の境界。
use super::{Direction, Rect, Size};
use std::ffi::{c_char, c_void};

pub type Context = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layout {
    pub direction: Direction,
    pub children: *mut Self,
    pub count: usize,
    pub preferred: Size,
    pub minimum: Size,
    pub padding: f32,
    pub gap: f32,
    pub grow: f32,
    pub scroll: bool,
    pub offset: f32,
    pub measured: Size,
    pub bounds: Rect,
    pub clip: Rect,
    pub scroll_limit: f32,
}

#[repr(C)]
pub struct Node {
    pub parent: u64,
    pub bounds: Rect,
    pub label: *const c_char,
    pub clip_children: bool,
    pub behavior: *const Behavior,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct Behavior {
    pub action: unsafe extern "C" fn(Context, u64, i32, *mut c_void) -> bool,
    pub dispose: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[repr(C)]
pub struct Entry {
    pub id: u64,
    pub parent: u64,
    pub bounds: Rect,
    pub clip: Rect,
    pub label: *const c_char,
    pub enabled: bool,
    pub hovered: bool,
    pub focused: bool,
    pub pressed: bool,
}

// Linux の検証にも使う Rust 1.87 では生ポインターが Default を実装しない。
impl Default for Layout {
    fn default() -> Self {
        Self {
            direction: Direction::Leaf,
            children: std::ptr::null_mut(),
            count: 0,
            preferred: Size::default(),
            minimum: Size::default(),
            padding: 0.,
            gap: 0.,
            grow: 0.,
            scroll: false,
            offset: 0.,
            measured: Size::default(),
            bounds: Rect::default(),
            clip: Rect::default(),
            scroll_limit: 0.,
        }
    }
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            id: 0,
            parent: 0,
            bounds: Rect::default(),
            clip: Rect::default(),
            label: std::ptr::null(),
            enabled: false,
            hovered: false,
            focused: false,
            pressed: false,
        }
    }
}

extern "C" {
    pub fn uic_layout(tree: *mut Layout, viewport: Rect) -> bool;
    pub fn uic_create(width: f32, height: f32) -> Context;
    pub fn uic_destroy(ui: Context);
    pub fn uic_resize(ui: Context, width: f32, height: f32);
    pub fn uic_add(ui: Context, node: Node) -> u64;
    pub fn uic_remove(ui: Context, id: u64);
    pub fn uic_move_before(ui: Context, id: u64, before: u64) -> bool;
    pub fn uic_set_bounds(ui: Context, id: u64, bounds: Rect);
    pub fn uic_set_enabled(ui: Context, id: u64, enabled: bool);
    pub fn uic_set_label(ui: Context, id: u64, label: *const c_char) -> bool;
    pub fn uic_inspect(ui: Context, id: u64, out: *mut Entry) -> bool;
    pub fn uic_cancel_input(ui: Context);
    pub fn uic_set_focus(ui: Context, id: u64) -> bool;
    pub fn uic_activate(ui: Context, id: u64) -> bool;
    pub fn uic_key(ui: Context, key: i32, down: bool, repeat: bool) -> bool;
    pub fn uic_pointer(ui: Context, phase: i32, x: f32, y: f32) -> bool;
}
