//! Minimal API for `std.platform.windows.win32`.
//!
//! Phase E provides file open and close and process startup through Kernel32.

use std::fs::{File, OpenOptions};
use std::process::Command;

use crate::platform::process::PlatformChild;
use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const WINDOWS_LAYER: &str = "platform.windows";
const API_STUB: &str = "std.platform.windows.win32.stub";
const API_OPEN_READ: &str = "std.platform.windows.win32.kernel32.open_read";
const API_OPEN_WRITE: &str = "std.platform.windows.win32.kernel32.open_write";
const API_CLOSE: &str = "std.platform.windows.win32.kernel32.close";
const API_PROCESS_SPAWN: &str = "std.platform.windows.win32.kernel32.process_spawn";
const API_PROCESS_WAIT: &str = "std.platform.windows.win32.kernel32.process_wait";
const API_PROCESS_KILL: &str = "std.platform.windows.win32.kernel32.process_kill";

const CAP_WIN32_FILE_OPEN: &str = "platform.windows.kernel32.file.open";
const CAP_WIN32_FILE_CLOSE: &str = "platform.windows.kernel32.file.close";
const CAP_WIN32_PROCESS_SPAWN: &str = "platform.windows.kernel32.process.spawn";
const CAP_WIN32_PROCESS_KILL: &str = "platform.windows.kernel32.process.kill";

#[derive(Debug)]
/// Win32 file handle.
pub struct Kernel32File {
    _file: Option<File>,
}

impl Kernel32File {
    /// Opens a file for reading.
    pub fn open_read(path: &str) -> PlatformResult<Self> {
        guard_platform_capability(CAP_WIN32_FILE_OPEN, API_OPEN_READ, WINDOWS_LAYER)?;
        ensure_windows_target(API_OPEN_READ)?;
        let file = File::open(path).map_err(|err| {
            PlatformError::new(
                WINDOWS_LAYER,
                API_OPEN_READ,
                PlatformErrorKind::SystemFailure,
                format!("file open_read に失敗しました: {err}"),
            )
        })?;
        Ok(Self { _file: Some(file) })
    }

    /// Opens a file for writing.
    pub fn open_write(path: &str, truncate: bool) -> PlatformResult<Self> {
        guard_platform_capability(CAP_WIN32_FILE_OPEN, API_OPEN_WRITE, WINDOWS_LAYER)?;
        ensure_windows_target(API_OPEN_WRITE)?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(truncate)
            .open(path)
            .map_err(|err| {
                PlatformError::new(
                    WINDOWS_LAYER,
                    API_OPEN_WRITE,
                    PlatformErrorKind::SystemFailure,
                    format!("file open_write に失敗しました: {err}"),
                )
            })?;
        Ok(Self { _file: Some(file) })
    }

    /// Closes the file handle.
    pub fn close(&mut self) -> PlatformResult<()> {
        guard_platform_capability(CAP_WIN32_FILE_CLOSE, API_CLOSE, WINDOWS_LAYER)?;
        ensure_windows_target(API_CLOSE)?;
        self._file = None;
        Ok(())
    }
}

#[derive(Debug)]
/// Win32 child process handle.
pub struct Win32Process {
    child: PlatformChild,
    waited: bool,
}

impl Win32Process {
    /// Returns the child process ID.
    pub fn pid(&self) -> u32 {
        self.child.pid().unwrap_or_default()
    }

    /// Waits for the child to exit and returns its exit code.
    pub fn wait(&mut self) -> PlatformResult<i32> {
        ensure_windows_target(API_PROCESS_WAIT)?;
        if self.waited {
            return Err(PlatformError::new(
                WINDOWS_LAYER,
                API_PROCESS_WAIT,
                PlatformErrorKind::InvalidInput,
                "すでに wait 済みのプロセスです",
            ));
        }
        let status = self.child.wait().map_err(|err| {
            PlatformError::new(
                WINDOWS_LAYER,
                API_PROCESS_WAIT,
                PlatformErrorKind::SystemFailure,
                format!("process wait に失敗しました: {err}"),
            )
        })?;
        let code = status.code().unwrap_or_default();
        self.waited = true;
        Ok(code)
    }

    /// Terminates the child process.
    pub fn kill(&mut self) -> PlatformResult<()> {
        guard_platform_capability(CAP_WIN32_PROCESS_KILL, API_PROCESS_KILL, WINDOWS_LAYER)?;
        ensure_windows_target(API_PROCESS_KILL)?;
        if self.child.pid().is_none() {
            return Err(PlatformError::new(
                WINDOWS_LAYER,
                API_PROCESS_KILL,
                PlatformErrorKind::InvalidInput,
                "すでに終了済みのプロセスです",
            ));
        }
        self.child.kill().map_err(|err| {
            PlatformError::new(
                WINDOWS_LAYER,
                API_PROCESS_KILL,
                PlatformErrorKind::SystemFailure,
                format!("process kill に失敗しました: {err}"),
            )
        })?;
        Ok(())
    }

    pub(crate) fn into_child(self) -> PlatformChild {
        self.child
    }
}

/// Minimal Kernel32 process startup API.
pub fn process_spawn(program: &str, args: &[&str]) -> PlatformResult<Win32Process> {
    guard_platform_capability(CAP_WIN32_PROCESS_SPAWN, API_PROCESS_SPAWN, WINDOWS_LAYER)?;
    ensure_windows_target(API_PROCESS_SPAWN)?;
    if program.is_empty() {
        return Err(PlatformError::new(
            WINDOWS_LAYER,
            API_PROCESS_SPAWN,
            PlatformErrorKind::InvalidInput,
            "program が空文字です",
        ));
    }

    let mut command = Command::new(program);
    command.args(args);
    let child = PlatformChild::spawn(&mut command).map_err(|err| {
        PlatformError::new(
            WINDOWS_LAYER,
            API_PROCESS_SPAWN,
            PlatformErrorKind::SystemFailure,
            format!("process spawn に失敗しました: {err}"),
        )
    })?;
    Ok(Win32Process {
        child,
        waited: false,
    })
}

/// Compatibility stub for phase D.
pub fn stub() -> PlatformResult<()> {
    Err(PlatformError::new(
        WINDOWS_LAYER,
        API_STUB,
        PlatformErrorKind::Unsupported,
        "std.platform.windows.win32 はこのターゲットでは未対応です",
    ))
}

/// Returns `Unsupported` outside Windows.
fn ensure_windows_target(api: &'static str) -> PlatformResult<()> {
    if cfg!(target_os = "windows") {
        return Ok(());
    }
    Err(PlatformError::new(
        WINDOWS_LAYER,
        api,
        PlatformErrorKind::Unsupported,
        "std.platform.windows.win32 は windows ターゲットでのみ利用できます",
    ))
}
