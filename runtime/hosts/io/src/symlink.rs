//! シンボリックリンクの検査。メタデータとリンク先の読み出しの失敗を区別する。

use std::fs;

use super::{
    PathBuf, PathSecurityError, PathSecurityErrorKind, PathSecurityResult, SecurityViolationReason,
    StdPathBuf,
};

pub(super) fn read_target(path: &PathBuf) -> PathSecurityResult<Option<StdPathBuf>> {
    let std_path = path.as_std_path();
    let metadata = fs::symlink_metadata(std_path).map_err(|io_err| {
        PathSecurityError::new(
            PathSecurityErrorKind::Io,
            SecurityViolationReason::IoError,
            io_err.to_string(),
        )
        .with_path(path.clone())
    })?;

    if !metadata.file_type().is_symlink() {
        return Ok(None);
    }

    let target = fs::read_link(std_path).map_err(|io_err| {
        PathSecurityError::new(
            PathSecurityErrorKind::SymlinkViolation,
            SecurityViolationReason::SymlinkInspectionFailed,
            io_err.to_string(),
        )
        .with_path(path.clone())
    })?;
    Ok(Some(target))
}
