//! Internal string-based path utilities that apply the path normalization rules.

use crate::text::{self, Str};
use reml_runtime_core::path::{
    ends_with_separator, is_absolute_component, trim_leading_separators, EffectiveStyle,
    PathTextError,
};

use super::{validate_input, PathError, PathErrorKind, PathResult, PathStyle};

/// Normalizes a path string using the specified style.
///
/// Resolves dot components and normalizes separators in the returned string.
///
/// # Examples
///
/// ```
/// # use reml_runtime::path::{normalize_path_str, PathStyle};
/// # use reml_runtime::text::Str;
/// let normalized = normalize_path_str(Str::from("/a/./b/../c"), PathStyle::Posix).unwrap();
/// assert_eq!(normalized.as_str(), "/a/c");
/// ```
///
/// # Errors
///
/// Returns `Err` for invalid input, such as an empty string or text containing a NUL byte.
///
/// # Notes
///
/// - The caller owns the newly allocated string.
/// - The input is borrowed only for the duration of the call.
/// - Windows normalization recognizes UNC paths and drive prefixes.
pub fn normalize_path_str(input: Str<'_>, style: PathStyle) -> PathResult<Str<'static>> {
    let effective = effective_style(style);
    let rendered = reml_runtime_core::path::normalize(input.as_str(), effective)
        .map_err(|error| path_text_error(error, input.as_str()))?;
    text::record_text_mem_copy(rendered.len());
    Ok(Str::owned(rendered))
}

/// Joins and normalizes a list of path strings.
///
/// Skips empty segments and discards the previous result when an absolute path appears.
///
/// # Examples
///
/// ```
/// # use reml_runtime::path::{join_paths_str, PathStyle};
/// # use reml_runtime::text::Str;
/// let parts = [Str::from("/a"), Str::from("b"), Str::from("c")];
/// let joined = join_paths_str(&parts, PathStyle::Posix).unwrap();
/// assert_eq!(joined.as_str(), "/a/b/c");
/// ```
///
/// # Errors
///
/// Returns `Err` when there are no segments or a segment is invalid.
///
/// # Notes
///
/// - The caller owns the newly allocated string.
/// - The input is borrowed only for the duration of the call.
pub fn join_paths_str(parts: &[Str<'_>], style: PathStyle) -> PathResult<Str<'static>> {
    if parts.is_empty() {
        return Err(PathError::new(
            PathErrorKind::Empty,
            "join_paths requires at least one segment",
        ));
    }
    let effective = effective_style(style);
    let mut buffer = String::new();
    let mut has_segment = false;
    for part in parts {
        let raw = part.as_str();
        if raw.is_empty() {
            continue;
        }
        validate_input(raw)?;
        if is_absolute_component(raw, effective) || !has_segment {
            buffer.clear();
            buffer.push_str(raw);
            has_segment = true;
            continue;
        }
        if !buffer.is_empty() && !ends_with_separator(&buffer, effective) {
            buffer.push(effective.separator_char());
        }
        let trimmed = trim_leading_separators(raw, effective);
        buffer.push_str(trimmed);
        has_segment = true;
    }
    if !has_segment {
        return Err(PathError::new(
            PathErrorKind::Empty,
            "join_paths requires at least one non-empty segment",
        ));
    }
    normalize_path_str(Str::from(buffer.as_str()), style)
}

/// Specification alias for `normalize_path_str`.
pub fn normalize_path(input: Str<'_>, style: PathStyle) -> PathResult<Str<'static>> {
    normalize_path_str(input, style)
}

/// Specification alias for `join_paths_str`.
pub fn join_paths(parts: &[Str<'_>], style: PathStyle) -> PathResult<Str<'static>> {
    join_paths_str(parts, style)
}

/// Checks whether a path string is absolute.
///
/// # Examples
///
/// ```
/// # use reml_runtime::path::{is_absolute_str, PathStyle};
/// # use reml_runtime::text::Str;
/// assert!(is_absolute_str(Str::from("/a/b"), PathStyle::Posix));
/// ```
pub fn is_absolute_str(text: Str<'_>, style: PathStyle) -> bool {
    let effective = effective_style(style);
    is_absolute_component(text.as_str(), effective)
}

/// Computes the relative path from the base to the target.
///
/// Returns a relative path for a shared root or a normalized absolute path for different roots.
///
/// # Examples
///
/// ```
/// # use reml_runtime::path::{relative_to, PathStyle};
/// # use reml_runtime::text::Str;
/// let base = Str::from("/a/b");
/// let target = Str::from("/a/c/d");
/// let relative = relative_to(base, target, PathStyle::Posix).unwrap();
/// assert_eq!(relative.as_str(), "../c/d");
/// ```
///
/// # Errors
///
/// Returns `Err` if the input is invalid.
///
/// # Notes
///
/// - The caller owns the newly allocated string.
/// - The input is borrowed only for the duration of the call.
pub fn relative_to(base: Str<'_>, target: Str<'_>, style: PathStyle) -> PathResult<Str<'static>> {
    let rendered = reml_runtime_core::path::relative_to(
        base.as_str(),
        target.as_str(),
        effective_style(style),
    )
    .map_err(|(error, input)| path_text_error(error, input))?;
    text::record_text_mem_copy(rendered.len());
    Ok(Str::owned(rendered))
}

fn effective_style(style: PathStyle) -> EffectiveStyle {
    match style {
        PathStyle::Native => EffectiveStyle::native(),
        PathStyle::Posix => EffectiveStyle::Posix,
        PathStyle::Windows => EffectiveStyle::Windows,
    }
}

fn path_text_error(error: PathTextError, input: &str) -> PathError {
    let kind = match error {
        PathTextError::Empty => PathErrorKind::Empty,
        PathTextError::NullByte => PathErrorKind::NullByte,
        PathTextError::IncompleteUnc => PathErrorKind::InvalidEncoding,
    };
    let error = PathError::new(kind, error.message());
    if input.is_empty() {
        error
    } else {
        error.with_input(input)
    }
}
