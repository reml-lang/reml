use std::collections::HashSet;
use std::ffi::{CStr, CString, OsStr};
use std::fs::File;
use std::io::{self, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, IntoRawFd};
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Component, Path, PathBuf};

use reml_runtime_core::file_changes::rename_noreplace_at;
use reml_runtime_core::rooted_io::DirectoryRoot;

use super::tar::{CleanupFailure, Entry, Failure, Kind, Progress};

pub(super) struct Stage {
    parent: DirectoryRoot,
    root: DirectoryRoot,
    staging_name: CString,
    destination_name: CString,
    staging_path: PathBuf,
    created: Vec<(PathBuf, bool)>,
    directories: HashSet<PathBuf>,
    finished: bool,
}

impl Stage {
    pub fn prepare(destination: &Path) -> Result<Self, Failure> {
        let before_read = |mut error: Failure| {
            error.reader_reusable = true;
            error
        };
        Self::prepare_inner(destination).map_err(before_read)
    }

    fn prepare_inner(destination: &Path) -> Result<Self, Failure> {
        let final_part = destination.components().next_back();
        let Some(Component::Normal(leaf)) = final_part else {
            return Err(Failure::new(Kind::InvalidPath, "展開先の名前が不正です"));
        };
        let destination_name =
            single_name(leaf).map_err(|error| Failure::io(Kind::InvalidPath, error))?;
        let location = destination.parent().unwrap_or_else(|| Path::new("."));
        let parent = DirectoryRoot::open_no_links(location)
            .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        require_private_parent(&parent)
            .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        match stat(&parent, &destination_name) {
            Ok(_) => {
                return Err(Failure::new(
                    Kind::DestinationExists,
                    "展開先は既に存在します",
                ))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Failure::io(Kind::IoFailure, error)),
        }
        let staging_name =
            new_staging_directory(&parent).map_err(|error| Failure::io(Kind::IoFailure, error))?;
        let staging_leaf = OsStr::from_bytes(staging_name.to_bytes());
        let staging_path = location.join(staging_leaf);
        let root = parent.open_directory_entry(staging_leaf).map_err(|error| {
            let mut failure = Failure::io(Kind::UnsafeDestination, error);
            failure.cleanup =
                remove(&parent, &staging_name, true)
                    .err()
                    .map(|error| CleanupFailure {
                        remaining_path: staging_path.clone(),
                        error,
                    });
            failure
        })?;
        let mut stage = Self {
            parent,
            root,
            staging_name,
            destination_name,
            staging_path,
            created: Vec::new(),
            directories: HashSet::new(),
            finished: false,
        };
        // 読み取りを始める前に、実際の展開先と同じマウントで排他的renameを試す。
        if let Err(mut error) = stage.probe() {
            error.cleanup = stage.cleanup().err();
            return Err(error);
        }
        Ok(stage)
    }

    fn probe(&mut self) -> Result<(), Failure> {
        require_private_parent(&self.root).map_err(|e| Failure::io(Kind::UnsafeDestination, e))?;
        let old = c".publish-test";
        let new = c".publish-test-moved";
        make_directory(&self.root, old).map_err(|e| Failure::io(Kind::IoFailure, e))?;
        self.created
            .push((PathBuf::from(OsStr::from_bytes(old.to_bytes())), true));
        rename_noreplace_at(self.root.as_fd(), old, self.root.as_fd(), new)
            .map_err(publish_error)?;
        self.created[0].0 = PathBuf::from(OsStr::from_bytes(new.to_bytes()));
        remove(&self.root, new, true).map_err(|e| Failure::io(Kind::IoFailure, e))?;
        self.created.clear();
        Ok(())
    }

