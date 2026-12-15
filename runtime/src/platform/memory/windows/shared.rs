//! 現在の利用者のローカルデータ領域を使うWindowsの名前付き共有メモリ。

use super::{code, map_section, save_view, PendingView, ERROR_INVALID_PARAMETER};
use reml_contracts::resource_plugin::MemoryViewV1;
use sha2::{Digest, Sha256};
use std::ffi::{c_void, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr;

const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const DELETE: u32 = 0x0001_0000;
const RETIRED_PREFIX: &str = ".retired-";

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const LOCAL_APP_DATA: Guid = Guid(
    0xf1b32785,
    0x6fba,
    0x4fcf,
    [0x9d, 0x55, 0x7b, 0x8e, 0x7f, 0x15, 0x70, 0x91],
);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: RawHandle,
        path: *mut *mut u16,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(ptr: *mut c_void);
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(source: *const u16, destination: *const u16, flags: u32) -> i32;
}

fn directory() -> io::Result<PathBuf> {
    let mut path = ptr::null_mut();
    let status = unsafe { SHGetKnownFolderPath(&LOCAL_APP_DATA, 0, ptr::null_mut(), &mut path) };
    if status < 0 || path.is_null() {
        unsafe { CoTaskMemFree(path.cast()) };
        return Err(io::Error::other(format!(
            "ローカルデータ領域の取得に失敗しました ({status:#x})"
        )));
    }
    let mut len = 0;
    while unsafe { *path.add(len) } != 0 {
        len += 1;
    }
    let base = OsString::from_wide(unsafe { std::slice::from_raw_parts(path, len) });
    unsafe { CoTaskMemFree(path.cast()) };
    Ok(PathBuf::from(base).join("Reml-shared-memory-v1"))
}

fn ordinary_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "共有メモリには通常のディレクトリーが必要です",
        ));
    }
    Ok(())
}

pub(super) fn path(name: &str, create: bool) -> io::Result<PathBuf> {
    let directory = directory()?;
    if create {
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    ordinary_directory(&directory)?;
    collect_retired_in(&directory);
    // Windowsのファイル名に解釈させず、大小文字を含む元の名前を区別する。
    Ok(directory
        .canonicalize()?
        .join(format!("{:x}.map", Sha256::digest(name.as_bytes()))))
}

fn open(path: &Path, len: usize, create: bool, read_only: bool) -> io::Result<PendingView> {
    if create {
        let parent = path
            .parent()
            .ok_or(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER))?;
        let (opened, mut staging) = tempfile::Builder::new()
            .prefix(".new-")
            .make_in(parent, |path| {
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(path)
            })?
            .into_parts();
        // 巻き戻す場合は一時名の掃除より先にファイルを閉じる。
        let file = opened;
        file.set_len(len as u64)?;
        let view = map_section(file.as_raw_handle(), len, 0, read_only, true)?;
        // 公開時に属性を書き換えず、マッピング中のファイルを上書きなしで移す。
        move_unoccupied(&staging, path)?;
        staging.disable_cleanup(true);
        return Ok(view);
    }
    let file = OpenOptions::new()
        .read(true)
        .write(!read_only)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.len() < len as u64
    {
        return Err(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER));
    }
    map_section(file.as_raw_handle(), len, 0, read_only, true)
}

fn move_unoccupied(source: &Path, destination: &Path) -> io::Result<()> {
    let source: Vec<_> = source.as_os_str().encode_wide().chain([0]).collect();
    let destination: Vec<_> = destination.as_os_str().encode_wide().chain([0]).collect();
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn retire(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER))?;
    loop {
        let placeholder = tempfile::Builder::new()
            .prefix(RETIRED_PREFIX)
            .tempfile_in(parent)?;
        let retired = placeholder.path().to_owned();
        placeholder.close()?;
        // 公開名を外してから裏付けを回収する。退避名が再利用されていた場合は選び直す。
        match move_unoccupied(path, &retired) {
            Ok(()) => {
                dispose_retired(&retired);
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

fn dispose_retired(file: &Path) {
    match fs::remove_file(file) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            // 開いている他のプロセスが共有削除を許可した場合、最後の参照でOSが削除する。
            let _ = OpenOptions::new()
                .access_mode(DELETE)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(file);
        }
    }
}

fn collect_retired_in(directory: &Path) {
    if let Ok(entries) = fs::read_dir(directory) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(RETIRED_PREFIX))
            {
                let file = entry.path();
                // 0バイトの予約ファイルは、公開名を移す処理にまだ使われている。
                if fs::symlink_metadata(&file).is_ok_and(|metadata| {
                    metadata.is_file()
                        && metadata.len() != 0
                        && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                }) {
                    dispose_retired(&file);
                }
            }
        }
    }
}

pub(in crate::platform::memory) fn collect_retired() {
    if let Ok(directory) = directory() {
        if ordinary_directory(&directory).is_ok() {
            collect_retired_in(&directory);
        }
    }
}

unsafe fn path_from_abi(path: *const u16, len: usize) -> PathBuf {
    PathBuf::from(OsString::from_wide(unsafe {
        std::slice::from_raw_parts(path, len)
    }))
}

pub(super) unsafe extern "C" fn open_native(
    path: *const u16,
    path_len: usize,
    len: usize,
    create: bool,
    read_only: bool,
    view: *mut MemoryViewV1,
) -> i32 {
    let path = unsafe { path_from_abi(path, path_len) };
    save_view(open(&path, len, create, read_only), view)
}

pub(super) unsafe extern "C" fn unlink_native(path: *const u16, path_len: usize) -> i32 {
    retire(&unsafe { path_from_abi(path, path_len) })
        .err()
        .map_or(0, code)
}
