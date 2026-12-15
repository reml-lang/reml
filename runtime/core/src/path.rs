//! POSIX と Windows のパスを字句規則だけで処理する。

/// 値に保存する具体的なパス形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveStyle {
    /// Uses POSIX separator rules.
    Posix,
    /// Uses Windows separator rules.
    Windows,
}

impl EffectiveStyle {
    /// Returns the style's standard separator.
    pub fn separator_char(self) -> char {
        match self {
            EffectiveStyle::Posix => '/',
            EffectiveStyle::Windows => '\\',
        }
    }

    /// 実行環境の具体的なパス形式を返す。
    pub const fn native() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Posix
        }
    }

    /// Returns the style's alternate separator.
    fn alt_separator_char(self) -> Option<char> {
        match self {
            EffectiveStyle::Posix => None,
            EffectiveStyle::Windows => Some('/'),
        }
    }
}

/// Stores a normalized path with its style and root information.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NormalizedPath {
    /// Path style used for normalization.
    style: EffectiveStyle,
    /// Kind of root.
    root: PathRoot,
    /// Components split at path separators.
    components: Vec<String>,
    /// Whether the path is absolute.
    is_absolute: bool,
}

impl NormalizedPath {
    /// Formats the path using its style.
    fn render(&self) -> String {
        match self.style {
            EffectiveStyle::Posix => self.render_posix(),
            EffectiveStyle::Windows => self.render_windows(),
        }
    }

    /// Formats the path using POSIX syntax.
    fn render_posix(&self) -> String {
        if self.is_absolute {
            if self.components.is_empty() {
                "/".to_string()
            } else {
                let mut out = String::from("/");
                out.push_str(&self.components.join("/"));
                out
            }
        } else if self.components.is_empty() {
            ".".to_string()
        } else {
            self.components.join("/")
        }
    }

    /// Formats the path using Windows syntax.
    fn render_windows(&self) -> String {
        let mut out = String::new();
        match &self.root {
            PathRoot::WindowsDrive { drive, absolute } => {
                out.push(drive.to_ascii_uppercase());
                out.push(':');
                if *absolute {
                    out.push('\\');
                }
            }
            PathRoot::WindowsUnc { server, share } => {
                out.push_str(r"\\");
                out.push_str(server);
                out.push('\\');
                out.push_str(share);
            }
            PathRoot::WindowsRootRelative => {
                out.push('\\');
            }
            PathRoot::None
                if self
                    .components
                    .first()
                    .is_some_and(|part| is_drive_prefix(part)) =>
            {
                out.push_str(".\\");
            }
            PathRoot::Posix | PathRoot::None => {}
        }
        if !self.components.is_empty() {
            if matches!(self.root, PathRoot::WindowsUnc { .. }) {
                out.push('\\');
            }
            for (idx, comp) in self.components.iter().enumerate() {
                if idx > 0 {
                    out.push('\\');
                }
                out.push_str(comp);
            }
        } else if out.is_empty() {
            return ".".to_string();
        }
        out
    }
}

/// Internal classification of path roots.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PathRoot {
    /// Relative path without root information.
    None,
    /// POSIX root `/`.
    Posix,
    /// Windows drive path.
    WindowsDrive { drive: char, absolute: bool },
    /// Windows UNC path.
    WindowsUnc { server: String, share: String },
    /// Windows root-relative path.
    WindowsRootRelative,
}

/// Selects the normalization procedure for the requested style.
fn normalize_internal(value: &str, style: EffectiveStyle) -> Result<NormalizedPath, PathTextError> {
    match style {
        EffectiveStyle::Posix => normalize_posix(value),
        EffectiveStyle::Windows => normalize_windows(value),
    }
}

/// Normalizes a path using POSIX rules.
fn normalize_posix(value: &str) -> Result<NormalizedPath, PathTextError> {
    validate_path_text(value, EffectiveStyle::Posix)?;
    let is_absolute = value.starts_with('/');
    let mut components = Vec::new();
    for component in value.split('/') {
        apply_component(&mut components, component, is_absolute);
    }
    Ok(NormalizedPath {
        style: EffectiveStyle::Posix,
        root: if is_absolute {
            PathRoot::Posix
        } else {
            PathRoot::None
        },
        components,
        is_absolute,
    })
}