    pub fn write(&mut self, entry: &Entry<'_>, progress: &mut Progress) -> Result<(), Failure> {
        if entry.directory {
            self.ensure_directories(&entry.path)?;
            return Ok(());
        }
        let parent = entry.path.parent().expect("正規化したentry pathの親");
        self.ensure_directories(parent)?;
        let parent = self
            .directory(parent)
            .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        let name = single_name(entry.path.file_name().expect("正規化したentry名"))
            .map_err(|error| Failure::io(Kind::InvalidPath, error))?;
        // SAFETY: nameはNUL終端の1成分。親FDを基準に未作成の通常ファイルを開く。
        let descriptor = unsafe {
            libc::openat(
                parent.as_fd().as_raw_fd(),
                name.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600 as libc::c_uint,
            )
        };
        if descriptor < 0 {
            return Err(staging_entry_error(io::Error::last_os_error()));
        }
        self.created.push((entry.path.clone(), false));
        let mut file = unsafe { File::from_raw_fd(descriptor) };
        let mut remaining = entry.contents;
        while !remaining.is_empty() {
            match file.write(remaining) {
                Ok(0) => {
                    return Err(Failure::io(
                        Kind::IoFailure,
                        io::ErrorKind::WriteZero.into(),
                    ))
                }
                Ok(count) => {
                    progress.output_bytes += count;
                    remaining = &remaining[count..];
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(Failure::io(Kind::IoFailure, error)),
            }
        }
        // SAFETY: Fileから移動したFDを一度だけ閉じる。
        status(unsafe { libc::close(file.into_raw_fd()) })
            .map_err(|error| Failure::io(Kind::IoFailure, error))
    }

    fn ensure_directories(&mut self, directory: &Path) -> Result<(), Failure> {
        let mut path = PathBuf::new();
        let mut opened = self
            .directory(Path::new(""))
            .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        for part in directory.components() {
            let part = part.as_os_str();
            path.push(part);
            if !self.directories.contains(&path) {
                let leaf =
                    single_name(part).map_err(|error| Failure::io(Kind::InvalidPath, error))?;
                make_directory(&opened, &leaf).map_err(staging_entry_error)?;
                self.created.push((path.clone(), true));
                self.directories.insert(path.clone());
            }
            opened = opened
                .open_directory_entry(part)
                .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        }
        Ok(())
    }

    fn directory(&self, path: &Path) -> io::Result<DirectoryRoot> {
        // ステージのFDを複製したディレクトリを起点に、検証済み名前を一つずつ辿る。
        let mut current = self.root.try_clone()?;
        for component in path.components() {
            current = current.open_directory_entry(component.as_os_str())?;
        }
        Ok(current)
    }

    pub fn publish(&mut self) -> Result<(), Failure> {
        self.verify_stage_name()
            .map_err(|error| Failure::io(Kind::UnsafeDestination, error))?;
        rename_noreplace_at(
            self.parent.as_fd(),
            &self.staging_name,
            self.parent.as_fd(),
            &self.destination_name,
        )
        .map_err(publish_error)?;
        self.finished = true;
        Ok(())
    }

    fn verify_stage_name(&self) -> io::Result<()> {
        let current = stat(&self.parent, &self.staging_name)?;
        let original = self.root.directory_metadata()?;
        if current.st_ino as u64 != original.ino() || current.st_dev as u64 != original.dev() {
            return Err(io::Error::other("一時ディレクトリの同一性が失われました"));
        }
        Ok(())
    }

    pub fn cleanup(&mut self) -> Result<(), CleanupFailure> {
        self.finished = true;
        let remaining_path = self.staging_path.clone();
        let failure = |error| CleanupFailure {
            remaining_path: remaining_path.clone(),
            error,
        };
        self.verify_stage_name().map_err(&failure)?;
        let mut first_error = None;
        for (entry, directory) in self.created.iter().rev() {
            let result = (|| {
                let parent = self.directory(entry.parent().expect("作成した成分の親"))?;
                let leaf = single_name(entry.file_name().expect("作成した成分の名前"))?;
                remove(&parent, &leaf, *directory)
            })();
            if let Err(error) = result {
                first_error.get_or_insert(error);
            }
        }
        if let Err(error) = remove(&self.parent, &self.staging_name, true) {
            first_error.get_or_insert(error);
        }
        first_error.map_or(Ok(()), |error| Err(failure(error)))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.cleanup();
        }
    }
}

fn single_name(name: &OsStr) -> io::Result<CString> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.contains(&b'/') || matches!(bytes, b"." | b"..") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(CString::new(bytes)?)
}

