//! Windowsのビューとセクションを、署名済み関数表から所有スロットへ移す。

use super::{
    MemoryError, MemoryErrorKind, Origin, Protection, Resources, Result, UnmapFailure, View,
};
use reml_contracts::resource_plugin::{MemoryMappingApiV1, MemoryViewV1};
use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle, RawHandle};
use std::ptr::{self, NonNull};

mod shared;
pub(super) use shared::collect_retired;

const INVALID_HANDLE: RawHandle = -1isize as RawHandle;
const PAGE_READONLY: u32 = 0x02;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_WRITECOPY: u32 = 0x08;
const FILE_MAP_COPY: u32 = 0x01;
const FILE_MAP_WRITE: u32 = 0x02;
const FILE_MAP_READ: u32 = 0x04;
const ERROR_INVALID_PARAMETER: i32 = 87;
const ERROR_NOT_ENOUGH_MEMORY: i32 = 8;
const ERROR_NOT_SUPPORTED: i32 = 50;
const ERROR_GEN_FAILURE: i32 = 31;

#[repr(C)]
pub(super) struct SystemInfo {
    processor: u32,
    pub(super) page_size: u32,
    minimum_application_address: *mut c_void,
    maximum_application_address: *mut c_void,
    active_processor_mask: usize,
    number_of_processors: u32,
    processor_type: u32,
    allocation_granularity: u32,
    processor_level: u16,
    processor_revision: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemInfo(info: *mut SystemInfo);
    fn CreateFileMappingW(
        file: RawHandle,
        attributes: *const c_void,
        protection: u32,
        max_high: u32,
        max_low: u32,
        name: *const u16,
    ) -> RawHandle;
    fn MapViewOfFile(
        section: RawHandle,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(base: *const c_void) -> i32;
    fn VirtualProtect(address: *mut c_void, len: usize, protection: u32, old: *mut u32) -> i32;
    fn CloseHandle(handle: RawHandle) -> i32;
}

pub(super) fn system_info() -> SystemInfo {
    let mut info = std::mem::MaybeUninit::uninit();
    unsafe {
        GetSystemInfo(info.as_mut_ptr());
        info.assume_init()
    }
}

// 公開名を確定するまで、この構築途中の値がビューを解放する。
struct PendingView {
    base: Option<NonNull<u8>>,
    displacement: usize,
    section: Option<OwnedHandle>,
}

impl PendingView {
    fn transfer(mut self) -> MemoryViewV1 {
        let base = self.base.take().expect("確保済みのビュー");
        let section = self.section.take().expect("確保済みのセクション");
        MemoryViewV1 {
            base: base.as_ptr().cast(),
            data: unsafe { base.as_ptr().add(self.displacement).cast() },
            section: section.into_raw_handle(),
        }
    }
}

impl Drop for PendingView {
    fn drop(&mut self) {
        if let Some(base) = self.base.take() {
            unsafe { UnmapViewOfFile(base.as_ptr().cast()) };
        }
    }
}

fn map_section(
    file: RawHandle,
    len: usize,
    offset: u64,
    read_only: bool,
    shared: bool,
) -> io::Result<PendingView> {
    let (protection, access) = if file == INVALID_HANDLE {
        (
            PAGE_READWRITE,
            if read_only {
                FILE_MAP_READ
            } else {
                FILE_MAP_WRITE
            },
        )
    } else if read_only {
        (PAGE_READONLY, FILE_MAP_READ)
    } else if shared {
        (PAGE_READWRITE, FILE_MAP_WRITE)
    } else {
        (PAGE_WRITECOPY, FILE_MAP_COPY)
    };
    let granularity = u64::from(system_info().allocation_granularity);
    let displacement = (offset % granularity) as usize;
    let aligned_offset = offset - displacement as u64;
    let mapped_len = len
        .checked_add(displacement)
        .filter(|len| *len != 0 && *len <= isize::MAX as usize)
        .ok_or_else(|| io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER))?;
    // ファイルを裏付ける場合は最大サイズを0にして伸長を禁止する。
    let max_size = if file == INVALID_HANDLE {
        mapped_len as u64
    } else {
        0
    };
    let section = unsafe {
        CreateFileMappingW(
            file,
            ptr::null(),
            protection,
            (max_size >> 32) as u32,
            max_size as u32,
            ptr::null(),
        )
    };
    if section.is_null() {
        return Err(io::Error::last_os_error());
    }
    let section = unsafe { OwnedHandle::from_raw_handle(section) };
    let address = unsafe {
        MapViewOfFile(
            section.as_raw_handle(),
            access,
            (aligned_offset >> 32) as u32,
            aligned_offset as u32,
            mapped_len,
        )
    };
    let base = NonNull::new(address.cast()).ok_or_else(io::Error::last_os_error)?;
    Ok(PendingView {
        base: Some(base),
        displacement,
        section: Some(section),
    })
}

fn code(error: io::Error) -> i32 {
    error.raw_os_error().unwrap_or(match error.kind() {
        io::ErrorKind::InvalidInput => ERROR_INVALID_PARAMETER,
        io::ErrorKind::OutOfMemory => ERROR_NOT_ENOUGH_MEMORY,
        io::ErrorKind::Unsupported => ERROR_NOT_SUPPORTED,
        _ => ERROR_GEN_FAILURE,
    })
}

fn status(value: i32) -> io::Result<()> {
    if value == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(value))
    }
}

fn save_view(result: io::Result<PendingView>, out: *mut MemoryViewV1) -> i32 {
    match result {
        Ok(view) => {
            unsafe { out.write(view.transfer()) };
            0
        }
        Err(error) => code(error),
    }
}

