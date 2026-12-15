//! タスク内のループに到達したことを呼び出し元に伝える。
#![no_std]
use core::sync::atomic::{AtomicI64, Ordering};
static STARTED: AtomicI64 = AtomicI64::new(0);

#[no_mangle]
pub extern "C" fn signal_started(write: i64) -> i64 {
    if write != 0 {
        STARTED.store(write, Ordering::Release);
    }
    STARTED.load(Ordering::Acquire)
}
