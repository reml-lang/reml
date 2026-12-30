//! Owns the cache, prepares the directory request, selects the action, and lends the cache to it.
mod arguments;
mod inspect;
mod prune;
use super::fail;
use reml_execution::cache::CompileCache;

pub(super) fn run(args: &[String]) {
    let arguments::Arguments {
        action,
        cache_directory,
        max_age_hours,
        max_bytes,
    } = arguments::parse(args);
    let directory = cache_directory
        .or_else(reml_contracts::cache_root::default_cache_root)
        .unwrap_or_else(|| fail("--cache-dir is required".into()));
    let cache = CompileCache::new(directory);
    match action {
        "inspect" => inspect::run(&cache),
        "prune" => prune::run(&cache, max_age_hours, max_bytes),
        value => fail(format!("unknown cache action: {value}")),
    }
}
