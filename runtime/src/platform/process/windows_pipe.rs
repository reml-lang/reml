//! 子プロセスのstdout・stderrに接続する同期Win32パイプ。

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::ptr;

use reml_contracts::resource_plugin::ProcessPipe;

const PIPE_NOWAIT: u32 = 1;
const ERROR_BROKEN_PIPE: i32 = 109;
pub(super) const ERROR_NO_DATA: i32 = 232;
const ERROR_PIPE_NOT_CONNECTED: i32 = 233;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreatePipe(
        reader: *mut ProcessPipe,
        writer: *mut ProcessPipe,
        attributes: *const c_void,
        size: u32,
    ) -> i32;
    fn SetNamedPipeHandleState(
        pipe: ProcessPipe,
        mode: *const u32,
        max_collection: *const u32,
        timeout: *const u32,
    ) -> i32;
    fn ReadFile(
        pipe: ProcessPipe,
        buffer: *mut u8,
        len: u32,
        read: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

pub(in crate::platform::process) fn pair() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut reader = ptr::null_mut();
    let mut writer = ptr::null_mut();
    // RustのCommandに書き込み端を渡し、継承するハンドルの選択を任せる。
    if unsafe { CreatePipe(&mut reader, &mut writer, ptr::null(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(reader),
            OwnedHandle::from_raw_handle(writer),
        )
    })
}

pub(super) unsafe extern "C" fn set_nonblocking(pipe: ProcessPipe) -> i32 {
    if unsafe { SetNamedPipeHandleState(pipe, &PIPE_NOWAIT, ptr::null(), ptr::null()) } == 0 {
        return last_error();
    }
    0
}

pub(super) unsafe extern "C" fn read(
    pipe: ProcessPipe,
    buffer: *mut u8,
    len: usize,
    read: *mut usize,
) -> i32 {
    let mut count = 0;
    let len = len.min(u32::MAX as usize) as u32;
    if unsafe { ReadFile(pipe, buffer, len, &mut count, ptr::null_mut()) } == 0 {
        let error = last_error();
        if !matches!(error, ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED) {
            return error;
        }
        count = 0;
    }
    unsafe { read.write(count as usize) };
    0
}

fn last_error() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(31)
}
