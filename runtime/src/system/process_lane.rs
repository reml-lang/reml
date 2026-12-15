//! Implements operations for the `std.platform.system.process` facade.
//!
//! 所有ハンドルとプラットフォームの子プロセスを接続する。

use std::borrow::Borrow;
use std::sync::{Arc, Mutex};

use crate::platform::process::{exit_status_value, wait_for_exit, PlatformChild};
use crate::platform::{self, PlatformError, PlatformErrorKind};
use crate::runtime::api::guard_capability;
use crate::runtime::Signal;
use crate::stage::{StageId, StageRequirement};

#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::{Duration, Timestamp};
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::{Duration, SystemTime as Timestamp};

use super::process::{
    Command, ExitStatus, ProcessError, ProcessErrorKind, ProcessHandle, ProcessId, ProcessResult,
    SpawnOptions, CAP_PROCESS, EFFECTS_PROCESS, EFFECTS_PROCESS_BLOCKING, EFFECTS_PROCESS_SIGNAL,
};

/// Starts a process.
pub fn spawn(command: Command, options: SpawnOptions) -> ProcessResult<ProcessHandle> {
    ensure_process_capability(EFFECTS_PROCESS)?;

    validate_connected_command_fields(&command)?;
    reject_unsupported_command_fields(&command)?;
    reject_unsupported_spawn_options(&options)?;

    let program = command.program.to_string_lossy().into_owned();
    let args = command
        .args
        .iter()
        .map(std::string::String::as_str)
        .collect::<Vec<_>>();

    let child = if cfg!(unix) {
        let process = platform::posix::process::spawn(program.as_str(), &args).map_err(|err| {
            map_platform_error(
                err,
                ProcessErrorKind::SpawnFailed,
                "platform.system.process.spawn",
            )
        })?;
        process.into_child()
    } else if cfg!(target_os = "windows") {
        let process =
            platform::windows::win32::process_spawn(program.as_str(), &args).map_err(|err| {
                map_platform_error(
                    err,
                    ProcessErrorKind::SpawnFailed,
                    "platform.system.process.spawn",
                )
            })?;
        process.into_child()
    } else {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "このターゲットでは process spawn を利用できません",
        )
        .with_context("platform.system.process.spawn"));
    };

    Ok(ProcessHandle {
        pid: child.pid().map_or(0, ProcessId::from),
        started_at: process_start_timestamp(),
        child: Arc::new(Mutex::new(child)),
    })
}

/// Validates the program and arguments before passing them to the OS bridge.
fn validate_connected_command_fields(command: &Command) -> ProcessResult<()> {
    let program = command.program.to_string_lossy();
    if program.is_empty() {
        return Err(
            ProcessError::new(ProcessErrorKind::SpawnFailed, "program は空にできません")
                .with_context("platform.system.process.spawn"),
        );
    }
    if program.contains('\0') {
        return Err(ProcessError::new(
            ProcessErrorKind::SpawnFailed,
            "program にNUL byteを含めることはできません",
        )
        .with_context("platform.system.process.spawn"));
    }
    if command.args.iter().any(|argument| argument.contains('\0')) {
        return Err(ProcessError::new(
            ProcessErrorKind::SpawnFailed,
            "argvにNUL byteを含めることはできません",
        )
        .with_context("platform.system.process.spawn"));
    }
    Ok(())
}

/// Rejects unsupported command fields before starting a process.
fn reject_unsupported_command_fields(command: &Command) -> ProcessResult<()> {
    if command.cwd.is_some() {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "cwd 指定付き spawn は現在未対応です",
        )
        .with_context("platform.system.process.spawn"));
    }
    if command.env.is_some() {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "env 指定付き spawn は現在未対応です",
        )
        .with_context("platform.system.process.spawn"));
    }
    if command.stdio.is_some() {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "stdio 指定付き platform spawn は現在未対応です",
        )
        .with_context("platform.system.process.spawn"));
    }
    Ok(())
}

/// Waits for a process to exit.
pub fn wait(
    handle: impl Borrow<ProcessHandle>,
    timeout: Option<Duration>,
) -> ProcessResult<ExitStatus> {
    ensure_process_capability(EFFECTS_PROCESS_BLOCKING)?;
    const CONTEXT: &str = "platform.system.process.wait";
    #[cfg(any(feature = "time", feature = "metrics"))]
    let timeout = timeout
        .map(|duration| duration.to_std())
        .transpose()
        .map_err(|error| {
            ProcessError::new(ProcessErrorKind::SpawnFailed, error.to_string())
                .with_context(CONTEXT)
        })?;
    let handle = handle.borrow();
    wait_for_exit(timeout, || handle.child.lock().unwrap().try_wait())
        .map(exit_status_value)
        .map_err(|error| process_io_error(error, CONTEXT))
}