/// Normalizes a path using Windows rules.
fn normalize_windows(value: &str) -> Result<NormalizedPath, PathTextError> {
    validate_path_text(value, EffectiveStyle::Windows)?;
    let mut cursor = value;
    let mut root = PathRoot::None;
    let mut is_absolute = false;

    if has_unc_prefix(cursor, EffectiveStyle::Windows) {
        let after = &cursor[2..];
        let (server, rest) = take_component(after);
        let (share, rest_after_share) = take_component(rest);
        root = PathRoot::WindowsUnc {
            server: server.to_string(),
            share: share.to_string(),
        };
        cursor = rest_after_share;
        is_absolute = true;
    } else if is_drive_prefix(cursor) {
        let drive = cursor.chars().next().unwrap().to_ascii_uppercase();
        cursor = &cursor[2..];
        if cursor.starts_with('\\') || cursor.starts_with('/') {
            cursor = trim_leading_separators(cursor, EffectiveStyle::Windows);
            is_absolute = true;
            root = PathRoot::WindowsDrive {
                drive,
                absolute: true,
            };
        } else {
            root = PathRoot::WindowsDrive {
                drive,
                absolute: false,
            };
        }
    } else if cursor.starts_with('\\') || cursor.starts_with('/') {
        cursor = trim_leading_separators(cursor, EffectiveStyle::Windows);
        root = PathRoot::WindowsRootRelative;
        is_absolute = true;
    }

    let mut components = Vec::new();
    if !cursor.is_empty() {
        for component in split_components(cursor, EffectiveStyle::Windows) {
            apply_component(&mut components, component, is_absolute);
        }
    }

    Ok(NormalizedPath {
        style: EffectiveStyle::Windows,
        root,
        components,
        is_absolute,
    })
}

/// Builds a list of components by splitting on separators.
fn split_components(mut input: &str, style: EffectiveStyle) -> Vec<&str> {
    let mut segments = Vec::new();
    while !input.is_empty() {
        input = trim_leading_separators(input, style);
        if input.is_empty() {
            break;
        }
        let (next, rest) = take_until_separator(input, style);
        segments.push(next);
        input = rest;
    }
    segments
}

/// Adds a segment according to the normalization rules.
fn apply_component(components: &mut Vec<String>, segment: &str, is_absolute: bool) {
    if segment.is_empty() || segment == "." {
        return;
    }
    if segment == ".." {
        if let Some(last) = components.last() {
            if last != ".." {
                components.pop();
                return;
            }
        }
        if !is_absolute {
            components.push("..".to_string());
        }
        return;
    }
    components.push(segment.to_string());
}

/// Checks for components that make the string an absolute path.
pub fn is_absolute_component(value: &str, style: EffectiveStyle) -> bool {
    match style {
        EffectiveStyle::Posix => value.starts_with('/'),
        EffectiveStyle::Windows => {
            value.starts_with(r"\\")
                || value.starts_with("//")
                || value.starts_with('\\')
                || value.starts_with('/')
                || (is_drive_prefix(value)
                    && value
                        .chars()
                        .nth(2)
                        .map(|c| is_separator(c, style))
                        .unwrap_or(false))
        }
    }
}

/// Checks whether the path ends with a separator.
pub fn ends_with_separator(value: &str, style: EffectiveStyle) -> bool {
    value
        .chars()
        .next_back()
        .map(|ch| is_separator(ch, style))
        .unwrap_or(false)
}

/// Returns a slice with the leading separators removed.
pub fn trim_leading_separators(mut value: &str, style: EffectiveStyle) -> &str {
    while let Some(ch) = value.chars().next() {
        if is_separator(ch, style) {
            value = &value[ch.len_utf8()..];
        } else {
            break;
        }
    }
    value
}

