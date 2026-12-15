use std::io;
use std::path::PathBuf;

use unicode_normalization::UnicodeNormalization;

const BLOCK: usize = 512;

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub max_entries: usize,
    pub max_expansion_ratio: usize,
    pub max_input_bytes: usize,
    pub max_iterations: usize,
    pub max_output_bytes: usize,
    pub max_path_bytes: usize,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Progress {
    pub checked_entries: usize,
    pub input_bytes: usize,
    pub output_bytes: usize,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    InvalidPath,
    DuplicatePath,
    SymlinkDenied,
    LimitExceeded,
    UnsupportedFormat,
    InvalidValue,
    UnsafeDestination,
    DestinationExists,
    UnsupportedPlatform,
    InvalidArchive,
    ReaderTerminal,
    IoFailure,
    SpecialEntry,
    PermissionDenied,
    UnsupportedReader,
    UnsupportedPolicy,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidPath => "official.archive.invalid_path",
            Self::DuplicatePath => "official.archive.duplicate_path",
            Self::SymlinkDenied => "official.archive.symlink_denied",
            Self::LimitExceeded => "official.archive.limit_exceeded",
            Self::UnsupportedFormat => "official.archive.unsupported_format",
            Self::InvalidValue => "official.archive.invalid_value",
            Self::UnsafeDestination => "official.archive.unsafe_destination",
            Self::DestinationExists => "official.archive.destination_exists",
            Self::UnsupportedPlatform => "official.archive.unsupported_platform",
            Self::InvalidArchive => "official.archive.invalid_archive",
            Self::ReaderTerminal => "official.archive.reader_terminal",
            Self::IoFailure => "official.archive.io_failure",
            Self::SpecialEntry => "official.archive.special_entry",
            Self::PermissionDenied => "official.archive.permission_denied",
            Self::UnsupportedReader => "official.archive.unsupported_reader",
            Self::UnsupportedPolicy => "official.archive.unsupported_policy",
        }
    }
}

pub(super) struct CleanupFailure {
    pub remaining_path: PathBuf,
    pub error: io::Error,
}

pub(super) struct Failure {
    pub kind: Kind,
    pub message: String,
    pub offset: Option<usize>,
    pub entry: Option<String>,
    pub progress: Progress,
    pub limit: Option<&'static str>,
    pub io_code: Option<i32>,
    pub reader_reusable: bool,
    pub cleanup: Option<CleanupFailure>,
}

impl Failure {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            offset: None,
            entry: None,
            progress: Progress::default(),
            limit: None,
            io_code: None,
            reader_reusable: false,
            cleanup: None,
        }
    }

    pub fn limit(name: &'static str) -> Self {
        let mut error = Self::new(Kind::LimitExceeded, "アーカイブの上限を超えました");
        error.limit = Some(name);
        error
    }

    pub fn io(kind: Kind, error: io::Error) -> Self {
        let mut failure = Self::new(kind, error.to_string());
        failure.io_code = error.raw_os_error();
        failure
    }

    pub fn at(mut self, progress: Progress, offset: usize, entry: Option<&str>) -> Self {
        self.progress = progress;
        self.offset = Some(offset);
        self.entry = entry.map(|name| sanitized(name, 256));
        self
    }
}

pub(super) fn sanitized(text: &str, bytes: usize) -> String {
    let mut result = String::new();
    for ch in text.chars() {
        let ch = if ch.is_control() { '\u{fffd}' } else { ch };
        if result.len() + ch.len_utf8() > bytes {
            break;
        }
        result.push(ch);
    }
    result
}

pub(super) struct Entry<'a> {
    pub path: PathBuf,
    pub contents: &'a [u8],
    pub directory: bool,
    pub offset: usize,
}

pub(super) struct Scan<'a> {
    source: &'a [u8],
    limits: Limits,
    offset: usize,
    iterations: usize,
    pub progress: Progress,
}

impl<'a> Scan<'a> {
    pub fn new(source: &'a [u8], limits: Limits) -> Self {
        Self {
            source,
            limits,
            offset: 0,
            iterations: 0,
            progress: Progress::default(),
        }
    }

