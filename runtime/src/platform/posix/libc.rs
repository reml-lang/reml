//! Minimal read and write API for `std.platform.posix.libc`.
//!
//! Uses the native API declared in `runtime/native/include/reml_os.h`
//! to provide open, read, write, and close operations.

use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_void};

use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const POSIX_LAYER: &str = "platform.posix";
const API_OPEN_READ: &str = "std.platform.posix.libc.open_read";
const API_OPEN_WRITE: &str = "std.platform.posix.libc.open_write";
const API_READ: &str = "std.platform.posix.libc.read";
const API_WRITE: &str = "std.platform.posix.libc.write";
const API_WRITE_ALL: &str = "std.platform.posix.libc.write_all";
const API_CLOSE: &str = "std.platform.posix.libc.close";

const CAP_POSIX_LIBC_READ: &str = "platform.posix.libc.read";
const CAP_POSIX_LIBC_WRITE: &str = "platform.posix.libc.write";

const REML_OS_SUCCESS: c_int = 0;
const REML_OS_ERROR_INVALID_ARGUMENT: c_int = 1;
const REML_OS_ERROR_SYSTEM_FAILURE: c_int = 2;
const REML_OS_ERROR_NOT_SUPPORTED: c_int = 3;

/// File handle for `std.platform.posix.libc`.
pub struct LibCFile {
    raw: ReMlOsFile,
    closed: bool,
}

impl LibCFile {
    /// Opens a file for reading.
    pub fn open_read(path: &str) -> PlatformResult<Self> {
        guard_platform_capability(CAP_POSIX_LIBC_READ, API_OPEN_READ, POSIX_LAYER)?;
        ensure_posix_target(API_OPEN_READ)?;

        let c_path = CString::new(path).map_err(|_| {
            PlatformError::new(
                POSIX_LAYER,
                API_OPEN_READ,
                PlatformErrorKind::InvalidInput,
                "path に NUL 文字が含まれています",
            )
        })?;

        let mut raw = ReMlOsFile::invalid();
        let result = unsafe { reml_os_file_open_read(c_path.as_ptr(), &mut raw) };
        if result == REML_OS_SUCCESS {
            return Ok(Self { raw, closed: false });
        }
        Err(map_os_error(POSIX_LAYER, API_OPEN_READ, result))
    }

    /// Opens a file for writing.
    pub fn open_write(path: &str, truncate: bool) -> PlatformResult<Self> {
        guard_platform_capability(CAP_POSIX_LIBC_WRITE, API_OPEN_WRITE, POSIX_LAYER)?;
        ensure_posix_target(API_OPEN_WRITE)?;

        let c_path = CString::new(path).map_err(|_| {
            PlatformError::new(
                POSIX_LAYER,
                API_OPEN_WRITE,
                PlatformErrorKind::InvalidInput,
                "path に NUL 文字が含まれています",
            )
        })?;

        let mut raw = ReMlOsFile::invalid();
        let truncate = if truncate { 1 } else { 0 };
        let result = unsafe { reml_os_file_open_write(c_path.as_ptr(), truncate, &mut raw) };
        if result == REML_OS_SUCCESS {
            return Ok(Self { raw, closed: false });
        }
        Err(map_os_error(POSIX_LAYER, API_OPEN_WRITE, result))
    }

    /// Reads from the file.
    pub fn read(&mut self, buffer: &mut [u8]) -> PlatformResult<usize> {
        guard_platform_capability(CAP_POSIX_LIBC_READ, API_READ, POSIX_LAYER)?;
        ensure_posix_target(API_READ)?;
        if self.closed {
            return Err(PlatformError::new(
                POSIX_LAYER,
                API_READ,
                PlatformErrorKind::InvalidInput,
                "close 済みのハンドルは read できません",
            ));
        }

        let mut bytes_read = 0usize;
        let result = unsafe {
            reml_os_file_read(
                &mut self.raw,
                buffer.as_mut_ptr().cast::<c_void>(),
                buffer.len(),
                &mut bytes_read,
            )
        };
        if result == REML_OS_SUCCESS {
            return Ok(bytes_read);
        }
        Err(map_os_error(POSIX_LAYER, API_READ, result))
    }

    /// Writes to the file.
    pub fn write(&mut self, buffer: &[u8]) -> PlatformResult<usize> {
        guard_platform_capability(CAP_POSIX_LIBC_WRITE, API_WRITE, POSIX_LAYER)?;
        ensure_posix_target(API_WRITE)?;
        if self.closed {
            return Err(PlatformError::new(
                POSIX_LAYER,
                API_WRITE,
                PlatformErrorKind::InvalidInput,
                "close 済みのハンドルは write できません",
            ));
        }

        let mut bytes_written = 0usize;
        let result = unsafe {
            reml_os_file_write(
                &mut self.raw,
                buffer.as_ptr().cast::<c_void>(),
                buffer.len(),
                &mut bytes_written,
            )
        };
        if result == REML_OS_SUCCESS {
            return Ok(bytes_written);
        }
        Err(map_os_error(POSIX_LAYER, API_WRITE, result))
    }

