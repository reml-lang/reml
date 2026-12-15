//! Override is terminal even when invalid; then sibling, then compiled repository fallback.
use super::super::executable_name;
use std::path::PathBuf;

pub(super) fn resolve(environment_key: &str, binary: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(environment_key).map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let current = std::env::current_exe().ok()?;
    let sibling = current.with_file_name(executable_name(binary));
    if sibling.is_file() {
        return Some(sibling);
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent()?.parent()?;
    let repository = if binary == "reml_frontend" {
        root.join(format!(
            "compiler/frontend/target/debug/reml_frontend{}",
            std::env::consts::EXE_SUFFIX
        ))
    } else {
        root.join(format!(
            "runtime/target/debug/reml_capability{}",
            std::env::consts::EXE_SUFFIX
        ))
    };
    repository.is_file().then_some(repository)
}
