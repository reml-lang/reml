//! macOS の ImageIO で PNG と JPEG を展開する。

use super::{pixel_bytes, Error, Format, Image, INVALID_INPUT, PIXEL_BYTES, PROVIDER_FAILURE};
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect,
    CGSize,
};
use objc2_core_graphics::{
    kCGColorSpaceSRGB, CGBitmapContextCreate, CGBlendMode, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGImageByteOrderInfo,
};
use std::ffi::c_int;

// ImageIOのCreate/Copyは所有参照を返す。CFTypeはImageIO内で型を確定したsourceにだけ使う。
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C-unwind" {
    static kCGImagePropertyPixelWidth: &'static CFString;
    static kCGImagePropertyPixelHeight: &'static CFString;
    static kCGImageSourceShouldCache: &'static CFString;

    fn CGImageSourceCreateIncremental(
        options: Option<&CFDictionary<CFString, CFType>>,
    ) -> Option<CFRetained<CFType>>;
    fn CGImageSourceUpdateData(source: &CFType, data: &CFData, final_input: bool);
    fn CGImageSourceGetType(source: &CFType) -> Option<&CFString>;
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

pub(super) fn decode(format: Format, input: &[u8], max_pixels: usize) -> Result<Image, Error> {
    let data = CFData::from_bytes(input);
    // 画素数を確かめるまで、ImageIO に展開済みの画素を持たせない。
    let no_cache: &CFType = CFBoolean::new(false).as_ref();
    let options = CFDictionary::from_slices(&[unsafe { kCGImageSourceShouldCache }], &[no_cache]);
    let source =
        unsafe { CGImageSourceCreateIncremental(Some(&options)) }.ok_or(PROVIDER_FAILURE)?;
    unsafe { CGImageSourceUpdateData(&source, &data, true) };
    let identifier = CFString::from_str(match format {
        Format::Png => "public.png",
        Format::Jpeg => "public.jpeg",
    });
    if unsafe { CGImageSourceGetStatusAtIndex(&source, 0) } != STATUS_COMPLETE
        || unsafe { CGImageSourceGetType(&source) } != Some(&*identifier)
    {
        return Err(INVALID_INPUT);
    }
    let properties = unsafe { CGImageSourceCopyPropertiesAtIndex(&source, 0, Some(&options)) }
        .ok_or(INVALID_INPUT)?;
    let dimension = |key: &CFString| {
        let value = properties.get(key)?;
        let number = value.downcast_ref::<CFNumber>()?.as_i64()?;
        u32::try_from(number).ok().filter(|&size| size != 0)
    };
    let width = dimension(unsafe { kCGImagePropertyPixelWidth }).ok_or(INVALID_INPUT)?;
    let height = dimension(unsafe { kCGImagePropertyPixelHeight }).ok_or(INVALID_INPUT)?;
    let size = pixel_bytes(width, height, max_pixels)?;

    let image = unsafe { CGImageSourceCreateImageAtIndex(&source, 0, Some(&options)) }
        .ok_or(INVALID_INPUT)?;
    if CGImage::width(Some(&image)) != width as usize
        || CGImage::height(Some(&image)) != height as usize
    {
        return Err(INVALID_INPUT);
    }

    let color_space =
        CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).ok_or(PROVIDER_FAILURE)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(size)
        .map_err(|_| PROVIDER_FAILURE)?;
    pixels.resize(size, 0);
    // context は pixels を借りる。context を解放するまで pixels を動かさない。
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width as usize,
            height as usize,
            8,
            width as usize * PIXEL_BYTES,
            Some(&color_space),
            CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .ok_or(PROVIDER_FAILURE)?;
    CGContext::set_blend_mode(Some(&context), CGBlendMode::Copy);
    let bounds = CGRect::new(
        CGPoint::ZERO,
        CGSize::new(f64::from(width), f64::from(height)),
    );
    CGContext::draw_image(Some(&context), bounds, Some(&image));
    drop(context);
    Ok(Image {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{decode, ErrorKind, Image};

    const PNG: &[u8] = include_bytes!("../tests/fixtures/grid.png");
    const JPEG: &[u8] = include_bytes!("../tests/fixtures/red.jpg");
    const LARGE_PNG: &[u8] = include_bytes!("../tests/fixtures/large.png");

    #[test]
    fn png_becomes_rows_of_premultiplied_rgba() {
        assert_eq!(
            decode(PNG, 4),
            Ok(Image {
                width: 2,
                height: 2,
                pixels: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 128, 128, 0, 128],
            })
        );
    }

    #[test]
    fn jpeg_is_detected_from_its_bytes() {
        let image = decode(JPEG, 1).unwrap();
        assert_eq!((image.width, image.height), (1, 1));
        let [red, green, blue, alpha] = image.pixels[..] else {
            panic!("1画素の RGBA");
        };
        assert!(red >= 248 && green <= 8 && blue <= 8 && alpha == 255);
    }

    #[test]
    fn damaged_images_are_rejected_and_trailing_bytes_are_ignored() {
        for (name, input) in [("PNG", PNG), ("JPEG", JPEG)] {
            for length in 8..input.len() {
                assert_eq!(
                    decode(&input[..length], 4).map_err(|error| error.kind),
                    Err(ErrorKind::InvalidInput),
                    "{name} {length}"
                );
            }
            assert_eq!(decode(&[input, b"tail"].concat(), 4), decode(input, 4));
        }
        for index in 8..PNG.len() {
            let mut damaged = PNG.to_vec();
            damaged[index] ^= 0x55;
            assert_eq!(
                decode(&damaged, 4).map_err(|error| error.kind),
                Err(ErrorKind::InvalidInput),
                "PNG {index}"
            );
        }
    }

    #[test]
    fn the_pixel_limit_is_checked_before_rasterization() {
        for (input, limit) in [(PNG, 3), (LARGE_PNG, 4_000_000)] {
            assert_eq!(
                decode(input, limit).unwrap_err().kind,
                ErrorKind::LimitExceeded
            );
        }
    }
}
