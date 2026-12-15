//! macOSのImageIOを使ったPNG・JPEGのデコード。

use super::{
    MediaDecoderInfo, MediaError, MediaErrorKind, MediaFormat, MediaFrame, MAX_FRAME_BYTES,
    MAX_INPUT_BYTES,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint,
    CGRect, CGSize,
};
use objc2_core_graphics::{
    kCGColorSpaceSRGB, CGBitmapContextCreate, CGBlendMode, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGImageByteOrderInfo,
};
use std::ffi::c_int;

const HEADER_BYTES: usize = 8;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_END: &[u8] = b"\0\0\0\0IEND\xaeB\x60\x82";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";
const JPEG_END: &[u8] = b"\xff\xd9";

// ImageIOのCreate/Copyは所有参照を返す。CFTypeはImageIO内で型を確定したsourceにだけ使う。
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C-unwind" {
    static kCGImagePropertyPixelWidth: &'static CFString;
    static kCGImagePropertyPixelHeight: &'static CFString;
    static kCGImageSourceShouldCache: &'static CFString;

    fn CGImageSourceCopyTypeIdentifiers() -> Option<CFRetained<CFArray<CFString>>>;
    fn CGImageSourceCreateIncremental(
        options: Option<&CFDictionary<CFString, CFType>>,
    ) -> Option<CFRetained<CFType>>;
    fn CGImageSourceUpdateData(source: &CFType, data: &CFData, final_input: bool);
    fn CGImageSourceGetType(source: &CFType) -> Option<&CFString>;
    fn CGImageSourceGetCount(source: &CFType) -> usize;
    fn CGImageSourceGetStatusAtIndex(source: &CFType, index: usize) -> c_int;
    fn CGImageSourceCopyPropertiesAtIndex(
        source: &CFType,
        index: usize,
        options: Option<&CFDictionary<CFString, CFType>>,
    ) -> Option<CFRetained<CFDictionary<CFString, CFType>>>;
    fn CGImageSourceCreateImageAtIndex(
        source: &CFType,
        index: usize,
        options: Option<&CFDictionary<CFString, CFType>>,
    ) -> Option<CFRetained<CGImage>>;
}

const STATUS_COMPLETE: c_int = 0;
const STATUS_INCOMPLETE: c_int = -1;
const STATUS_READING_HEADER: c_int = -2;
const STATUS_UNEXPECTED_EOF: c_int = -5;

#[derive(Clone, Copy, Debug)]
pub(super) enum Codec {
    Png,
    Jpeg,
}

impl Codec {
    fn uti(self) -> &'static str {
        match self {
            Self::Png => "public.png",
            Self::Jpeg => "public.jpeg",
        }
    }

    fn markers(self) -> (&'static [u8], &'static [u8]) {
        match self {
            Self::Png => (PNG_SIGNATURE, PNG_END),
            Self::Jpeg => (JPEG_SIGNATURE, JPEG_END),
        }
    }
}

pub(super) fn find_decoder(
    format: &MediaFormat,
) -> Result<Option<(MediaDecoderInfo, Codec)>, MediaError> {
    let types = unsafe { CGImageSourceCopyTypeIdentifiers() }.ok_or_else(|| {
        MediaError::new(
            MediaErrorKind::Unavailable,
            "profile.media.unavailable",
            "ImageIOの入力形式を取得できません。",
        )
    })?;
    let (codec, id, name) = match (format.mime_type.as_str(), format.codec.as_str()) {
        ("image/png", "png") => (Codec::Png, "apple-imageio-png", "Apple ImageIO PNG"),
        ("image/jpeg", "jpeg") => (Codec::Jpeg, "apple-imageio-jpeg", "Apple ImageIO JPEG"),
        _ => return Ok(None),
    };
    let identifier = CFString::from_str(codec.uti());
    Ok(types.iter().any(|item| *item == *identifier).then(|| {
        (
            MediaDecoderInfo {
                id: id.into(),
                name: name.into(),
                format: format.clone(),
                codec: format.codec.clone(),
                max_input_bytes: MAX_INPUT_BYTES,
                max_frames_per_call: 1,
            },
            codec,
        )
    }))
}

#[derive(Debug)]
pub(super) struct Decoder {
    codec: Codec,
    pending: Vec<u8>,
    input_limit: usize,
}

impl Decoder {
    pub(super) fn new(codec: Codec, input_limit: usize) -> Self {
        Self {
            codec,
            pending: Vec::new(),
            input_limit,
        }
    }

