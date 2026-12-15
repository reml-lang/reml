//! Implements operations for the `std.platform.system.daemon` facade.
//!
//! Wave C Patch M-1 consolidates `daemonize` and `write_pid_file` in this module.
//! Shares process identity and maps daemon failures into their own stable error kinds.

use std::fs;

use crate::path::PathBuf;

use super::daemon::{DaemonError, DaemonErrorKind, DaemonOptions, DaemonResult};
use super::process::ProcessId;

/// Daemonizes the process.
pub fn daemonize(config: DaemonOptions) -> DaemonResult<()> {
    if config.name.trim().is_empty() {
        return Err(Box::new(DaemonError::new(
            DaemonErrorKind::InvalidConfig,
            "daemon name が空です",
        )));
    }

    if cfg!(target_os = "windows") {
        return Err(Box::new(DaemonError::new(
            DaemonErrorKind::Unsupported,
            "daemonize は windows ターゲットで未対応です",
        )));
    }

    #[cfg(unix)]
    {
        let _ = config;
        Err(Box::new(DaemonError::new(
            DaemonErrorKind::Unsupported,
            "daemonize は process detach 契約が接続されるまで利用できません",
        )))
    }
    #[cfg(not(unix))]
    {
        Err(Box::new(DaemonError::new(
            DaemonErrorKind::Unsupported,
            "daemonize はこのターゲットで未対応です",
        )))
    }
}

/// Writes the PID file.
pub fn write_pid_file(path: PathBuf, pid: ProcessId) -> DaemonResult<()> {
    if pid <= 0 {
        return Err(Box::new(DaemonError::new(
            DaemonErrorKind::InvalidConfig,
            format!("pid が不正です: {pid}"),
        )));
    }

    if cfg!(target_os = "windows") {
        return Err(Box::new(DaemonError::new(
            DaemonErrorKind::Unsupported,
            "write_pid_file は windows ターゲットで未対応です",
        )));
    }

    #[cfg(unix)]
    {
        if let Some(parent) = path.as_std_path().parent() {
            fs::create_dir_all(parent).map_err(|err| {
                Box::new(DaemonError::new(
                    daemon_io_error_kind(&err),
                    format!("pid ファイルの親ディレクトリ作成に失敗しました: {err}"),
                ))
            })?;
        }
        fs::write(path.as_std_path(), format!("{pid}\n")).map_err(|err| {
            Box::new(DaemonError::new(
                daemon_io_error_kind(&err),
                format!("pid ファイル書き込みに失敗しました: {err}"),
            ))
        })?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        Err(Box::new(DaemonError::new(
            DaemonErrorKind::Unsupported,
            "write_pid_file はこのターゲットで未対応です",
        )))
    }
}

fn daemon_io_error_kind(error: &std::io::Error) -> DaemonErrorKind {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        DaemonErrorKind::PermissionDenied
    } else {
        DaemonErrorKind::IoFailure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_denied_maps_to_daemon_error() {
        let error = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert_eq!(
            daemon_io_error_kind(&error),
            DaemonErrorKind::PermissionDenied
        );
    }
}