    pub fn next(&mut self) -> Result<Option<Entry<'a>>, Failure> {
        let offset = self.offset;
        self.next_entry(offset).map_err(|error| {
            if error.offset.is_some() {
                error
            } else {
                error.at(self.progress, offset, None)
            }
        })
    }

    fn next_entry(&mut self, offset: usize) -> Result<Option<Entry<'a>>, Failure> {
        let header = self.block()?;
        if all_zero(header) {
            // POSIXの2ブロック終端と、その後に続くゼロパディングを確認する。
            if !all_zero(self.block()?) {
                return Err(malformed("USTAR終端の第2ブロックが不正です"));
            }
            while self.offset < self.source.len() {
                if !all_zero(self.block()?) {
                    return Err(malformed("USTARの終端の後にデータがあります"));
                }
            }
            return Ok(None);
        }
        if &header[257..263] != b"ustar\0" || &header[263..265] != b"00" {
            return Err(Failure::new(
                Kind::UnsupportedFormat,
                "POSIX USTARのヘッダーが必要です",
            ));
        }
        let checksum: usize = header[..148]
            .iter()
            .chain(&header[156..])
            .map(|byte| usize::from(*byte))
            .sum::<usize>()
            + 8 * usize::from(b' ');
        if octal(&header[148..156])? != checksum {
            return Err(malformed("USTARのヘッダーチェックサムが一致しません"));
        }
        let base = name_field(&header[..100])?;
        let prefix = name_field(&header[345..500])?;
        if base.is_empty() {
            return Err(Failure::new(
                Kind::InvalidPath,
                "アーカイブ内の名前が空です",
            ));
        }
        let raw = if prefix.is_empty() {
            base.to_owned()
        } else {
            format!("{prefix}/{base}")
        };
        self.named_entry(header, &raw, offset)
            .map(Some)
            .map_err(|error| error.at(self.progress, offset, Some(&raw)))
    }

    fn named_entry(
        &mut self,
        header: &[u8],
        raw: &str,
        offset: usize,
    ) -> Result<Entry<'a>, Failure> {
        if self.progress.checked_entries >= self.limits.max_entries {
            return Err(Failure::limit("max_entries"));
        }
        let directory = match header[156] {
            b'0' | 0 => false,
            b'5' => true,
            b'1' | b'2' => {
                return Err(Failure::new(
                    Kind::SymlinkDenied,
                    "リンクの展開を拒否しました",
                ))
            }
            _ => {
                return Err(Failure::new(
                    Kind::SpecialEntry,
                    "通常ファイルとディレクトリを展開できます",
                ))
            }
        };
        let path = normalize(raw, directory, self.limits.max_path_bytes)?;
        let size = octal(&header[124..136])?;
        if directory && size != 0 {
            return Err(malformed("USTARのディレクトリにデータが含まれています"));
        }
        let output = self
            .progress
            .output_bytes
            .checked_add(size)
            .ok_or_else(|| Failure::limit("max_output_bytes"))?;
        if output > self.limits.max_output_bytes {
            return Err(Failure::limit("max_output_bytes"));
        }
        if output as u128 > (self.source.len() as u128) * (self.limits.max_expansion_ratio as u128)
        {
            return Err(Failure::limit("max_expansion_ratio"));
        }
        let contents = self.take(size)?;
        let padding = (BLOCK - size % BLOCK) % BLOCK;
        self.take(padding)?;
        Ok(Entry {
            path,
            contents,
            directory,
            offset,
        })
    }

    fn block(&mut self) -> Result<&'a [u8], Failure> {
        if self.iterations >= self.limits.max_iterations {
            return Err(Failure::limit("max_iterations"));
        }
        self.iterations += 1;
        self.take(BLOCK)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], Failure> {
        let end = self
            .offset
            .checked_add(count)
            .ok_or_else(|| Failure::limit("max_input_bytes"))?;
        if end > self.limits.max_input_bytes {
            return Err(Failure::limit("max_input_bytes"));
        }
        let bytes = self
            .source
            .get(self.offset..end)
            .ok_or_else(|| malformed("USTARの入力が途中で終わりました"))?;
        self.offset = end;
        self.progress.input_bytes = end;
        Ok(bytes)
    }
}

fn normalize(raw: &str, directory: bool, limit: usize) -> Result<PathBuf, Failure> {
    if raw.len() > limit {
        return Err(Failure::limit("max_path_bytes"));
    }
    if raw.contains('\\') || raw.contains(':') || raw.chars().any(char::is_control) {
        return Err(Failure::new(
            Kind::InvalidPath,
            "アーカイブ内のパスが不正です",
        ));
    }
    let raw = if directory {
        raw.strip_suffix('/').unwrap_or(raw)
    } else {
        raw
    };
    let mut path = PathBuf::new();
    for part in raw.split('/') {
        match part {
            "" => {
                return Err(Failure::new(
                    Kind::InvalidPath,
                    "アーカイブ内のパスに空の成分があります",
                ))
            }
            "." => {}
            ".." => {
                if !path.pop() {
                    return Err(Failure::new(
                        Kind::InvalidPath,
                        "アーカイブ内のパスが展開先の外を指します",
                    ));
                }
            }
            _ => {
                let part: String = part.nfc().collect();
                if part.len() > 255 {
                    return Err(Failure::limit("max_path_bytes"));
                }
                path.push(part);
            }
        }
    }
    if path.as_os_str().is_empty() {
        return Err(Failure::new(
            Kind::InvalidPath,
            "アーカイブ内のパスが展開ルートを指します",
        ));
    }
    if path.as_os_str().len() > limit {
        return Err(Failure::limit("max_path_bytes"));
    }
    Ok(path)
}

fn malformed(message: &'static str) -> Failure {
    Failure::new(Kind::InvalidArchive, message)
}

fn all_zero(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

fn name_field(bytes: &[u8]) -> Result<&str, Failure> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    if !all_zero(&bytes[end..]) {
        return Err(Failure::new(
            Kind::InvalidPath,
            "アーカイブ内の名前にNULが含まれています",
        ));
    }
    std::str::from_utf8(&bytes[..end])
        .map_err(|_| Failure::new(Kind::InvalidPath, "アーカイブ内の名前がUTF-8ではありません"))
}

fn octal(bytes: &[u8]) -> Result<usize, Failure> {
    let start = bytes
        .iter()
        .position(|byte| *byte != b' ')
        .unwrap_or(bytes.len());
    let bytes = &bytes[start..];
    let end = bytes
        .iter()
        .position(|byte| matches!(byte, b' ' | 0))
        .unwrap_or(bytes.len());
    if end == 0 || bytes[end..].iter().any(|byte| !matches!(byte, b' ' | 0)) {
        return Err(malformed("USTARの数値フィールドが不正です"));
    }
    bytes[..end].iter().try_fold(0usize, |value, byte| {
        let digit = byte
            .checked_sub(b'0')
            .filter(|digit| *digit < 8)
            .ok_or_else(|| malformed("USTARの数値は8進数で指定します"))?;
        value
            .checked_mul(8)
            .and_then(|value| value.checked_add(usize::from(digit)))
            .ok_or_else(|| malformed("USTARの数値が大きすぎます"))
    })
}