unsafe extern "C" fn map_native(
    file: RawHandle,
    len: usize,
    offset: u64,
    read_only: bool,
    shared: bool,
    out: *mut MemoryViewV1,
) -> i32 {
    save_view(map_section(file, len, offset, read_only, shared), out)
}

unsafe extern "C" fn protect_native(address: *mut c_void, len: usize) -> i32 {
    let mut old = 0;
    if unsafe { VirtualProtect(address, len, PAGE_READONLY, &mut old) } == 0 {
        return code(io::Error::last_os_error());
    }
    0
}

unsafe extern "C" fn unmap_native(base: *mut c_void) -> i32 {
    if unsafe { UnmapViewOfFile(base) } == 0 {
        code(io::Error::last_os_error())
    } else {
        0
    }
}

unsafe extern "C" fn close_native(section: RawHandle) -> i32 {
    if unsafe { CloseHandle(section) } == 0 {
        code(io::Error::last_os_error())
    } else {
        0
    }
}

static MEMORY: MemoryMappingApiV1 = MemoryMappingApiV1 {
    map: map_native,
    protect_read_only: protect_native,
    unmap: unmap_native,
    open_shared: shared::open_native,
    unlink_shared: shared::unlink_native,
    close: close_native,
};

#[cfg(all(feature = "official_native_plugin_export", reml_native_plugin_host))]
#[no_mangle]
extern "C" fn reml_memory_mapping_api_v1() -> *const MemoryMappingApiV1 {
    &MEMORY
}

fn provider<T>(call: impl FnOnce(MemoryMappingApiV1) -> T) -> io::Result<T> {
    #[cfg(reml_native_plugin_host)]
    return crate::runtime::plugin_public_native::with_memory_mapping(MEMORY, call)
        .map_err(io::Error::other);
    #[cfg(not(reml_native_plugin_host))]
    Ok(call(MEMORY))
}

fn acquire(
    len: usize,
    open: impl FnOnce(MemoryMappingApiV1, *mut MemoryViewV1) -> i32,
) -> Result<Resources> {
    let mut out = MemoryViewV1 {
        base: ptr::null_mut(),
        data: ptr::null_mut(),
        section: ptr::null_mut(),
    };
    let result = provider(|api| open(api, &mut out)).and_then(status);
    result.map_err(MemoryError::os)?;
    let base = NonNull::new(out.base.cast());
    let backing = (!out.section.is_null() && out.section != INVALID_HANDLE)
        .then(|| unsafe { OwnedHandle::from_raw_handle(out.section) });
    match (base, NonNull::new(out.data.cast()), backing) {
        (Some(base), Some(ptr), Some(section)) => Ok(Resources {
            view: Some(View { ptr, len, base }),
            backing: Some(section),
        }),
        (base, _, _) => {
            if let Some(base) = base {
                let _ = unmap(base, true);
            }
            Err(MemoryError::new(
                MemoryErrorKind::SystemFailure,
                "マッピング提供元の出力が不正です",
            ))
        }
    }
}

pub(super) fn map(
    len: usize,
    protection: Protection,
    origin: Origin,
    file: Option<&OwnedHandle>,
    offset: u64,
) -> Result<Resources> {
    let file = file.map_or(INVALID_HANDLE, AsRawHandle::as_raw_handle);
    let shared = matches!(origin, Origin::FileShared | Origin::UnnamedSharedMemory);
    acquire(len, |api, out| unsafe {
        (api.map)(
            file,
            len,
            offset,
            protection == Protection::ReadOnly,
            shared,
            out,
        )
    })
}

pub(super) fn open_shared(
    name: &str,
    len: usize,
    create: bool,
    protection: Protection,
) -> Result<Resources> {
    let path = shared::path(name, create).map_err(MemoryError::os)?;
    let path: Vec<_> = path.as_os_str().encode_wide().collect();
    acquire(len, |api, out| unsafe {
        (api.open_shared)(
            path.as_ptr(),
            path.len(),
            len,
            create,
            protection == Protection::ReadOnly,
            out,
        )
    })
}

pub(super) fn unlink_shared(name: &str) -> Result<()> {
    let path = shared::path(name, false).map_err(MemoryError::os)?;
    let path: Vec<_> = path.as_os_str().encode_wide().collect();
    provider(|api| unsafe { (api.unlink_shared)(path.as_ptr(), path.len()) })
        .and_then(status)
        .map_err(MemoryError::os)
}

pub(super) fn protect_read_only(view: &View) -> io::Result<()> {
    provider(|api| unsafe { (api.protect_read_only)(view.ptr.as_ptr().cast(), view.len) })
        .and_then(status)
}

pub(super) fn close(section: OwnedHandle, cleanup: bool) -> io::Result<()> {
    let call = |api: MemoryMappingApiV1| status(unsafe { (api.close)(section.into_raw_handle()) });
    if cleanup {
        call(MEMORY)
    } else {
        provider(call)?
    }
}

pub(super) fn unmap(base: NonNull<u8>, cleanup: bool) -> std::result::Result<(), UnmapFailure> {
    let call = |api: MemoryMappingApiV1| status(unsafe { (api.unmap)(base.as_ptr().cast()) });
    let result = if cleanup {
        call(MEMORY)
    } else {
        provider(call).map_err(|reason| UnmapFailure {
            reason,
            known_live: true,
        })?
    };
    result.map_err(|reason| UnmapFailure {
        reason,
        known_live: false,
    })
}
