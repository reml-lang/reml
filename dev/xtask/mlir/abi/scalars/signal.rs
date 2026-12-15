//! C ABI で、符号・引数順・副作用を観測する。
#![no_std]
use core::sync::atomic::{AtomicU64, Ordering};
static STORED: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub extern "C" fn save_number(value: u64) {
    STORED.store(value, Ordering::Release);
}

#[no_mangle]
pub extern "C" fn read_number() -> u64 {
    STORED.load(Ordering::Acquire)
}

#[no_mangle]
pub extern "C" fn difference(a: i32, b: i32) -> i32 {
    a.wrapping_sub(b)
}

#[no_mangle]
pub extern "C" fn high_bits(value: u32) -> u32 {
    value | 0x80000000
}

#[no_mangle]
pub extern "C" fn divide_number(a: f64, b: f64) -> f64 {
    a / b
}