    fn image(&self, final_input: bool) -> Result<Option<MediaFrame>, MediaError> {
        let (_, terminal) = self.codec.markers();
        if !self.pending.ends_with(terminal) {
            return if final_input {
                Err(invalid_input())
            } else {
                Ok(None)
            };
        }

        let data = CFData::from_bytes(&self.pending);
        // ピクセル数の検査までは、ImageIOの展開済みピクセルのキャッシュを無効にする。
        let no_cache: &CFType = CFBoolean::new(false).as_ref();
        let options =
            CFDictionary::from_slices(&[unsafe { kCGImageSourceShouldCache }], &[no_cache]);
        let source = unsafe { CGImageSourceCreateIncremental(Some(&options)) }
            .ok_or_else(provider_failure)?;
        unsafe { CGImageSourceUpdateData(&source, &data, final_input) };
        match unsafe { CGImageSourceGetStatusAtIndex(&source, 0) } {
            STATUS_COMPLETE => {}
            STATUS_INCOMPLETE | STATUS_READING_HEADER | STATUS_UNEXPECTED_EOF if !final_input => {
                return Ok(None);
            }
            _ => return Err(invalid_input()),
        }

        let identifier = CFString::from_str(self.codec.uti());
        if unsafe { CGImageSourceGetType(&source) } != Some(&*identifier)
            || unsafe { CGImageSourceGetCount(&source) } != 1
        {
            return Err(invalid_input());
        }
        let properties = unsafe { CGImageSourceCopyPropertiesAtIndex(&source, 0, Some(&options)) }
            .ok_or_else(invalid_input)?;
        let dimension = |key: &CFString| {
            let value = properties.get(key)?;
            let number = value.downcast_ref::<CFNumber>()?.as_i64()?;
            u32::try_from(number).ok().filter(|&size| size != 0)
        };
        let width = dimension(unsafe { kCGImagePropertyPixelWidth }).ok_or_else(invalid_input)?;
        let height = dimension(unsafe { kCGImagePropertyPixelHeight }).ok_or_else(invalid_input)?;
        let stride = (width as usize).checked_mul(4).ok_or_else(frame_limit)?;
        let size = (height as usize)
            .checked_mul(stride)
            .and_then(|bytes| bytes.checked_add(HEADER_BYTES))
            .filter(|&bytes| bytes <= MAX_FRAME_BYTES)
            .ok_or_else(frame_limit)?;

        let image = unsafe { CGImageSourceCreateImageAtIndex(&source, 0, Some(&options)) }
            .ok_or_else(invalid_input)?;
        if CGImage::width(Some(&image)) != width as usize
            || CGImage::height(Some(&image)) != height as usize
        {
            return Err(invalid_input());
        }

        let color_space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
            .ok_or_else(provider_failure)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(size)
            .map_err(|_| provider_failure())?;
        pixels.extend_from_slice(&width.to_le_bytes());
        pixels.extend_from_slice(&height.to_le_bytes());
        pixels.resize(size, 0);
        let bitmap_info =
            CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0;
        // contextが借りる領域を先に全確保し、contextの解放まで再確保しない。
        let context = unsafe {
            CGBitmapContextCreate(
                pixels[HEADER_BYTES..].as_mut_ptr().cast(),
                width as usize,
                height as usize,
                8,
                stride,
                Some(&color_space),
                bitmap_info,
            )
        }
        .ok_or_else(provider_failure)?;
        CGContext::set_blend_mode(Some(&context), CGBlendMode::Copy);
        let bounds = CGRect::new(
            CGPoint::ZERO,
            CGSize::new(f64::from(width), f64::from(height)),
        );
        CGContext::draw_image(Some(&context), bounds, Some(&image));
        drop(context);
        Ok(Some(MediaFrame {
            format: MediaFormat {
                mime_type: "application/x-reml-rgba8".into(),
                codec: "reml.media.rgba8-premultiplied/1".into(),
            },
            data: pixels,
            timestamp_micros: 0,
            key_frame: true,
        }))
    }
}

impl super::DecodeBackend for Decoder {
    fn decode(&mut self, _: &MediaFormat, input: &[u8]) -> Result<Vec<MediaFrame>, MediaError> {
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let before = self.pending.len();
        if input.len() > self.input_limit - before {
            return Err(super::input_limit());
        }
        self.pending
            .try_reserve(input.len())
            .map_err(|_| provider_failure())?;
        self.pending.extend_from_slice(input);
        let (header, _) = self.codec.markers();
        let prefix = &self.pending[..self.pending.len().min(header.len())];
        let decoded = if header.starts_with(prefix) {
            self.image(false)
        } else {
            Err(invalid_input())
        };
        match decoded {
            Ok(Some(frame)) => {
                self.pending.clear();
                Ok(vec![frame])
            }
            Ok(None) => Ok(Vec::new()),
            Err(error) => {
                self.pending.truncate(before);
                Err(error)
            }
        }
    }

    fn drain(&mut self, emit: &mut dyn FnMut(MediaFrame)) -> Result<(), MediaError> {
        if !self.pending.is_empty() {
            let frame = self.image(true)?.ok_or_else(invalid_input)?;
            emit(frame);
        }
        Ok(())
    }
}

fn invalid_input() -> MediaError {
    MediaError::new(
        MediaErrorKind::InvalidInput,
        "profile.media.invalid_input",
        "指定形式の完全な単一画像を読み取れません。",
    )
}

