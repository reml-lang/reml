//! WindowsのDLLを検証済みの実体からロードする。

use std::ffi::{c_void, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr;

use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};

const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, capacity: u32) -> u32;
}

pub(super) fn open_source(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ネイティブ成果物に再解析ポイントを使用できません。",
        ));
    }
    Ok(file)
}

pub(super) fn load_library(path: &Path) -> Result<Library, libloading::Error> {
    // DLLは絶対パスで指定し、追加の依存DLLの探索はシステムディレクトリに限定する。
    unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

pub(super) fn image_has_address(image: &Path, address: *const c_void) -> bool {
    let mut module = ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    if address.is_null() || unsafe { GetModuleHandleExW(flags, address.cast(), &mut module) } == 0 {
        return false;
    }
    let mut buffer = vec![0; 256];
    loop {
        let count = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
        if count == 0 {
            return false;
        }
        if (count as usize) < buffer.len() {
            let path = PathBuf::from(OsString::from_wide(&buffer[..count as usize]));
            return path.canonicalize().is_ok_and(|path| path == image);
        }
        if buffer.len() == 32_768 {
            return false;
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}