/// Sends a signal to a process.
pub fn kill(handle: impl Borrow<ProcessHandle>, signal: Signal) -> ProcessResult<()> {
    ensure_process_capability(EFFECTS_PROCESS_SIGNAL)?;
    request_process_stop(&mut handle.borrow().child.lock().unwrap(), signal)
}

pub(crate) fn request_process_stop(child: &mut PlatformChild, signal: Signal) -> ProcessResult<()> {
    const CONTEXT: &str = "std.platform.system.process.kill";
    if child
        .try_wait()
        .map_err(|error| process_io_error(error, CONTEXT))?
        .is_some()
    {
        return Err(
            ProcessError::new(ProcessErrorKind::SpawnFailed, "子プロセスは終了済みです")
                .with_context(CONTEXT),
        );
    }
    // 呼び出し側が回収と同じロックを保持している間に、OSへ停止要求を渡す。
    #[cfg(unix)]
    {
        use crate::runtime::SignalErrorKind;
        let pid = child.pid().expect("待機中の子プロセスにはPIDがある");
        crate::system::signal::send(i64::from(pid), signal).map_err(|error| {
            let kind = match error.kind {
                SignalErrorKind::PermissionDenied => ProcessErrorKind::PermissionDenied,
                SignalErrorKind::TimedOut => ProcessErrorKind::TimedOut,
                SignalErrorKind::RuntimeFailure => ProcessErrorKind::TerminatedBySignal,
                SignalErrorKind::Unsupported | SignalErrorKind::InvalidSignal => {
                    ProcessErrorKind::Unsupported
                }
            };
            ProcessError::new(kind, error.message).with_context(CONTEXT)
        })
    }
    #[cfg(windows)]
    {
        match signal {
            0 => Ok(()),
            9 => child
                .kill()
                .map_err(|error| process_io_error(error, CONTEXT)),
            _ => Err(ProcessError::new(
                ProcessErrorKind::Unsupported,
                "このsignalはWindowsで利用できません",
            )
            .with_context(CONTEXT)),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = signal;
        Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "このターゲットではsignalを利用できません",
        )
        .with_context(CONTEXT))
    }
}

pub(crate) fn process_io_error(error: std::io::Error, context: &'static str) -> ProcessError {
    let kind = match error.kind() {
        std::io::ErrorKind::PermissionDenied => ProcessErrorKind::PermissionDenied,
        std::io::ErrorKind::TimedOut => ProcessErrorKind::TimedOut,
        std::io::ErrorKind::Unsupported => ProcessErrorKind::Unsupported,
        _ => ProcessErrorKind::SpawnFailed,
    };
    ProcessError::new(kind, error.to_string()).with_context(context)
}

/// Checks for unsupported spawn options.
fn reject_unsupported_spawn_options(options: &SpawnOptions) -> ProcessResult<()> {
    if options.detach {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "detach=true は現在未対応です",
        )
        .with_context("platform.system.process.spawn"));
    }
    if options.stdin.is_some() || options.stdout.is_some() || options.stderr.is_some() {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "標準入出力リダイレクトは現在未対応です",
        )
        .with_context("platform.system.process.spawn"));
    }
    Ok(())
}

/// Gets the start time, or `None` when time support is disabled.
fn process_start_timestamp() -> Option<Timestamp> {
    None
}

/// Converts a platform error to a `ProcessError`.
fn map_platform_error(
    error: PlatformError,
    fallback_kind: ProcessErrorKind,
    context: &'static str,
) -> ProcessError {
    ProcessError::new(
        map_platform_error_kind(error.kind, error.message.as_str(), fallback_kind),
        error.to_string(),
    )
    .with_context(context)
}

/// Maps the platform error kind to a `ProcessErrorKind`.
fn map_platform_error_kind(
    kind: PlatformErrorKind,
    message: &str,
    fallback_kind: ProcessErrorKind,
) -> ProcessErrorKind {
    match kind {
        PlatformErrorKind::CapabilityDenied | PlatformErrorKind::Unsupported => {
            ProcessErrorKind::Unsupported
        }
        PlatformErrorKind::InvalidInput => fallback_kind,
        PlatformErrorKind::SystemFailure => {
            if message.to_ascii_lowercase().contains("permission denied") {
                ProcessErrorKind::PermissionDenied
            } else {
                fallback_kind
            }
        }
    }
}

/// Checks the capability required for the process operation.
pub(crate) fn ensure_process_capability(required_effects: &[&str]) -> ProcessResult<()> {
    let requirement = StageRequirement::AtLeast(StageId::Experimental);
    guard_capability(CAP_PROCESS, requirement, required_effects)
        .map(|_| ())
        .map_err(|err| {
            ProcessError::new(ProcessErrorKind::Unsupported, err.detail().to_string())
                .with_context(CAP_PROCESS)
        })
}
