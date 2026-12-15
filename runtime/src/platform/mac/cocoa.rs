//! Minimal API for `std.platform.mac.cocoa`.

use std::ffi::c_void;
use std::os::raw::c_long;

use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime_capability::guard_platform_capability;

const MAC_LAYER: &str = "platform.mac";
const API_STUB: &str = "std.platform.mac.cocoa.stub";
const API_NSSTRING_UTF16_LEN: &str = "std.platform.mac.cocoa.foundation.nsstring_utf16_len";
const CAP_COCOA_FOUNDATION_NSSTRING_LEN: &str = "platform.mac.cocoa.foundation.nsstring.length";

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

type CFAllocatorRef = *const c_void;
type CFStringRef = *const c_void;
type CFIndex = c_long;
type CFStringEncoding = u32;
type Boolean = u8;

/// Returns the UTF-16 code unit count as in `Foundation.NSString`.
pub fn nsstring_utf16_len(value: &str) -> PlatformResult<usize> {
    guard_platform_capability(
        CAP_COCOA_FOUNDATION_NSSTRING_LEN,
        API_NSSTRING_UTF16_LEN,
        MAC_LAYER,
    )?;
    ensure_macos_target(API_NSSTRING_UTF16_LEN)?;

    #[cfg(target_os = "macos")]
    {
        let bytes = value.as_bytes();
        let cf_string = unsafe {
            CFStringCreateWithBytes(
                std::ptr::null::<c_void>() as CFAllocatorRef,
                bytes.as_ptr(),
                bytes.len() as CFIndex,
                K_CF_STRING_ENCODING_UTF8 as CFStringEncoding,
                0 as Boolean,
            )
        };
        if cf_string.is_null() {
            return Err(PlatformError::new(
                MAC_LAYER,
                API_NSSTRING_UTF16_LEN,
                PlatformErrorKind::SystemFailure,
                "CFStringCreateWithBytes が null を返しました",
            ));
        }
        let length = unsafe { CFStringGetLength(cf_string) };
        unsafe {
            CFRelease(cf_string);
        }
        return Ok(length as usize);
    }

    #[allow(unreachable_code)]
    Err(PlatformError::new(
        MAC_LAYER,
        API_NSSTRING_UTF16_LEN,
        PlatformErrorKind::Unsupported,
        "std.platform.mac.cocoa.foundation は macOS ターゲットでのみ利用できます",
    ))
}

/// Compatibility stub for phase D.
pub fn stub() -> PlatformResult<()> {
    Err(PlatformError::new(
        MAC_LAYER,
        API_STUB,
        PlatformErrorKind::Unsupported,
        "std.platform.mac.cocoa はこのターゲットでは未対応です",
    ))
}

/// Returns `Unsupported` outside macOS.
fn ensure_macos_target(api: &'static str) -> PlatformResult<()> {
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    Err(PlatformError::new(
        MAC_LAYER,
        api,
        PlatformErrorKind::Unsupported,
        "std.platform.mac.cocoa.foundation は macOS ターゲットでのみ利用できます",
    ))
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        numBytes: CFIndex,
        encoding: CFStringEncoding,
        isExternalRepresentation: Boolean,
    ) -> CFStringRef;
    fn CFStringGetLength(theString: CFStringRef) -> CFIndex;
    fn CFRelease(cf: *const c_void);
}
