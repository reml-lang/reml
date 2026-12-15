//! Shared tool lookup and two distinct process I/O boundaries.
mod capture;
mod path;
mod status;

pub(super) fn run(environment_key: &str, binary: &str, args: &[String]) -> ! {
    status::run(environment_key, binary, args)
}

pub(super) fn capture(
    environment_key: &str,
    binary: &str,
    args: &[String],
) -> std::process::Output {
    capture::run(environment_key, binary, args)
}

pub(super) fn tool_path(environment_key: &str, binary: &str) -> Option<std::path::PathBuf> {
    path::resolve(environment_key, binary)
}
