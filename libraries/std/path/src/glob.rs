//! Internal glob pattern expansion.
//!
//! Validates input, checks I/O capabilities for the Reml path facade's glob API,
//! and produces diagnostics for errors.

use glob::{glob_with, GlobError, MatchOptions, PatternError};

use crate::io::{record_io_operation, take_io_effects_snapshot, FsAdapter, IoError};
use crate::text::Str;

use super::{validate_input, PathBuf, PathError, PathErrorKind, PathResult};

/// Match options fixed by the Reml glob implementation.
const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: false,
    require_literal_leading_dot: false,
};
/// Lists paths that match a glob pattern.
///
/// Validates the input, checks I/O capabilities, and returns matching
/// paths as `PathBuf` values.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::glob;
/// use reml_runtime::text::Str;
///
/// let matches = glob(Str::from("tmp/*.log")).expect("glob succeeds");
/// let _ = matches;
/// ```
///
/// # Errors
///
/// - Returns [`PathErrorKind::InvalidPattern`] for an invalid pattern.
/// - Returns [`PathErrorKind::Io`] if I/O capabilities are missing or
///   an I/O error occurs while enumerating matches.
///
/// # Notes
///
/// - The caller owns the returned `Vec<PathBuf>`.
/// - The input is borrowed only for the duration of the call.
/// - `PathBuf` holds no mutable references and can safely be shared between threads.
///
/// The results are sorted lexicographically by `to_string_lossy`.
///
/// See also: [`PathBuf`], [`PathError`], [`PathErrorKind`]
pub fn glob(pattern: Str<'_>) -> PathResult<Vec<PathBuf>> {
    let pattern_str = pattern.as_str();
    validate_input(pattern_str)?;
    let pattern_owned = pattern_str.to_owned();

    record_io_operation(0);
    FsAdapter::global()
        .ensure_read_capability()
        .map_err(|err| {
            let effects = take_io_effects_snapshot();
            path_error_from_io(&pattern_owned, err).with_effects(effects)
        })?;

    record_io_operation(0);
    let paths = glob_with(&pattern_owned, MATCH_OPTIONS).map_err(|err| {
        let effects = take_io_effects_snapshot();
        path_error_from_pattern(&pattern_owned, err).with_effects(effects)
    })?;

    let mut matches: Vec<PathBuf> = Vec::new();
    for entry in paths {
        let path = entry.map_err(|err| {
            let effects = take_io_effects_snapshot();
            path_error_from_glob(&pattern_owned, err).with_effects(effects)
        })?;
        matches.push(PathBuf::from_std(path));
    }
    matches.sort_by(|left, right| left.to_string_lossy().cmp(&right.to_string_lossy()));
    let _ = take_io_effects_snapshot();
    Ok(matches)
}

/// Converts a pattern parsing error to a `PathError`.
fn path_error_from_pattern(pattern: &str, err: PatternError) -> PathError {
    PathError::new(
        PathErrorKind::InvalidPattern,
        format!("invalid glob pattern `{pattern}`: {err}"),
    )
    .with_input(pattern.to_owned())
    .with_glob_pattern(pattern.to_owned())
}

/// Converts an I/O error from glob enumeration to a `PathError`.
fn path_error_from_glob(pattern: &str, err: GlobError) -> PathError {
    let offending_path = err.path().to_string_lossy().into_owned();
    PathError::new(
        PathErrorKind::Io,
        format!(
            "failed to enumerate `{pattern}` at `{offending_path}`: {}",
            err.error()
        ),
    )
    .with_input(pattern.to_owned())
    .with_glob_pattern(pattern.to_owned())
    .with_glob_offending_path(offending_path)
}

/// Converts a missing I/O capability error to a `PathError`.
fn path_error_from_io(pattern: &str, err: IoError) -> PathError {
    PathError::new(
        PathErrorKind::Io,
        format!("glob requires io.fs.read capability: {err}"),
    )
    .with_input(pattern.to_owned())
    .with_glob_pattern(pattern.to_owned())
}