fn frame_limit() -> MediaError {
    MediaError::new(
        MediaErrorKind::LimitExceeded,
        "profile.media.frame_limit",
        "展開後の画像がフレームの上限を超えています。",
    )
}

fn provider_failure() -> MediaError {
    MediaError::new(
        MediaErrorKind::ProviderFailure,
        "profile.media.provider_failure",
        "ImageIOのデコードに必要な資源を確保できません。",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_media::{decode, decoder_for, decoders_for, finish, DecoderOptions};
    use reml_contracts::stdlib::v3::GraphicsProfileProvider::System;

    const PNG: &[u8] = include_bytes!("../../../tests/fixtures/media-profile-grid.png");
    const JPEG: &[u8] = include_bytes!("../../../tests/fixtures/media-profile-red.jpg");
    const LARGE_PNG: &[u8] = include_bytes!("../../../tests/fixtures/media-profile-large.png");

    fn format(mime_type: &str, codec: &str) -> MediaFormat {
        MediaFormat {
            mime_type: mime_type.into(),
            codec: codec.into(),
        }
    }

    fn options(max_input_bytes: usize) -> DecoderOptions {
        DecoderOptions {
            max_input_bytes,
            max_frames_per_call: 1,
        }
    }

    #[test]
    fn png_buffers_chunks_keeps_accepted_input_after_limit_and_returns_owned_pixels() {
        let png = format("image/png", "png");
        let infos = decoders_for(System, &png).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].id, "apple-imageio-png");
        assert_eq!(infos[0].max_frames_per_call, 1);
        let mut decoder = decoder_for(System, &png, options(PNG.len())).unwrap();
        assert_eq!(
            decode(&mut decoder, b"bad").unwrap_err().kind,
            MediaErrorKind::InvalidInput
        );
        assert!(decode(&mut decoder, &PNG[..8]).unwrap().is_empty());
        assert_eq!(
            decode(&mut decoder, PNG).unwrap_err().code,
            "profile.media.input_limit"
        );
        let mut frames = decode(&mut decoder, &PNG[8..]).unwrap();
        frames.extend(finish(decoder).unwrap());
        assert_eq!(frames.len(), 1);
        assert_eq!(
            frames[0].format,
            format(
                "application/x-reml-rgba8",
                "reml.media.rgba8-premultiplied/1"
            )
        );
        assert_eq!(
            frames[0].data,
            [
                2, 0, 0, 0, 2, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 128, 128,
                0, 128,
            ]
        );
        assert_eq!(frames[0].timestamp_micros, 0);
        assert!(frames[0].key_frame);
    }

    #[test]
    fn jpeg_finalizes_and_unknown_formats_have_no_decoder() {
        let jpeg = format("image/jpeg", "jpeg");
        assert_eq!(
            decoders_for(System, &jpeg).unwrap()[0].id,
            "apple-imageio-jpeg"
        );
        let mut decoder = decoder_for(System, &jpeg, options(JPEG.len())).unwrap();
        let mut frames = decode(&mut decoder, JPEG).unwrap();
        frames.extend(finish(decoder).unwrap());
        assert_eq!(frames.len(), 1);
        assert_eq!(&frames[0].data[..8], &[1, 0, 0, 0, 1, 0, 0, 0]);
        let [red, green, blue, alpha] = frames[0].data[8..] else {
            panic!("1画素のRGBA8を期待");
        };
        assert!(red >= 248 && green <= 8 && blue <= 8 && alpha == 255);
        let gif = format("image/gif", "gif");
        assert!(decoders_for(System, &gif).unwrap().is_empty());
        assert_eq!(
            decoder_for(System, &gif, options(JPEG.len()))
                .unwrap_err()
                .kind,
            MediaErrorKind::Unsupported,
        );
    }

    #[test]
    fn finish_rejects_truncation_and_the_output_limit_is_checked_before_rasterization() {
        let png = format("image/png", "png");
        let mut decoder = decoder_for(System, &png, options(MAX_INPUT_BYTES)).unwrap();
        assert!(decode(&mut decoder, &PNG[..PNG.len() - 1])
            .unwrap()
            .is_empty());
        assert_eq!(
            finish(decoder).unwrap_err().code,
            "profile.media.invalid_input"
        );
        let mut decoder = decoder_for(System, &png, options(MAX_INPUT_BYTES)).unwrap();
        let error = match decode(&mut decoder, LARGE_PNG) {
            Ok(frames) => {
                assert!(frames.is_empty());
                finish(decoder).unwrap_err()
            }
            Err(error) => {
                assert!(finish(decoder).unwrap().is_empty());
                error
            }
        };
        assert_eq!(error.code, "profile.media.frame_limit");
    }

    #[test]
    fn drain_delivers_a_complete_buffered_image() {
        use crate::profile_media::DecodeBackend;

        let mut decoder = Decoder::new(Codec::Png, MAX_INPUT_BYTES);
        decoder.pending.extend_from_slice(PNG);
        let mut frames = Vec::new();
        decoder.drain(&mut |frame| frames.push(frame)).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data.len(), HEADER_BYTES + 16);
    }
}