fn new_staging_directory(parent: &DirectoryRoot) -> io::Result<CString> {
    for _ in 0..32 {
        let mut random = [0; 16];
        getrandom::getrandom(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
        let name = CString::new(format!(".reml-unpack-{:032x}", u128::from_ne_bytes(random)))?;
        match make_directory(parent, &name) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn require_private_parent(root: &DirectoryRoot) -> io::Result<()> {
    let metadata = root.directory_metadata()?;
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0 {
        return Err(io::Error::other(
            "展開先の親には現在の実行ユーザーだけが書き込める必要があります",
        ));
    }
    require_no_extra_acl(root)
}

#[cfg(target_os = "linux")]
fn require_no_extra_acl(_: &DirectoryRoot) -> io::Result<()> {
    // LinuxのPOSIX ACLにおける追加ユーザーの書き込み許可はgroupのmaskに反映される。
    Ok(())
}

#[cfg(target_os = "macos")]
fn require_no_extra_acl(root: &DirectoryRoot) -> io::Result<()> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn acl_get_fd_np(fd: libc::c_int, ty: libc::c_uint) -> *mut c_void;
        fn acl_get_entry(
            acl: *mut c_void,
            entry: libc::c_int,
            result: *mut *mut c_void,
        ) -> libc::c_int;
        fn acl_free(acl: *mut c_void) -> libc::c_int;
    }
    const ACL_TYPE_EXTENDED: libc::c_uint = 0x100;
    const ACL_FIRST_ENTRY: libc::c_int = 0;
    let acl = unsafe { acl_get_fd_np(root.as_fd().as_raw_fd(), ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        let error = io::Error::last_os_error();
        return if matches!(
            error.raw_os_error(),
            Some(libc::ENOENT) | Some(libc::EOPNOTSUPP)
        ) {
            Ok(())
        } else {
            Err(error)
        };
    }
    let mut entry = std::ptr::null_mut();
    let result = unsafe { acl_get_entry(acl, ACL_FIRST_ENTRY, &mut entry) };
    let error = io::Error::last_os_error();
    unsafe { acl_free(acl) };
    if result == 0 {
        Err(io::Error::other("展開先の親に拡張ACLがあります"))
    } else if error.raw_os_error() == Some(libc::EINVAL) {
        Ok(())
    } else {
        Err(error)
    }
}

fn stat(root: &DirectoryRoot, leaf: &CStr) -> io::Result<libc::stat> {
    let mut metadata = MaybeUninit::uninit();
    // SAFETY: leafはNUL終端、成功時のみstatの出力が初期化される。
    status(unsafe {
        libc::fstatat(
            root.as_fd().as_raw_fd(),
            leaf.as_ptr(),
            metadata.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    })?;
    Ok(unsafe { metadata.assume_init() })
}

fn make_directory(root: &DirectoryRoot, name: &CStr) -> io::Result<()> {
    status(unsafe { libc::mkdirat(root.as_fd().as_raw_fd(), name.as_ptr(), 0o700) })
}

fn remove(root: &DirectoryRoot, name: &CStr, directory: bool) -> io::Result<()> {
    let flags = if directory { libc::AT_REMOVEDIR } else { 0 };
    status(unsafe { libc::unlinkat(root.as_fd().as_raw_fd(), name.as_ptr(), flags) })
}

fn status(status: libc::c_int) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn publish_error(error: io::Error) -> Failure {
    let kind = match error.kind() {
        io::ErrorKind::AlreadyExists => Kind::DestinationExists,
        io::ErrorKind::Unsupported
        | io::ErrorKind::InvalidInput
        | io::ErrorKind::CrossesDevices => Kind::UnsupportedPlatform,
        _ => Kind::IoFailure,
    };
    Failure::io(kind, error)
}

fn staging_entry_error(error: io::Error) -> Failure {
    let kind = if error.kind() == io::ErrorKind::AlreadyExists {
        Kind::DuplicatePath
    } else {
        Kind::IoFailure
    };
    Failure::io(kind, error)
}
