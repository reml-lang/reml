//! 署名済みのPOSIX提供元と、ホストに残る資源の寿命を接続する。

use std::ffi::{c_char, c_void, CStr};
use std::io;
use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd, RawFd};
use std::ptr;

use reml_contracts::resource_plugin::MemoryMappingApiV1;

use super::memory::UnmapFailure;

static MEMORY: MemoryMappingApiV1 = MemoryMappingApiV1 {
    map: posix_map,
    protect: posix_protect,
    unmap: posix_unmap,
    open_shared: posix_open_shared,
    unlink_shared: posix_unlink_shared,
    close: posix_close,
};

#[cfg(all(feature = "official_native_plugin_export", reml_native_plugin_host))]
#[no_mangle]
extern "C" fn reml_memory_mapping_api_v1() -> *const MemoryMappingApiV1 {
    &MEMORY
}

fn memory<T>(call: impl FnOnce(MemoryMappingApiV1) -> io::Result<T>) -> io::Result<T> {
    #[cfg(reml_native_plugin_host)]
    return crate::runtime::plugin_public_native::with_memory_mapping(MEMORY, call)
        .map_err(io::Error::other)?;
    #[cfg(not(reml_native_plugin_host))]
    call(MEMORY)
}

pub(super) fn map(
    len: usize,
    protection: i32,
    flags: i32,
    fd: RawFd,
    offset: libc::off_t,
) -> io::Result<*mut c_void> {
    memory(|api| {
        let mut address = ptr::null_mut();
        status(unsafe { (api.map)(len, protection, flags, fd, offset.into(), &mut address) })?;
        Ok(address)
    })
}

pub(super) fn protect(address: *mut c_void, len: usize, protection: i32) -> io::Result<()> {
    memory(|api| status(unsafe { (api.protect)(address, len, protection) }))
}

pub(super) fn open_shared(name: &CStr, flags: i32) -> io::Result<OwnedFd> {
    memory(|api| {
        let mut fd = -1;
        status(unsafe { (api.open_shared)(name.as_ptr(), flags, &mut fd) })?;
        if fd < 0 {
            return Err(io::Error::other(
                "提供元が共有メモリの記述子を返しませんでした",
            ));
        }
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    })
}

pub(super) fn unlink_shared(name: &CStr) -> io::Result<()> {
    memory(|api| status(unsafe { (api.unlink_shared)(name.as_ptr()) }))
}

pub(super) fn unmap(address: *mut c_void, len: usize, cleanup: bool) -> Result<(), UnmapFailure> {
    let unmap = |api: MemoryMappingApiV1| {
        status(unsafe { (api.unmap)(address, len) }).map_err(|reason| UnmapFailure {
            reason,
            // POSIXは失敗した範囲の全ページがまだ有効とは保証していない。
            known_live: false,
        })
    };
    #[cfg(reml_native_plugin_host)]
    if !cleanup {
        return crate::runtime::plugin_public_native::with_memory_mapping(MEMORY, unmap).map_err(
            |error| UnmapFailure {
                reason: io::Error::other(error),
                // 関数表の取得に失敗したため、領域には触れていない。
                known_live: true,
            },
        )?;
    }
    let _ = cleanup;
    unmap(MEMORY)
}

pub(super) fn close(fd: OwnedFd, cleanup: bool) -> io::Result<()> {
    let close = |api: MemoryMappingApiV1| status(unsafe { (api.close)(fd.into_raw_fd()) });
    if cleanup {
        close(MEMORY)
    } else {
        memory(close)
    }
}

fn status(errno: i32) -> io::Result<()> {
    if errno == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(errno))
    }
}

fn errno() -> i32 {
    io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

unsafe extern "C" fn posix_map(
    len: usize,
    protection: i32,
    flags: i32,
    fd: RawFd,
    offset: i64,
    mapped: *mut *mut c_void,
) -> i32 {
    let offset = match libc::off_t::try_from(offset) {
        Ok(offset) => offset,
        Err(_) => return libc::EOVERFLOW,
    };
    let address = unsafe { libc::mmap(ptr::null_mut(), len, protection, flags, fd, offset) };
    if address == libc::MAP_FAILED {
        return errno();
    }
    unsafe { mapped.write(address) };
    0
}

unsafe extern "C" fn posix_protect(address: *mut c_void, len: usize, protection: i32) -> i32 {
    result_status(unsafe { libc::mprotect(address, len, protection) })
}

unsafe extern "C" fn posix_unmap(address: *mut c_void, len: usize) -> i32 {
    result_status(unsafe { libc::munmap(address, len) })
}

unsafe extern "C" fn posix_open_shared(name: *const c_char, flags: i32, fd: *mut i32) -> i32 {
    let new_fd = unsafe { libc::shm_open(name, flags, 0o600 as libc::c_uint) };
    if new_fd < 0 {
        return errno();
    }
    unsafe { fd.write(new_fd) };
    0
}

unsafe extern "C" fn posix_unlink_shared(name: *const c_char) -> i32 {
    result_status(unsafe { libc::shm_unlink(name) })
}

unsafe extern "C" fn posix_close(fd: RawFd) -> i32 {
    result_status(unsafe { libc::close(fd) })
}

fn result_status(result: i32) -> i32 {
    if result == 0 {
        0
    } else {
        errno()
    }
}