    /// Writes the entire buffer.
    pub fn write_all(&mut self, buffer: &[u8]) -> PlatformResult<()> {
        guard_platform_capability(CAP_POSIX_LIBC_WRITE, API_WRITE_ALL, POSIX_LAYER)?;
        ensure_posix_target(API_WRITE_ALL)?;
        if self.closed {
            return Err(PlatformError::new(
                POSIX_LAYER,
                API_WRITE_ALL,
                PlatformErrorKind::InvalidInput,
                "close 済みのハンドルは write_all できません",
            ));
        }

        let result = unsafe {
            reml_os_file_write_all(
                &mut self.raw,
                buffer.as_ptr().cast::<c_void>(),
                buffer.len(),
            )
        };
        if result == REML_OS_SUCCESS {
            return Ok(());
        }
        Err(map_os_error(POSIX_LAYER, API_WRITE_ALL, result))
    }

    /// Closes the file handle.
    pub fn close(&mut self) -> PlatformResult<()> {
        ensure_posix_target(API_CLOSE)?;
        if self.closed {
            return Ok(());
        }
        unsafe {
            reml_os_file_close(&mut self.raw);
        }
        self.closed = true;
        Ok(())
    }
}

impl Drop for LibCFile {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        unsafe {
            reml_os_file_close(&mut self.raw);
        }
        self.closed = true;
    }
}

/// Returns `Unsupported` on non-POSIX targets.
fn ensure_posix_target(api: &'static str) -> PlatformResult<()> {
    if cfg!(unix) {
        return Ok(());
    }
    Err(PlatformError::new(
        POSIX_LAYER,
        api,
        PlatformErrorKind::Unsupported,
        "std.platform.posix.libc は unix ターゲットでのみ利用できます",
    ))
}

/// Converts a `reml_os_*` result code to a `PlatformError`.
fn map_os_error(platform: &'static str, api: &'static str, result: c_int) -> PlatformError {
    match result {
        REML_OS_ERROR_INVALID_ARGUMENT => PlatformError::new(
            platform,
            api,
            PlatformErrorKind::InvalidInput,
            "native os 層が引数エラーを返しました",
        )
        .with_code(result),
        REML_OS_ERROR_NOT_SUPPORTED => PlatformError::new(
            platform,
            api,
            PlatformErrorKind::Unsupported,
            "native os 層が未対応を返しました",
        )
        .with_code(result),
        REML_OS_ERROR_SYSTEM_FAILURE => {
            let message = last_os_error_message();
            PlatformError::new(
                platform,
                api,
                PlatformErrorKind::SystemFailure,
                if message.is_empty() {
                    "native os 呼び出しが失敗しました".to_string()
                } else {
                    format!("native os 呼び出しが失敗しました: {message}")
                },
            )
            .with_code(result)
        }
        _ => PlatformError::new(
            platform,
            api,
            PlatformErrorKind::SystemFailure,
            "unknown native os result code",
        )
        .with_code(result),
    }
}

/// Returns the latest thread-local OS error message.
fn last_os_error_message() -> String {
    let mut buffer = vec![0_u8; 512];
    let written =
        unsafe { reml_os_last_error_message(buffer.as_mut_ptr().cast::<c_char>(), buffer.len()) };
    if written == 0 {
        return String::new();
    }
    buffer.truncate(written);
    String::from_utf8_lossy(&buffer).to_string()
}

#[repr(C)]
struct ReMlOsFile {
    #[cfg(target_os = "windows")]
    handle: *mut c_void,
    #[cfg(not(target_os = "windows"))]
    fd: c_int,
}

impl ReMlOsFile {
    fn invalid() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self {
                handle: std::ptr::null_mut(),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self { fd: -1 }
        }
    }
}

extern "C" {
    fn reml_os_file_open_read(utf8_path: *const c_char, out_file: *mut ReMlOsFile) -> c_int;
    fn reml_os_file_open_write(
        utf8_path: *const c_char,
        truncate: c_int,
        out_file: *mut ReMlOsFile,
    ) -> c_int;
    fn reml_os_file_read(
        file: *mut ReMlOsFile,
        buffer: *mut c_void,
        buffer_size: usize,
        bytes_read: *mut usize,
    ) -> c_int;
    fn reml_os_file_write(
        file: *mut ReMlOsFile,
        buffer: *const c_void,
        buffer_size: usize,
        bytes_written: *mut usize,
    ) -> c_int;
    fn reml_os_file_write_all(
        file: *mut ReMlOsFile,
        buffer: *const c_void,
        buffer_size: usize,
    ) -> c_int;
    fn reml_os_file_close(file: *mut ReMlOsFile);
    fn reml_os_last_error_message(buffer: *mut c_char, buffer_size: usize) -> usize;
}
