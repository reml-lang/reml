//! Minimal Rust-only process API; Reml programs use `std.os.process`.

use std::process::Command;

use crate::platform::process::{posix_legacy_exit_code, PlatformChild};
use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const POSIX_LAYER: &str = "platform.posix";
const API_PROCESS_SPAWN: &str = "std.platform.posix.process.spawn";
const API_PROCESS_WAIT: &str = "std.platform.posix.process.wait";
const API_PROCESS_KILL: &str = "std.platform.posix.process.kill";
const CAP_POSIX_PROCESS_SPAWN: &str = "platform.posix.process.spawn";
const CAP_POSIX_PROCESS_WAIT: &str = "platform.posix.process.wait";
const CAP_POSIX_PROCESS_KILL: &str = "platform.posix.process.kill";

#[derive(Debug)]
/// POSIX child process handle.
pub struct PosixProcess {
    child: PlatformChild,
    waited: bool,
}

impl PosixProcess {
    /// Returns the child process ID.
    pub fn pid(&self) -> u32 {
        self.child.pid().unwrap_or_default()
    }

    /// Waits for the child to exit and returns its exit code.
    pub fn wait(&mut self) -> PlatformResult<i32> {
        guard_wait()?;
        if self.waited {
            return Err(PlatformError::new(
                POSIX_LAYER,
                API_PROCESS_WAIT,
                PlatformErrorKind::InvalidInput,
                "すでに wait 済みのプロセスです",
            ));
        }
        let status = self.child.wait().map_err(|err| {
            PlatformError::new(
                POSIX_LAYER,
                API_PROCESS_WAIT,
                PlatformErrorKind::SystemFailure,
                format!("process wait に失敗しました: {err}"),
            )
        })?;
        self.waited = true;
        Ok(posix_legacy_exit_code(status))
    }

    /// Terminates the child process.
    pub fn kill(&mut self) -> PlatformResult<()> {
        guard_kill()?;
        if self.child.pid().is_none() {
            return Err(PlatformError::new(
                POSIX_LAYER,
                API_PROCESS_KILL,
                PlatformErrorKind::InvalidInput,
                "すでに終了済みのプロセスです",
            ));
        }
        self.child.kill().map_err(|err| {
            PlatformError::new(
                POSIX_LAYER,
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

pub(crate) fn guard_wait() -> PlatformResult<()> {
    guard_platform_capability(CAP_POSIX_PROCESS_WAIT, API_PROCESS_WAIT, POSIX_LAYER)?;
    ensure_posix_target(API_PROCESS_WAIT)
}

pub(crate) fn guard_kill() -> PlatformResult<()> {
    guard_platform_capability(CAP_POSIX_PROCESS_KILL, API_PROCESS_KILL, POSIX_LAYER)?;
    ensure_posix_target(API_PROCESS_KILL)
}

/// Starts a child process.
pub fn spawn(program: &str, args: &[&str]) -> PlatformResult<PosixProcess> {
    guard_platform_capability(CAP_POSIX_PROCESS_SPAWN, API_PROCESS_SPAWN, POSIX_LAYER)?;
    ensure_posix_target(API_PROCESS_SPAWN)?;
    if program.is_empty() {
        return Err(PlatformError::new(
            POSIX_LAYER,
            API_PROCESS_SPAWN,
            PlatformErrorKind::InvalidInput,
            "program が空文字です",
        ));
    }
    let mut command = Command::new(program);
    command.args(args);
    let child = PlatformChild::spawn(&mut command).map_err(|err| {
        PlatformError::new(
            POSIX_LAYER,
            API_PROCESS_SPAWN,
            PlatformErrorKind::SystemFailure,
            format!("process spawn に失敗しました: {err}"),
        )
    })?;
    Ok(PosixProcess {
        child,
        waited: false,
    })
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
        "std.platform.posix.process は unix ターゲットでのみ利用できます",
    ))
}
