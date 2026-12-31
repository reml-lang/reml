//! Tests platform results, rejection behavior, and ownership.
use super::*;

#[cfg(target_os = "macos")]
#[test]
fn platform_mac_foundation_nsstring_bridge_counts_utf16_units() {
    let value = "A🙂";
    let len = unsafe {
        std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len(
            crate::parse::ffi::reml_string_t {
                data: value.as_ptr(),
                length: value.len() as i64,
            },
        )
    };
    assert_eq!(
        len, 3,
        "Foundation NSString UTF-16 length should count surrogate pairs as two units"
    );
}
