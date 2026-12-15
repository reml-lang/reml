//! 出力先の入口だけを解決する。成果物内のリンクは計測でもたどらない。
use super::TargetDirInfo;
use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
};

fn overrides() -> (Option<PathBuf>, Option<PathBuf>) {
    let path = |key| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    (
        path("CARGO_TARGET_DIR").or_else(|| path("CARGO_BUILD_TARGET_DIR")),
        path("CARGO_BUILD_BUILD_DIR"),
    )
}

pub(super) fn can_clean(path: &Path) -> bool {
    overrides() == (None, None) && path.is_dir() && !path.is_symlink()
}

pub(super) fn measure(roots: Vec<PathBuf>) -> io::Result<Vec<TargetDirInfo>> {
    let (target, build) = overrides();
    measure_paths(roots, target, build)
}

fn measure_paths(
    mut roots: Vec<PathBuf>,
    target: Option<PathBuf>,
    build: Option<PathBuf>,
) -> io::Result<Vec<TargetDirInfo>> {
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    let shared = target.is_some() || build.is_some();
    if let Some(target) = target {
        roots = vec![target];
    }
    roots.extend(build);
    let mut paths = Vec::new();
    for path in roots {
        if path.try_exists()? {
            paths.push((path.canonicalize()?, shared || path.is_symlink(), path));
        }
    }
    // 親と子、同じ実体への複数のリンクを重複計上しない。
    paths.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut parent: Option<PathBuf> = None;
    for (real, protected, path) in paths {
        if parent.as_ref().is_some_and(|p| real.starts_with(p)) {
            continue;
        }
        let bytes = directory_bytes(&real, &mut seen, &[])?;
        parent = Some(real);
        result.push(TargetDirInfo {
            path,
            bytes,
            protected,
        });
    }
    Ok(result)
}

pub(super) fn remaining_bytes(dir: &Path, removed: &[PathBuf]) -> io::Result<u64> {
    directory_bytes(dir, &mut HashSet::new(), removed)
}

#[derive(Default)]
pub(super) struct Usage {
    pub logical: u64,
    #[cfg(unix)]
    pub allocated: u64,
    pub special: bool,
    #[cfg(unix)]
    pub outside_links: u64,
}

fn directory_bytes(
    dir: &Path,
    seen: &mut HashSet<(u64, u64)>,
    removed: &[PathBuf],
) -> io::Result<u64> {
    Ok(measure_directory(dir, seen, |path| removed.iter().any(|p| p == path), true)?.logical)
}

/// 登録済みの子はその出力の計測に任せる。失敗した走査の inode は確定しない。
pub(super) fn measure_directory(
    dir: &Path,
    seen: &mut HashSet<(u64, u64)>,
    skip: impl Fn(&Path) -> bool,
    ignore_vanished: bool,
) -> io::Result<Usage> {
    let mut usage = Usage::default();
    let mut stack = vec![dir.to_owned()];
    #[allow(unused_mut)]
    let mut links = HashSet::<(u64, u64)>::new();
    while let Some(path) = stack.pop() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            // DirEntry::metadata はリンク先を参照しない。
            let meta = match entry.metadata() {
                Err(e) if ignore_vanished && e.kind() == io::ErrorKind::NotFound => continue,
                result => result?,
            };
            if meta.is_dir() {
                let child = entry.path();
                if !skip(&child) {
                    stack.push(child);
                }
            } else if meta.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() > 1 {
                        let key = (meta.dev(), meta.ino());
                        if seen.contains(&key) {
                            continue;
                        }
                        if !links.insert(key) {
                            usage.outside_links = usage.outside_links.saturating_sub(1);
                            continue;
                        }
                        usage.outside_links += meta.nlink() - 1;
                    }
                    usage.allocated += meta.blocks() * 512;
                }
                usage.logical += meta.len();
            } else {
                usage.special = true;
            }
        }
    }
    seen.extend(links);
    Ok(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_outputs_override_crate_defaults_and_count_once() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared");
        let build = shared.join("build");
        fs::create_dir_all(&build).unwrap();
        fs::write(build.join("object"), b"abc").unwrap();
        fs::write(dir.path().join("unrelated"), b"other").unwrap();
        let dirs = measure_paths(vec![dir.path().into()], Some(shared), Some(build)).unwrap();
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].bytes, 3);
        assert!(dirs[0].protected);
        assert!(measure_paths(vec![], Some(dir.path().into()), None)
            .unwrap()
            .is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn removing_one_link_does_not_free_the_binary() {
        let dir = tempfile::tempdir().unwrap();
        let deps = dir.path().join("debug/deps");
        fs::create_dir_all(&deps).unwrap();
        fs::write(deps.join("binary"), b"12345").unwrap();
        fs::hard_link(deps.join("binary"), dir.path().join("binary")).unwrap();
        fs::write(deps.join("other"), b"abc").unwrap();
        let targets = measure_paths(vec![dir.path().into()], None, None).unwrap();
        let info = &targets[0];
        assert_eq!(info.bytes, 8);
        assert_eq!(crate::prune_target_dir(info, true).unwrap(), (1, 3));
        assert!(deps.exists());
        assert_eq!(crate::prune_target_dir(info, false).unwrap(), (1, 3));
        assert!(!deps.exists());
        assert_eq!(remaining_bytes(dir.path(), &[]).unwrap(), 5);
    }

    #[cfg(unix)]
    #[test]
    fn linked_target_is_read_only_and_nested_links_are_ignored() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("external");
        let link = dir.path().join("target");
        fs::create_dir_all(real.join("debug/build")).unwrap();
        fs::write(real.join("binary"), b"12345").unwrap();
        fs::hard_link(real.join("binary"), real.join("alias")).unwrap();
        symlink(dir.path(), real.join("cycle")).unwrap();
        symlink(&real, &link).unwrap();
        assert!(!can_clean(&link));
        let dirs = measure_paths(vec![real, link], None, None).unwrap();
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].bytes, 5);
        assert!(dirs[0].protected);
        assert_eq!(crate::prune_target_dir(&dirs[0], false).unwrap(), (0, 0));
        assert!(dirs[0].path.join("debug/build").exists());
    }
}
