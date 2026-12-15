use super::{read_text, Applied, Error, Observation};
use crate::file_changes::write_atomic_at;
use crate::rooted_io::{DirectoryRoot, RootedError, Symlinks};
use std::ffi::{CString, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

fn read_entry(directory: &DirectoryRoot, name: &str) -> Result<Option<String>, Error> {
    match directory.open_under(Path::new(name), Symlinks::Deny) {
        Ok(file) => read_text(file).map(Some),
        Err(RootedError::Io(cause)) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(RootedError::Io(cause)) => Err(Error::io("snapshot.read_failed", cause)),
        Err(error) => Err(Error::new("snapshot.path_invalid", format!("{error:?}"))),
    }
}

pub(super) fn read_current(root: &Path, name: &str) -> Result<Option<String>, Error> {
    match DirectoryRoot::open_no_links(root) {
        Ok(directory) => read_entry(&directory, name),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(cause) => Err(Error::io("snapshot.root_unavailable", cause)),
    }
}

pub(super) fn write_artifact(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let directory = DirectoryRoot::open_no_links(path.parent().unwrap_or(Path::new(".")))?;
    let name = CString::new(path.file_name().unwrap_or(OsStr::new("")).as_bytes())?;
    write_atomic_at(directory.file(), &name, bytes, false)
}

pub(super) fn open_artifact(path: &Path) -> Result<File, Error> {
    let code = "snapshot.artifact_unavailable";
    let absolute = std::path::absolute(path).map_err(|cause| Error::io(code, cause))?;
    let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name()) else {
        return Err(Error::new(code, "expected an artifact file path"));
    };
    let directory = DirectoryRoot::open_no_links(parent).map_err(|cause| Error::io(code, cause))?;
    directory
        .open_under(Path::new(name), Symlinks::Deny)
        .map_err(|cause| Error::new(code, format!("{cause:?}")))
}

pub(super) fn apply_at(
    root: &Path,
    name: &str,
    observation: &Observation,
) -> Result<Applied, Error> {
    let directory = match DirectoryRoot::open_no_links(root) {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound && observation.before.is_none() => {
            DirectoryRoot::create_no_links(root)
        }
        result => result,
    }
    .map_err(|cause| Error::io("snapshot.root_unavailable", cause))?;
    // 同じ保存領域を更新する承認済み操作を、保持中のディレクトリFDで直列化する。
    let locked =
        unsafe { libc::flock(directory.file().as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if locked != 0 {
        return Err(Error::io(
            "snapshot.concurrent_update",
            io::Error::last_os_error(),
        ));
    }
    let current = read_entry(&directory, name)?;
    if current.as_deref() == Some(observation.after.as_str()) {
        return Ok(Applied::AlreadyApplied);
    }
    if current != observation.before {
        return Err(Error::new(
            "snapshot.stale_candidate",
            "snapshot changed since the proposal",
        ));
    }
    let name = CString::new(name)
        .map_err(|cause| Error::new("snapshot.path_invalid", cause.to_string()))?;
    write_atomic_at(
        directory.file(),
        &name,
        observation.after.as_bytes(),
        current.is_some(),
    )
    .map_err(|cause| Error::io("snapshot.apply_failed", cause))?;
    Ok(Applied::Applied)
}
