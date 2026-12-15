//! 署名済みネイティブプラグインのC ABI。

use std::ffi::{c_void, CStr};

pub const ABI_VERSION: &str = "reml.native.v1";
pub const OPEN_SYMBOL: &CStr = c"reml_native_plugin_open_v1";
pub const INVOKE_SYMBOL: &CStr = c"reml_native_plugin_invoke_v1";
pub const CLOSE_SYMBOL: &CStr = c"reml_native_plugin_close_v1";

pub const STATUS_OK: u32 = 0;
pub const STATUS_FAILED: u32 = 1;
pub const STATUS_RESPONSE_TOO_LARGE: u32 = 2;

pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// 成功した場合だけ、プラグインが終了まで所有する非nullの状態を書き込む。
pub type Open = unsafe extern "C" fn(context: *mut *mut c_void) -> u32;

/// 入口名と入力は呼び出し中の借用。出力領域はホストの所有。
/// 成功時は書き込んだバイト数を `written` に返す。
pub type Invoke = unsafe extern "C" fn(
    context: *mut c_void,
    entrypoint: *const u8,
    entrypoint_len: usize,
    input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_len: usize,
    written: *mut usize,
) -> u32;

/// 成否にかかわらず状態を消費し、プラグインのコードを実行する全処理を終端させる。
pub type Close = unsafe extern "C" fn(context: *mut c_void) -> u32;

/// 版付きネイティブABIを受け付けるホストトリプル。
pub const fn host_target() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(
        target_os = "linux",
        target_env = "gnu",
        target_arch = "aarch64"
    )) {
        Some("aarch64-unknown-linux-gnu")
    } else if cfg!(all(
        target_os = "linux",
        target_env = "gnu",
        target_arch = "x86_64"
    )) {
        Some("x86_64-unknown-linux-gnu")
    } else if cfg!(all(
        target_os = "windows",
        target_env = "msvc",
        target_arch = "x86_64"
    )) {
        Some("x86_64-pc-windows-msvc")
    } else {
        None
    }
}
