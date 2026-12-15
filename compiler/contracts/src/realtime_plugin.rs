//! `core.realtime` の版付きタイマーABI。

use std::ffi::{c_void, CStr};

pub const PLUGIN_ID: &str = "core.realtime";
pub const API_SYMBOL: &CStr = c"reml_realtime_timer_api_v1";
pub const SCHEDULER_SYMBOL: &CStr = c"reml_realtime_scheduler_api_v1";
pub const SCHEDULER_ENTRYPOINT: &str = "with_scheduler";
pub const RESOLUTION_ENTRYPOINT: &str = "clock_resolution";
pub const ENTRYPOINTS: &[&str] = &[
    RESOLUTION_ENTRYPOINT,
    "sleep_precise",
    "create_timer",
    "cancel_timer",
    "wait_timer",
    "release_timer",
];

pub fn has_required_entrypoints(entrypoints: &[String]) -> bool {
    ENTRYPOINTS
        .iter()
        .all(|required| entrypoints.iter().any(|name| name.as_str() == *required))
}

pub fn declares_scheduler(entrypoints: &[String]) -> bool {
    entrypoints.iter().any(|name| name == SCHEDULER_ENTRYPOINT)
}

pub const OK: u32 = 0;
pub const INVALID_DURATION: u32 = 1;
pub const CLOCK_FAILED: u32 = 2;
pub const WORKER_FAILED: u32 = 3;
pub const HANDLER_FAILED: u32 = 4;
pub const SELF_WAIT: u32 = 5;
pub const UNKNOWN_TIMER: u32 = 6;
pub const UNAVAILABLE: u32 = 7;

/// Durationと、同じホスト単調時計に属する時刻点の正規化済み表現。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TimeParts {
    pub seconds: i64,
    pub nanos: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TimerEvent {
    pub timer_handle: u64,
    pub scheduled: TimeParts,
    pub fired_at: TimeParts,
}

/// ホストが選択済みの単調時計を提供する。コールバックはアンロード前に終了する。
#[repr(C)]
pub struct Clock {
    pub context: *mut c_void,
    pub instant_now: unsafe extern "C" fn(*mut c_void, *mut TimeParts) -> u32,
    pub sleep_until: unsafe extern "C" fn(*mut c_void, TimeParts) -> u32,
    pub release: unsafe extern "C" fn(*mut c_void),
}

/// バックグラウンドスレッドから一度だけ呼び出せる、ホスト所有のハンドラー。
#[repr(C)]
pub struct Handler {
    pub context: *mut c_void,
    pub call: unsafe extern "C" fn(*mut c_void, *const TimerEvent) -> u32,
    pub release: unsafe extern "C" fn(*mut c_void),
}

/// 時計とハンドラーの所有権は呼び出した時点で提供元へ渡る。提供元は失敗時も解放する。
/// sleep/createの出力は成功時にだけ書き込む。ハンドラーの受け取るイベントは呼び出し中の借用。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TimerApiV1 {
    pub sleep_precise: unsafe extern "C" fn(*mut c_void, Clock, TimeParts, *mut TimeParts) -> u32,
    pub create_timer: unsafe extern "C" fn(*mut c_void, Clock, TimeParts, Handler, *mut u64) -> u32,
    pub cancel_timer: unsafe extern "C" fn(*mut c_void, u64) -> u32,
    pub wait_timer: unsafe extern "C" fn(*mut c_void, u64) -> u32,
    pub release_timer: unsafe extern "C" fn(*mut c_void, u64) -> u32,
}

/// 取得したテーブルは、その提供元の動的ライブラリを保持する期間にだけ使える。
pub type GetTimerApiV1 = unsafe extern "C" fn() -> *const TimerApiV1;

pub const SCHED_NORMAL: u32 = 0;
pub const SCHED_FIFO: u32 = 1;
pub const SCHED_ROUND_ROBIN: u32 = 2;

pub const SCHED_OK: u32 = 0;
pub const SCHED_UNSUPPORTED: u32 = 1;
pub const SCHED_PERMISSION_DENIED: u32 = 2;
pub const SCHED_INVALID_POLICY: u32 = 3;
pub const SCHED_SYSTEM_FAILED: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SchedulerStatus {
    pub kind: u32,
    pub os_error: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SchedulerOutcome {
    pub setup: SchedulerStatus,
    pub restore: SchedulerStatus,
}

/// 本体とコンテキストを呼び出しが戻るまで借りる。設定成功後に呼び出し元の
/// OSスレッドで本体を一度実行し、同じスレッドの設定を復元する。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SchedulerApiV1 {
    pub with_scheduler: unsafe extern "C" fn(
        policy: u32,
        priority: i32,
        context: *mut c_void,
        body: unsafe extern "C" fn(*mut c_void),
    ) -> SchedulerOutcome,
}
