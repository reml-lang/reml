//! Configures left-recursion logging, defers formatting, and borrows metadata labels. The parent OnceLock owns the shared cache.
use super::{env, OnceLock, ParseMetaRegistry, ParserId};

pub(super) fn enabled(cache: &OnceLock<bool>) -> bool {
    *cache.get_or_init(|| {
        let value = env::var("REML_LEFT_RECURSION_LOG").unwrap_or_default();
        matches!(
            value.as_str(),
            "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
        )
    })
}

pub(super) fn emit<F>(enabled: bool, message: F)
where
    F: FnOnce() -> String,
{
    if enabled {
        eprintln!("{}", message());
    }
}

pub(super) fn meta_label(registry: &ParseMetaRegistry, id: ParserId) -> String {
    registry
        .get(id)
        .map(|meta| format!(" name={} kind={:?}", meta.name, meta.kind))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
