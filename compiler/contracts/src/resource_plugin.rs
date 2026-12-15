//! 公式のProcess・Memory・Hardware提供元が公開する版付きC ABI。

#[cfg(not(windows))]
use std::ffi::c_char;
use std::ffi::{c_void, CStr};

pub const PROCESS_ID: &str = "core.process";
pub const MEMORY_ID: &str = "core.memory";
pub const HARDWARE_ID: &str = "core.hardware";
pub const HARDWARE_TARGET: &str = "x86_64-unknown-linux-gnu";
pub const PROCESS_SYMBOL: &CStr = c"reml_process_pipe_api_v1";
pub const MEMORY_SYMBOL: &CStr = c"reml_memory_mapping_api_v1";
pub const HARDWARE_SYMBOL: &CStr = c"reml_hardware_counter_api_v1";
pub const RDTSC: &str = "rdtsc";
pub const RDTSCP: &str = "rdtscp";

pub fn required_capability(id: &str) -> Option<&'static str> {
    match id {
        PROCESS_ID => Some("process"),
        MEMORY_ID => Some("memory"),
        HARDWARE_ID => Some("hardware"),
        _ => None,
    }
}

pub fn has_required_entrypoints(id: &str, entrypoints: &[String]) -> bool {
    let required: &[&str] = match id {
        PROCESS_ID => &["spawn_piped", "wait_with_options", "collected_output"],
        MEMORY_ID => &[
            "mmap",
            "map_file",
            "shared_open",
            "remap",
            "munmap",
            "unmap",
            "shared_close",
        ],
        HARDWARE_ID => &[RDTSC, RDTSCP],
        _ => return true,
    };
    required
        .iter()
        .all(|name| entrypoints.iter().any(|entry| entry == name))
}

#[cfg(not(windows))]
pub type ProcessPipe = i32;
#[cfg(windows)]
pub type ProcessPipe = *mut c_void;

/// POSIXの記述子、WindowsのHANDLE、および出力バッファは呼び出しの間だけ借りる。
/// 成功時は0、失敗時はPOSIX errnoまたはWin32エラー番号を返す。0バイトはEOFを表す。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcessPipeApiV1 {
    pub set_nonblocking: unsafe extern "C" fn(pipe: ProcessPipe) -> i32,
    pub read: unsafe extern "C" fn(
        pipe: ProcessPipe,
        bytes: *mut u8,
        len: usize,
        read: *mut usize,
    ) -> i32,
}

/// OSの領域と記述子をホストが管理する。各操作は0またはPOSIX errnoを返す。
/// `map` と `open_shared` は成功時だけ所有資源を返し、`close` は記述子を一度だけ渡す。
#[cfg(not(windows))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryMappingApiV1 {
    pub map: unsafe extern "C" fn(
        len: usize,
        protection: i32,
        flags: i32,
        fd: i32,
        offset: i64,
        mapped: *mut *mut c_void,
    ) -> i32,
    pub protect: unsafe extern "C" fn(ptr: *mut c_void, len: usize, protection: i32) -> i32,
    pub unmap: unsafe extern "C" fn(ptr: *mut c_void, len: usize) -> i32,
    pub open_shared: unsafe extern "C" fn(name: *const c_char, flags: i32, fd: *mut i32) -> i32,
    pub unlink_shared: unsafe extern "C" fn(name: *const c_char) -> i32,
    pub close: unsafe extern "C" fn(fd: i32) -> i32,
}

/// Windowsのビューとセクションをホストへ移す。`data` は指定したファイル位置を指す。
#[cfg(windows)]
#[repr(C)]
pub struct MemoryViewV1 {
    pub base: *mut c_void,
    pub data: *mut c_void,
    pub section: *mut c_void,
}

/// Windows対象の関数表。引数のファイルハンドルとUTF-16パスは同期呼び出し中だけ借りる。
/// 操作は0またはWin32エラー番号を返し、ビューとセクションは成功時だけ出力する。
#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryMappingApiV1 {
    pub map: unsafe extern "C" fn(
        file: *mut c_void,
        len: usize,
        offset: u64,
        read_only: bool,
        shared: bool,
        view: *mut MemoryViewV1,
    ) -> i32,
    pub protect_read_only: unsafe extern "C" fn(address: *mut c_void, len: usize) -> i32,
    pub unmap: unsafe extern "C" fn(base: *mut c_void) -> i32,
    pub open_shared: unsafe extern "C" fn(
        path: *const u16,
        path_len: usize,
        len: usize,
        create: bool,
        read_only: bool,
        view: *mut MemoryViewV1,
    ) -> i32,
    pub unlink_shared: unsafe extern "C" fn(path: *const u16, path_len: usize) -> i32,
    pub close: unsafe extern "C" fn(section: *mut c_void) -> i32,
}

pub const COUNTER_OK: u32 = 0;
pub const COUNTER_UNSUPPORTED: u32 = 1;
pub const COUNTER_PERMISSION_DENIED: u32 = 2;
pub const COUNTER_FAILED: u32 = 3;

/// 成功時にだけ符号なしTSCティックと、RDTSCPでは生のTSC_AUXも書き込む。
/// 呼び出したスレッドでOSの読み取りポリシーを検査する。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HardwareCounterApiV1 {
    pub rdtsc: unsafe extern "C" fn(ticks: *mut u64) -> u32,
    pub rdtscp: unsafe extern "C" fn(ticks: *mut u64, aux: *mut u32) -> u32,
}