/// Splits the string at the separator into a prefix and remainder.
fn take_until_separator(value: &str, style: EffectiveStyle) -> (&str, &str) {
    for (idx, ch) in value.char_indices() {
        if is_separator(ch, style) {
            return (&value[..idx], &value[idx..]);
        }
    }
    (value, "")
}

/// Extracts one component from a Windows path.
fn take_component(value: &str) -> (&str, &str) {
    let trimmed = trim_leading_separators(value, EffectiveStyle::Windows);
    if trimmed.is_empty() {
        ("", "")
    } else {
        let (segment, rest) = take_until_separator(trimmed, EffectiveStyle::Windows);
        if rest.is_empty() {
            (segment, "")
        } else {
            (segment, rest)
        }
    }
}

/// Checks for a drive prefix in the form `C:`.
pub fn is_drive_prefix(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
}

/// Checks whether the character is treated as a separator.
pub fn is_separator(ch: char, style: EffectiveStyle) -> bool {
    ch == style.separator_char()
        || style
            .alt_separator_char()
            .map(|alt| ch == alt)
            .unwrap_or(false)
}

/// Counts the shared leading components.
fn shared_prefix_len(base: &NormalizedPath, target: &NormalizedPath) -> usize {
    let max_idx = base.components.len().min(target.components.len());
    let mut shared = 0;
    while shared < max_idx {
        let left = &base.components[shared];
        let right = &target.components[shared];
        let matches = match base.style {
            EffectiveStyle::Posix => left == right,
            EffectiveStyle::Windows => left.eq_ignore_ascii_case(right),
        };
        if matches {
            shared += 1;
        } else {
            break;
        }
    }
    shared
}

fn render_relative(base: &NormalizedPath, target: &NormalizedPath) -> String {
    let shared = shared_prefix_len(base, target);
    let up = base.components.len() - shared;
    let mut components = vec!["..".to_owned(); up];
    components.extend_from_slice(&target.components[shared..]);
    NormalizedPath {
        style: base.style,
        root: PathRoot::None,
        components,
        is_absolute: false,
    }
    .render()
}

/// パス文字列の構築時エラー。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathTextError {
    /// 空文字。
    Empty,
    /// NULを含む文字列。
    NullByte,
    /// サーバー名または共有名が欠けたUNCパス。
    IncompleteUnc,
}

impl PathTextError {
    /// 診断に記録するメッセージ。
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "path must not be empty",
            Self::NullByte => "path contains NUL",
            Self::IncompleteUnc => "UNC path is missing server/share",
        }
    }
}

fn has_unc_prefix(value: &str, style: EffectiveStyle) -> bool {
    style == EffectiveStyle::Windows
        && value
            .as_bytes()
            .get(..2)
            .is_some_and(|prefix| prefix.iter().all(|byte| matches!(byte, b'/' | b'\\')))
}

/// 文字列と形式を検証する。
pub fn validate_path_text(value: &str, style: EffectiveStyle) -> Result<(), PathTextError> {
    if value.is_empty() {
        return Err(PathTextError::Empty);
    }
    if value.contains('\0') {
        return Err(PathTextError::NullByte);
    }
    root_length(value, style)?;
    Ok(())
}

/// rootまたはdrive prefixが占める先頭バイト数。
pub fn root_length(value: &str, style: EffectiveStyle) -> Result<usize, PathTextError> {
    if style == EffectiveStyle::Windows && is_drive_prefix(value) {
        return Ok(if is_absolute_component(value, style) {
            3
        } else {
            2
        });
    }
    if has_unc_prefix(value, style) {
        let (server, rest) = take_component(&value[2..]);
        let (share, rest) = take_component(rest);
        if server.is_empty() || share.is_empty() {
            return Err(PathTextError::IncompleteUnc);
        }
        return Ok(value.len() - rest.len());
    }
    Ok(usize::from(value.starts_with(|ch| is_separator(ch, style))))
}

/// 文字列の形式に従い、字句正規化する。
pub fn normalize(value: &str, style: EffectiveStyle) -> Result<String, PathTextError> {
    Ok(normalize_internal(value, style)?.render())
}

