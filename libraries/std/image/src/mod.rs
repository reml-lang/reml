//! `std.image` のランタイム。PNG と JPEG を画素に展開する。

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod image_io;
mod structure;

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// 1画素のバイト数。赤、緑、青、アルファの順に並べる。
const PIXEL_BYTES: usize = 4;

/// 展開した画像。画素は上の行から並べ、行の間を空けない。
#[derive(Debug, Eq, PartialEq)]
struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// `ImageErrorKind` のタグ。契約の宣言順と揃える。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
enum ErrorKind {
    #[cfg_attr(all(target_os = "macos", target_arch = "aarch64"), allow(dead_code))]
    Unsupported = 0,
    UnknownFormat = 1,
    InvalidInput = 2,
    InvalidLimit = 3,
    LimitExceeded = 4,
    ProviderFailure = 5,
}

#[derive(Debug, Eq, PartialEq)]
struct Error {
    kind: ErrorKind,
    message: &'static str,
}

impl Error {
    const fn new(kind: ErrorKind, message: &'static str) -> Self {
        Self { kind, message }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Format {
    Png,
    Jpeg,
}

impl Format {
    /// 先頭の目印から形式を決める。
    fn detect(input: &[u8]) -> Option<Self> {
        if input.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if input.starts_with(b"\xff\xd8\xff") {
            Some(Self::Jpeg)
        } else {
            None
        }
    }
}

fn decode(input: &[u8], max_pixels: i64) -> Result<Image, Error> {
    let max_pixels = usize::try_from(max_pixels)
        .ok()
        .filter(|&limit| limit > 0)
        .ok_or(Error::new(
            ErrorKind::InvalidLimit,
            "画素数の上限には1以上の整数を指定してください。",
        ))?;
    let format = Format::detect(input).ok_or(Error::new(
        ErrorKind::UnknownFormat,
        "PNG と JPEG のどちらでもありません。",
    ))?;
    // ImageIO は途中で終わった画像や壊れた PNG も展開し、透明な画素を返す。先に終端まで確かめる。
    let end = match format {
        Format::Png => structure::png_end(input),
        Format::Jpeg => structure::jpeg_end(input),
    }
    .ok_or(INVALID_INPUT)?;
    decode_format(format, &input[..end], max_pixels)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use image_io::decode as decode_format;

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn decode_format(_: Format, _: &[u8], _: usize) -> Result<Image, Error> {
    Err(Error::new(
        ErrorKind::Unsupported,
        "この OS と CPU では画像を展開できません。",
    ))
}

const INVALID_INPUT: Error = Error::new(
    ErrorKind::InvalidInput,
    "画像が壊れているか、途中で終わっています。",
);
const PROVIDER_FAILURE: Error = Error::new(
    ErrorKind::ProviderFailure,
    "画像の展開に必要な資源を確保できません。",
);

/// 画素数の上限を確かめ、画素の領域の大きさを返す。
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    allow(dead_code)
)]
fn pixel_bytes(width: u32, height: u32, max_pixels: usize) -> Result<usize, Error> {
    (width as usize)
        .checked_mul(height as usize)
        .filter(|&pixels| pixels <= max_pixels)
        .and_then(|pixels| pixels.checked_mul(PIXEL_BYTES))
        .ok_or(Error::new(
            ErrorKind::LimitExceeded,
            "画像の画素数が上限を超えています。",
        ))
}

// レコードの欄は契約と同じ名前順に並べる。
fn into_value(result: Result<Image, Error>) -> *mut c_void {
    unsafe {
        match result {
            Ok(image) => {
                crate::ok_result(crate::native_value_ownership::runtime_owned_record(vec![
                    crate::reml_box_i64(i64::from(image.height)),
                    crate::bytes_array_abi::runtime_box_bytes_array(&image.pixels),
                    crate::reml_box_i64(i64::from(image.width)),
                ]))
            }
            Err(error) => crate::reml_result_err_payload(
                crate::native_value_ownership::runtime_owned_record(vec![
                    crate::reml_adt_new(error.kind as i32, std::ptr::null_mut()),
                    crate::runtime_box_string(error.message),
                ]),
            ),
        }
    }
}

#[export_name = "reml_std_image_decode_v1"]
pub extern "C" fn decode_v1(input: *mut c_void, max_pixels: i64) -> *mut c_void {
    let decoded = catch_unwind(AssertUnwindSafe(|| {
        let input = unsafe { crate::net_bytes_from_value(input) }.map_err(|_| PROVIDER_FAILURE)?;
        decode(&input, max_pixels)
    }));
    into_value(decoded.unwrap_or(Err(PROVIDER_FAILURE)))
}

#[cfg(test)]
pub(crate) fn owns(export: &crate::stdlib::GeneratedExpectedExport) -> bool {
    export.symbol == "reml_std_image_decode_v1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_and_format_are_checked_before_decoding() {
        for limit in [0, -1, i64::MIN] {
            assert_eq!(
                decode(b"", limit).unwrap_err().kind,
                ErrorKind::InvalidLimit
            );
        }
        for input in [&b""[..], b"\x89PNG", b"GIF89a", b"\xff\xd8"] {
            assert_eq!(decode(input, 1).unwrap_err().kind, ErrorKind::UnknownFormat);
        }
    }

    #[test]
    fn the_pixel_limit_includes_its_own_value_and_never_overflows() {
        assert_eq!(pixel_bytes(3, 2, 6), Ok(24));
        for (width, height, limit) in [(3, 2, 5), (u32::MAX, u32::MAX, usize::MAX)] {
            assert_eq!(
                pixel_bytes(width, height, limit).unwrap_err().kind,
                ErrorKind::LimitExceeded
            );
        }
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    #[test]
    fn other_targets_report_unsupported() {
        assert_eq!(
            decode(include_bytes!("../tests/fixtures/grid.png"), 4)
                .unwrap_err()
                .kind,
            ErrorKind::Unsupported
        );
    }
}
