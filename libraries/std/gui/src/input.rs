//! 窓とイベントの値型。OS のコールバックやキューの寿命に依存しない。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WindowKey {
    pub id: u64,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseRequest {
    pub window: WindowKey,
    pub serial: u64,
    pub revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Ignore,
    Accept,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Activated(u64),
    Edited {
        key: u64,
        text: String,
    },
    Wake,
    Redraw,
    Resize {
        width: u32,
        height: u32,
        scale: f64,
    },
    Focus(bool),
    Key {
        code: u16,
        modifiers: u32,
        characters: String,
        down: bool,
        repeat: bool,
    },
    Command {
        code: i32,
        extend: bool,
    },
    Pointer {
        id: u64,
        phase: PointerPhase,
        x: f64,
        y: f64,
        button: u32,
        modifiers: u32,
        clicks: i32,
    },
    Scroll {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        precise: bool,
        modifiers: u32,
    },
    Close(CloseRequest),
    Closed,
    InputLost {
        count: u64,
    },
    // 旧 ABI でアプリに向けて送られる閉鎖通知には応答番号がない。
    CloseNotice,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub sequence: u64,
    pub window: Option<WindowKey>,
    pub input: Input,
}