/// 文字列パスの相対化。失敗した場合は、その入力も返す。
pub fn relative_to<'a>(
    base: &'a str,
    target: &'a str,
    effective: EffectiveStyle,
) -> Result<String, (PathTextError, &'a str)> {
    let base_path = normalize_internal(base, effective).map_err(|err| (err, base))?;
    let target_path = normalize_internal(target, effective).map_err(|err| (err, target))?;
    if base_path.root != target_path.root {
        return Ok(target_path.render());
    }
    Ok(render_relative(&base_path, &target_path))
}

/// 二つのパス値の相対化が失敗した理由。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativePathError {
    /// パス文字列が構築条件を満たさない。
    InvalidPath(PathTextError),
    /// 構築時に保持した形式が異なる。
    StyleMismatch,
    /// パスのルートが異なる。
    RootMismatch,
    /// 一方だけが絶対パスである。
    MixedAbsoluteRelative,
    /// 相対化に追加の起点情報が必要である。
    MissingBaseContext,
}

impl RelativePathError {
    /// 公開PathErrorKindのコンストラクター名、ABIタグ、診断メッセージを返す。
    pub fn diagnostic(self) -> (&'static str, i32, &'static str) {
        match self {
            Self::InvalidPath(error) => {
                let (kind, tag) = match error {
                    PathTextError::Empty => ("Empty", 0),
                    PathTextError::NullByte => ("NullByte", 1),
                    PathTextError::IncompleteUnc => ("InvalidEncoding", 2),
                };
                (kind, tag, error.message())
            }
            Self::StyleMismatch => (
                "StyleMismatch",
                6,
                "relative_to requires matching path styles",
            ),
            Self::RootMismatch => (
                "RootMismatch",
                7,
                "relative_to requires matching path roots",
            ),
            Self::MixedAbsoluteRelative => (
                "MixedAbsoluteRelative",
                8,
                "relative_to requires two absolute or two relative paths",
            ),
            Self::MissingBaseContext => (
                "MissingBaseContext",
                9,
                "relative_to requires additional information about the base directory or drive",
            ),
        }
    }
}

/// 値が保持する形式で相対化し、成功時には基準ディレクトリからの相対パスを返す。
pub fn relative_path<'a>(
    (base, style): (&'a str, EffectiveStyle),
    (target, target_style): (&'a str, EffectiveStyle),
) -> Result<String, (RelativePathError, &'a str)> {
    use RelativePathError::*;

    if style != target_style {
        return Err((StyleMismatch, target));
    }
    let base_path = normalize_internal(base, style).map_err(|error| (InvalidPath(error), base))?;
    let target_path =
        normalize_internal(target, style).map_err(|error| (InvalidPath(error), target))?;
    if base_path.is_absolute != target_path.is_absolute {
        return Err((MixedAbsoluteRelative, target));
    }
    match (&base_path.root, &target_path.root) {
        (left, right) if left == right => {}
        (
            PathRoot::WindowsUnc {
                server: left_server,
                share: left_share,
            },
            PathRoot::WindowsUnc {
                server: right_server,
                share: right_share,
            },
        ) if left_server.eq_ignore_ascii_case(right_server)
            && left_share.eq_ignore_ascii_case(right_share) => {}
        (PathRoot::WindowsRootRelative, _)
        | (_, PathRoot::WindowsRootRelative)
        | (
            PathRoot::None,
            PathRoot::WindowsDrive {
                absolute: false, ..
            },
        )
        | (
            PathRoot::WindowsDrive {
                absolute: false, ..
            },
            PathRoot::None,
        ) => {
            return Err((MissingBaseContext, target));
        }
        _ => return Err((RootMismatch, target)),
    }

    let parent_depth = |path: &NormalizedPath| {
        path.components
            .iter()
            .take_while(|part| *part == "..")
            .count()
    };
    if parent_depth(&base_path) > parent_depth(&target_path) {
        return Err((MissingBaseContext, base));
    }
    Ok(render_relative(&base_path, &target_path))
}
