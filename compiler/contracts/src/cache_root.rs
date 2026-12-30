//! Location shared by the tools that keep results for the next run.

use std::ffi::OsString;
use std::path::PathBuf;

/// Names another cache root. An empty value turns off everything that is kept by default.
pub const CACHE_ROOT_VARIABLE: &str = "REML_CACHE_DIR";

/// Returns `REML_CACHE_DIR`, or `~/.reml/cache` when it is unset.
///
/// `None` means that nothing is kept unless a command names a directory.
pub fn default_cache_root() -> Option<PathBuf> {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    select(
        std::env::var_os(CACHE_ROOT_VARIABLE),
        std::env::var_os(home),
    )
}

/// Directory below a cache root that holds the results of checking modules.
pub fn checked_modules(root: PathBuf) -> PathBuf {
    root.join("incremental").join("frontend")
}

fn select(configured: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    match configured {
        Some(root) => (!root.is_empty()).then(|| root.into()),
        None => home
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .map(|home| home.join(".reml").join("cache")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_wins_and_an_empty_value_keeps_nothing() {
        let home = std::env::temp_dir();
        let some = |text: &str| Some(OsString::from(text));
        assert_eq!(select(some("here"), some("ignored")), Some("here".into()));
        assert_eq!(select(some(""), Some(home.clone().into())), None);
        assert_eq!(
            select(None, Some(home.clone().into())),
            Some(home.join(".reml").join("cache"))
        );
        assert_eq!(select(None, some("relative")), None);
        assert_eq!(select(None, None), None);
    }
}
