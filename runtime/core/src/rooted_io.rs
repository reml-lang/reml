use std::fs::File;
use std::io;
use std::path::{Component, Path};

#[derive(Debug)]
pub enum RootedError {
    OutsideRoot,
    SymlinkForbidden,
    Unsupported,
    Io(io::Error),
}

impl From<io::Error> for RootedError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symlinks {
    Deny,
    AllowWithinRoot,
}

#[derive(Debug)]
pub struct DirectoryRoot(File);

impl DirectoryRoot {
    pub fn open(path: &Path) -> Result<Self, RootedError> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            Ok(Self(
                File::options()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY)
                    .open(path)?,
            ))
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = path;
            Err(RootedError::Unsupported)
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn open_no_links(path: &Path) -> io::Result<Self> {
        Self::walk_no_links(path, false)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn create_no_links(path: &Path) -> io::Result<Self> {
        Self::walk_no_links(path, true)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn walk_no_links(path: &Path, create: bool) -> io::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let base = if path.is_absolute() { "/" } else { "." };
        let mut root = Self(
            File::options()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open(base)?,
        );
        for component in path.components() {
            match component {
                Component::Normal(name) => {
                    root = match root.open_directory_entry(name) {
                        Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                            use std::os::fd::AsRawFd;
                            use std::os::unix::ffi::OsStrExt;
                            let name = std::ffi::CString::new(name.as_bytes())?;
                            // 親FDを基準に作成し、直後の開き直しでもリンクを拒否する。
                            let result =
                                unsafe { libc::mkdirat(root.0.as_raw_fd(), name.as_ptr(), 0o700) };
                            if result != 0 {
                                let error = io::Error::last_os_error();
                                if error.kind() != io::ErrorKind::AlreadyExists {
                                    return Err(error);
                                }
                            }
                            root.open_directory_entry(std::ffi::OsStr::from_bytes(name.to_bytes()))?
                        }
                        result => result?,
                    };
                }
                Component::RootDir | Component::CurDir => {}
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "invalid directory component",
                    ))
                }
            }
        }
        Ok(root)
    }

    /// ディレクトリFDを基準に単一の構成要素を開く。シンボリックリンクを辿らない。
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn open_directory_entry(&self, name: &std::ffi::OsStr) -> io::Result<Self> {
        use std::os::fd::{AsRawFd, FromRawFd};
        use std::os::unix::ffi::OsStrExt;
        let mut parts = Path::new(name).components();
        if !matches!(parts.next(), Some(Component::Normal(part)) if part == name)
            || parts.next().is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a directory entry",
            ));
        }
        let name = std::ffi::CString::new(name.as_bytes())?;
        // SAFETY: nameは単一成分でNUL終端。成功時のみ新しいFDを所有する。
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(unsafe { File::from_raw_fd(fd) }))
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn directory_metadata(&self) -> io::Result<std::fs::Metadata> {
        self.0.metadata()
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn file(&self) -> &File {
        &self.0
    }

    pub fn open_under(&self, child: &Path, symlinks: Symlinks) -> Result<File, RootedError> {
        if child.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(RootedError::OutsideRoot);
        }
        let file = platform::open_under(&self.0, child, symlinks)?;
        if !file.metadata()?.is_file() {
            return Err(
                io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file").into(),
            );
        }
        Ok(file)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl std::os::fd::AsFd for DirectoryRoot {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

/// 最終構成要素に記録されたリンク先の文字列を読む。
pub fn inspect_symlink(path: &Path) -> io::Result<Option<String>> {
    if !path.symlink_metadata()?.file_type().is_symlink() {
        return Ok(None);
    }
    let target = path.read_link()?;
    target
        .into_os_string()
        .into_string()
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "symlink target is not UTF-8"))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod platform {
    use super::{File, Path, RootedError, Symlinks};
    use std::ffi::{CStr, CString};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    const FLAGS: libc::c_int = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK;

    pub(super) fn open_under(
        root: &File,
        child: &Path,
        symlinks: Symlinks,
    ) -> Result<File, RootedError> {
        let child = CString::new(child.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let fd = open_beneath(root.as_raw_fd(), &child, symlinks)?;
        // SAFETY: 成功したopen_beneathから受け取った新しいFDを所有する。
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    #[cfg(target_os = "linux")]
    fn open_beneath(
        root: libc::c_int,
        child: &CStr,
        symlinks: Symlinks,
    ) -> Result<libc::c_int, RootedError> {
        // Linux UAPI include/uapi/linux/openat2.h
        const NO_MAGICLINKS: u64 = 0x02;
        const NO_SYMLINKS: u64 = 0x04;
        const BENEATH: u64 = 0x08;

        #[repr(C)]
        struct OpenHow {
            flags: u64,
            mode: u64,
            resolve: u64,
        }
        let mut resolve = BENEATH | NO_MAGICLINKS;
        if symlinks == Symlinks::Deny {
            resolve |= NO_SYMLINKS;
        }
        let how = OpenHow {
            flags: FLAGS as u64,
            mode: 0,
            resolve,
        };
        // SAFETY: childはNUL終端、howは呼び出し中に有効なLinux ABIの構造体。
        let fd = unsafe {
            libc::syscall(
                libc::SYS_openat2,
                root,
                child.as_ptr(),
                &how,
                std::mem::size_of::<OpenHow>(),
            )
        };
        if fd >= 0 {
            return Ok(fd as libc::c_int);
        }
        match io::Error::last_os_error() {
            error if matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EINVAL)) => {
                Err(RootedError::Unsupported)
            }
            error if error.raw_os_error() == Some(libc::EXDEV) => Err(RootedError::OutsideRoot),
            error if error.raw_os_error() == Some(libc::ELOOP) => {
                Err(RootedError::SymlinkForbidden)
            }
            error => Err(error.into()),
        }
    }

    #[cfg(target_os = "macos")]
    fn open_beneath(
        root: libc::c_int,
        child: &CStr,
        symlinks: Symlinks,
    ) -> Result<libc::c_int, RootedError> {
        // リンク許可時は、ルート外と権限不足の両方がEACCESになる。
        if symlinks == Symlinks::AllowWithinRoot || !darwin_has_resolve_beneath() {
            return Err(RootedError::Unsupported);
        }
        // macOS SDK sys/fcntl.h
        const O_RESOLVE_BENEATH: libc::c_int = 0x0000_1000;
        const O_NOFOLLOW_ANY: libc::c_int = 0x2000_0000;
        // SAFETY: childはNUL終端。O_CREATを指定しないためモード引数は不要。
        let fd = unsafe {
            libc::openat(
                root,
                child.as_ptr(),
                FLAGS | O_RESOLVE_BENEATH | O_NOFOLLOW_ANY,
            )
        };
        if fd >= 0 {
            return Ok(fd);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ELOOP) {
            return Err(RootedError::SymlinkForbidden);
        }
        Err(error.into())
    }

    #[cfg(target_os = "macos")]
    fn darwin_has_resolve_beneath() -> bool {
        let mut info = std::mem::MaybeUninit::<libc::utsname>::uninit();
        // SAFETY: unameに書き込み可能なutsnameを渡し、成功時だけ参照する。
        if unsafe { libc::uname(info.as_mut_ptr()) } != 0 {
            return false;
        }
        let info = unsafe { info.assume_init() };
        // SAFETY: unameが返すreleaseはNUL終端される。
        let release = unsafe { CStr::from_ptr(info.release.as_ptr()) };
        let version = release.to_str().ok().and_then(|release| {
            let mut parts = release.split('.');
            Some((
                parts.next()?.parse::<u32>().ok()?,
                parts.next()?.parse::<u32>().ok()?,
            ))
        });
        version.is_some_and(|version| version >= (24, 6))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use super::{File, Path, RootedError, Symlinks};

    pub(super) fn open_under(_: &File, _: &Path, _: Symlinks) -> Result<File, RootedError> {
        Err(RootedError::Unsupported)
    }
}
