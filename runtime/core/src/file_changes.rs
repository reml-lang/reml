use std::io;
use std::path::Path;

pub use platform::AtomicWriter;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Entry {
    Source,
    Destination,
}

#[derive(Debug)]
pub struct ChangeError {
    pub entry: Entry,
    pub cause: io::Error,
}

impl ChangeError {
    pub fn source(cause: io::Error) -> Self {
        Self {
            entry: Entry::Source,
            cause,
        }
    }

    pub fn destination(cause: io::Error) -> Self {
        Self {
            entry: Entry::Destination,
            cause,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Durability {
    VisibilityOnly,
    Sync,
}

#[derive(Debug)]
pub enum AtomicWriteError {
    BeforeReplace(io::Error),
    AfterReplace(io::Error),
}

pub fn copy_file(source: &Path, destination: &Path) -> Result<u64, ChangeError> {
    platform::copy_file(source, destination)
}

pub fn move_path(source: &Path, destination: &Path) -> Result<(), ChangeError> {
    platform::move_path(source, destination)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn rename_noreplace_at(
    source_dir: std::os::fd::BorrowedFd<'_>,
    source: &std::ffi::CStr,
    destination_dir: std::os::fd::BorrowedFd<'_>,
    destination: &std::ffi::CStr,
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    platform::rename_exclusive(
        source_dir.as_raw_fd(),
        source,
        destination_dir.as_raw_fd(),
        destination,
    )
}

pub fn atomic_replace(source: &Path, destination: &Path) -> Result<(), ChangeError> {
    platform::atomic_replace(source, destination)
}

pub fn write_atomic(
    destination: &Path,
    contents: &[u8],
    durability: Durability,
) -> Result<(), AtomicWriteError> {
    platform::write_atomic(destination, contents, durability)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn write_atomic_at(
    directory: &std::fs::File,
    name: &std::ffi::CStr,
    contents: &[u8],
    replace: bool,
) -> io::Result<()> {
    if matches!(name.to_bytes(), b"" | b"." | b"..") || name.to_bytes().contains(&b'/') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a file name",
        ));
    }
    platform::write_at(
        directory,
        name,
        contents,
        Durability::VisibilityOnly,
        replace,
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use super::{AtomicWriteError, ChangeError, Durability};
    use std::collections::hash_map::RandomState;
    use std::ffi::{CStr, CString, OsStr};
    use std::fs::{self, File, Metadata, OpenOptions};
    use std::hash::{BuildHasher, Hasher};
    use std::io::{self, Read, Write};
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, IntoRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    fn invalid(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, message)
    }

    fn same_file(lhs: &Metadata, rhs: &Metadata) -> bool {
        lhs.dev() == rhs.dev() && lhs.ino() == rhs.ino()
    }

    pub(super) fn copy_file(source: &Path, destination: &Path) -> Result<u64, ChangeError> {
        let src = ChangeError::source;
        let dst = ChangeError::destination;

        let mut input = File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(source)
            .map_err(src)?;
        let source_meta = input.metadata().map_err(src)?;
        if !source_meta.is_file() {
            return Err(src(invalid("expected a regular source file")));
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(libc::O_NONBLOCK)
            .open(destination)
            .map_err(dst)?;
        let dest_meta = output.metadata().map_err(dst)?;
        if !dest_meta.is_file() || same_file(&source_meta, &dest_meta) {
            return Err(dst(invalid("expected a distinct regular destination file")));
        }
        output.set_len(0).map_err(dst)?;
        let mut buf = [0; 64 * 1024];
        let mut total = 0;
        loop {
            let count = match input.read(&mut buf) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => result.map_err(src)?,
            };
            if count == 0 {
                break;
            }
            output.write_all(&buf[..count]).map_err(dst)?;
            total += count as u64;
        }
        output
            .set_permissions(source_meta.permissions())
            .map_err(dst)?;
        close_file(output).map_err(dst)?;
        Ok(total)
    }

    pub(super) fn move_path(source: &Path, destination: &Path) -> Result<(), ChangeError> {
        let source = path_cstring(source).map_err(ChangeError::source)?;
        let destination = path_cstring(destination).map_err(ChangeError::destination)?;
        rename_exclusive(libc::AT_FDCWD, &source, libc::AT_FDCWD, &destination)
            .map_err(ChangeError::destination)
    }

    pub(super) fn atomic_replace(source: &Path, destination: &Path) -> Result<(), ChangeError> {
        let source_meta = source.symlink_metadata().map_err(ChangeError::source)?;
        if !source_meta.is_file() {
            return Err(ChangeError::source(invalid(
                "expected a regular source file",
            )));
        }
        match destination.symlink_metadata() {
            Ok(meta) if meta.is_dir() || same_file(&source_meta, &meta) => {
                return Err(ChangeError::destination(invalid(
                    "expected a distinct file destination",
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(ChangeError::destination(error)),
        }
        fs::rename(source, destination).map_err(ChangeError::destination)
    }

    fn path_cstring(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn rename_exclusive(
        source_dir: libc::c_int,
        source: &CStr,
        destination_dir: libc::c_int,
        destination: &CStr,
    ) -> io::Result<()> {
        // SAFETY: 両方のパスは呼び出しの間有効なNUL終端文字列。
        let status = unsafe {
            libc::renameatx_np(
                source_dir,
                source.as_ptr(),
                destination_dir,
                destination.as_ptr(),
                libc::RENAME_EXCL,
            )
        };
        syscall_result(status)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn rename_exclusive(
        source_dir: libc::c_int,
        source: &CStr,
        destination_dir: libc::c_int,
        destination: &CStr,
    ) -> io::Result<()> {
        // SAFETY: renameat2にNUL終端パスと対象ABIの引数を渡す。
        let status = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                source_dir,
                source.as_ptr(),
                destination_dir,
                destination.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        let result = syscall_result(status as libc::c_int);
        result.map_err(|error| {
            if error.raw_os_error() == Some(libc::ENOSYS) {
                io::Error::from(io::ErrorKind::Unsupported)
            } else {
                error
            }
        })
    }

    fn syscall_result(status: libc::c_int) -> io::Result<()> {
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn close_file(file: File) -> io::Result<()> {
        // SAFETY: 所有権を移したFDを一度だけ閉じる。
        syscall_result(unsafe { libc::close(file.into_raw_fd()) })
    }

    struct StagedEntry<D: AsFd> {
        directory: D,
        name: CString,
        replaced: bool,
    }

    impl<D: AsFd> StagedEntry<D> {
        fn create(directory: D, destination: &CStr) -> io::Result<(Self, File)> {
            let seed = RandomState::new();
            let directory_fd = directory.as_fd().as_raw_fd();
            for attempt in 0..128_u32 {
                let mut hash = seed.build_hasher();
                hash.write_u32(attempt);
                let name = CString::new(format!(".reml-write-{:016x}", hash.finish()))
                    .expect("一時ファイル名にNULは含まれない");
                if name.as_c_str() == destination {
                    continue;
                }
                // SAFETY: directoryは有効なFDで、nameはNUL終端。新規作成時のmodeを含む。
                let fd = unsafe {
                    libc::openat(
                        directory_fd,
                        name.as_ptr(),
                        libc::O_WRONLY | libc::O_CLOEXEC | libc::O_CREAT | libc::O_EXCL,
                        0o600 as libc::c_int,
                    )
                };
                if fd >= 0 {
                    // SAFETY: 成功したopenatから新しいFDの所有権を受け取る。
                    let file = unsafe { File::from_raw_fd(fd) };
                    return Ok((
                        Self {
                            directory,
                            name,
                            replaced: false,
                        },
                        file,
                    ));
                }
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
            Err(io::Error::from(io::ErrorKind::AlreadyExists))
        }

        fn replace(&mut self, destination: &CStr) -> io::Result<()> {
            let dir = self.directory.as_fd().as_raw_fd();
            // SAFETY: 2つのNUL終端名を、開いた同じ親ディレクトリを基準に解決する。
            syscall_result(unsafe {
                libc::renameat(dir, self.name.as_ptr(), dir, destination.as_ptr())
            })?;
            self.replaced = true;
            Ok(())
        }

        fn install(&mut self, destination: &CStr) -> io::Result<()> {
            let dir = self.directory.as_fd().as_raw_fd();
            rename_exclusive(dir, &self.name, dir, destination)?;
            self.replaced = true;
            Ok(())
        }
    }

    impl<D: AsFd> Drop for StagedEntry<D> {
        fn drop(&mut self) {
            if !self.replaced {
                // SAFETY: 保持中のFDと、この操作が作成した一時ファイル名を渡す。
                unsafe {
                    libc::unlinkat(self.directory.as_fd().as_raw_fd(), self.name.as_ptr(), 0);
                }
            }
        }
    }

    /// 置換先の親ディレクトリを開いたまま、一時エントリの後始末を管理する。
    pub struct AtomicWriter {
        entry: StagedEntry<File>,
        destination: CString,
    }

    impl AtomicWriter {
        /// 一時エントリと書き込み用のファイルを返す。パスは表示用に使える。
        pub fn prepare(destination: &Path) -> io::Result<(Self, File, PathBuf)> {
            let (parent, destination) = destination_location(destination)?;
            let directory = open_directory(parent)?;
            check_replace_filesystem(&directory, Durability::VisibilityOnly)?;
            let (entry, file) = StagedEntry::create(directory, &destination)?;
            let staged = parent.join(OsStr::from_bytes(entry.name.as_bytes()));
            Ok((Self { entry, destination }, file, staged))
        }

        /// 書き込み用ファイルを正常に閉じた後、一回の rename で置き換える。
        pub fn commit(mut self) -> io::Result<()> {
            self.entry.replace(&self.destination)
        }
    }

    pub(super) fn write_atomic(
        destination: &Path,
        contents: &[u8],
        durability: Durability,
    ) -> Result<(), AtomicWriteError> {
        let directory = replace_contents(destination, contents, durability)
            .map_err(AtomicWriteError::BeforeReplace)?;
        if durability == Durability::Sync {
            sync_directory(&directory).map_err(AtomicWriteError::AfterReplace)?;
        }
        Ok(())
    }

    fn sync_directory(directory: &File) -> io::Result<()> {
        loop {
            // SAFETY: directoryが所有する有効なFDを同期する。
            let result = syscall_result(unsafe { libc::fsync(directory.as_raw_fd()) });
            if !matches!(&result, Err(error) if error.kind() == io::ErrorKind::Interrupted) {
                return result;
            }
        }
    }

    fn replace_contents(
        destination: &Path,
        contents: &[u8],
        durability: Durability,
    ) -> io::Result<File> {
        let (parent, name) = destination_location(destination)?;
        let directory = open_directory(parent)?;
        write_at(&directory, &name, contents, durability, true)?;
        Ok(directory)
    }

    fn destination_location(destination: &Path) -> io::Result<(&Path, CString)> {
        let name = destination
            .as_os_str()
            .as_bytes()
            .rsplit(|&b| b == b'/')
            .next()
            .filter(|bytes| !matches!(*bytes, b"" | b"." | b".."))
            .ok_or_else(|| invalid("expected a destination file name"))?;
        let name = CString::new(name)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Ok((parent, name))
    }

    fn open_directory(parent: &Path) -> io::Result<File> {
        File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY)
            .open(parent)
    }

    pub(super) fn write_at(
        directory: &File,
        name: &CStr,
        contents: &[u8],
        durability: Durability,
        replace: bool,
    ) -> io::Result<()> {
        check_replace_filesystem(directory, durability)?;
        let (mut entry, mut file) = StagedEntry::create(directory, name)?;
        file.write_all(contents)?;
        if durability == Durability::Sync {
            file.sync_all()?;
        }
        close_file(file)?;
        if replace {
            entry.replace(name)
        } else {
            entry.install(name)
        }
    }

    fn check_replace_filesystem(directory: &File, durability: Durability) -> io::Result<()> {
        let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: directoryは有効なFDで、statfsの書き込み領域は呼び出し中有効。
        syscall_result(unsafe { libc::fstatfs(directory.as_raw_fd(), info.as_mut_ptr()) })?;
        // SAFETY: fstatfsが成功した場合だけ結果を読む。
        let info = unsafe { info.assume_init() };
        if atomic_filesystem(&info, durability) {
            Ok(())
        } else {
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }
    }

    #[cfg(target_os = "macos")]
    fn atomic_filesystem(info: &libc::statfs, durability: Durability) -> bool {
        let local = info.f_flags & libc::MNT_LOCAL as u32 != 0;
        // SAFETY: f_fstypenameはfstatfsが返すNUL終端の型名。
        let fs = unsafe { CStr::from_ptr(info.f_fstypename.as_ptr()) };
        local
            && match durability {
                Durability::VisibilityOnly => true,
                Durability::Sync => matches!(fs.to_bytes(), b"apfs" | b"hfs"),
            }
    }

    #[cfg(target_os = "linux")]
    fn atomic_filesystem(info: &libc::statfs, durability: Durability) -> bool {
        // musl と glibc では f_type の符号が異なる。上位ビットは切り捨てない。
        accepts_linux_fs(info.f_type as libc::c_ulong, durability)
    }

    #[cfg(target_os = "linux")]
    fn accepts_linux_fs(kind: libc::c_ulong, durability: Durability) -> bool {
        // Linux の XFS_SUPER_MAGIC は libc の musl 向け定義にない。
        const XFS: libc::c_ulong = 0x5846_5342;
        kind == libc::EXT4_SUPER_MAGIC as libc::c_ulong
            || kind == XFS
            || kind == libc::BTRFS_SUPER_MAGIC as libc::c_ulong
            || (kind == libc::TMPFS_MAGIC as libc::c_ulong
                && durability == Durability::VisibilityOnly)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_replace_preserves_durability_limits() {
        for kind in [0xef53, 0x5846_5342, 0x9123_683e] {
            assert!(accepts_linux_fs(kind, Durability::Sync));
            assert!(accepts_linux_fs(kind, Durability::VisibilityOnly));
        }
        assert!(accepts_linux_fs(0x0102_1994, Durability::VisibilityOnly));
        assert!(!accepts_linux_fs(0x0102_1994, Durability::Sync));
        assert!(!accepts_linux_fs(0, Durability::VisibilityOnly));
        #[cfg(target_pointer_width = "64")]
        assert!(!accepts_linux_fs(0x1_0000_ef53, Durability::Sync));
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod platform {
    use super::{AtomicWriteError, ChangeError, Durability};
    use std::{io, path::Path};

    fn unsupported() -> io::Error {
        io::Error::from(io::ErrorKind::Unsupported)
    }

    pub struct AtomicWriter;

    impl AtomicWriter {
        pub fn prepare(_: &Path) -> io::Result<(Self, std::fs::File, std::path::PathBuf)> {
            Err(unsupported())
        }

        pub fn commit(self) -> io::Result<()> {
            Err(unsupported())
        }
    }

    pub(super) fn copy_file(_: &Path, _: &Path) -> Result<u64, ChangeError> {
        Err(ChangeError::destination(unsupported()))
    }

    pub(super) fn move_path(_: &Path, _: &Path) -> Result<(), ChangeError> {
        Err(ChangeError::destination(unsupported()))
    }

    pub(super) fn atomic_replace(_: &Path, _: &Path) -> Result<(), ChangeError> {
        Err(ChangeError::destination(unsupported()))
    }

    pub(super) fn write_atomic(_: &Path, _: &[u8], _: Durability) -> Result<(), AtomicWriteError> {
        Err(AtomicWriteError::BeforeReplace(unsupported()))
    }
}
