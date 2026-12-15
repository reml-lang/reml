//! Win32 の試験プロセスだけを対象に初期寸法と最大ワーキングセットを記録する。
use std::ffi::c_void;

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    cb: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(
        process: *mut c_void,
        counters: *mut MemoryCounters,
        size: u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetActiveWindow() -> *mut c_void;
    fn GetClientRect(window: *mut c_void, rect: *mut [i32; 4]) -> i32;
    fn GetDpiForWindow(window: *mut c_void) -> u32;
}

pub(super) fn peak_kib() -> usize {
    let size = std::mem::size_of::<MemoryCounters>() as u32;
    let mut counters = MemoryCounters {
        cb: size,
        ..Default::default()
    };
    // SAFETY: 自プロセスの疑似ハンドルを使い、構造体と同じバイト数を渡す。
    assert_ne!(
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) },
        0
    );
    counters.peak_working_set.div_ceil(1024)
}

pub(super) fn check_size(last: Option<(u32, u32, f64)>) {
    // SAFETY: この UI スレッドで唯一の窓を開いた後、メッセージ処理の外で調べる。
    let window = unsafe { GetActiveWindow() };
    assert!(!window.is_null(), "計測する窓にフォーカスが必要です");
    let mut rect = [0; 4];
    // SAFETY: RECT は連続する4つの LONG。window は同じスレッドで保持する。
    let dpi = unsafe {
        assert_ne!(GetClientRect(window, &mut rect), 0);
        GetDpiForWindow(window)
    };
    assert!(dpi > 0);
    let scale = f64::from(dpi) / 96.;
    let actual = (rect[2] as u32, rect[3] as u32, scale);
    if let Some(last) = last {
        assert_eq!(last, actual);
    }
    assert_eq!(
        actual,
        (
            (192. * scale).ceil() as u32,
            (128. * scale).ceil() as u32,
            scale
        )
    );
    println!("計測 Win32 {}×{} 倍率={scale}", rect[2], rect[3]);
}
