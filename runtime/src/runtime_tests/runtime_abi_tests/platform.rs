//! Tests platform results, rejection behavior, and ownership.
use super::*;

pub(super) fn runtime_platform_capability_shims_use_public_set_and_fail_closed_inputs() {
    let known = RuntimeAbiString {
        data: c"clock.monotonic".as_ptr().cast(),
        length: 15,
    };
    let unknown = RuntimeAbiString {
        data: c"target.missing.capability".as_ptr().cast(),
        length: 25,
    };
    assert!(super::super::reml_runtime_has_target_capability(known));
    assert!(!super::super::reml_runtime_has_target_capability(unknown));
    assert!(!super::super::reml_runtime_has_target_capability(
        RuntimeAbiString {
            data: std::ptr::null(),
            length: 1,
        }
    ));
    assert!(!super::super::reml_runtime_has_capability(
        std::ptr::null_mut()
    ));

    let features = super::super::reml_runtime_platform_features();
    let targets = super::super::reml_runtime_target_capabilities();
    let capabilities = super::super::reml_runtime_platform_capabilities();
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(features) },
        super::super::REML_TAG_SET
    );
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(targets) },
        super::super::REML_TAG_SET
    );
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(capabilities) },
        super::super::REML_TAG_SET
    );
    let feature_values =
        unsafe { super::super::runtime_set_values(features) }.expect("feature set");
    assert!(feature_values.iter().any(|value| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(*value).as_deref()
            == Some("clock.monotonic")
    }));
    let target_values =
        unsafe { super::super::runtime_set_values(targets) }.expect("target capability set");
    assert!(target_values.iter().any(|value| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(*value).as_deref()
            == Some("clock.monotonic")
    }));
    assert!(!target_values.iter().any(|value| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(*value).as_deref()
            == Some("runtime.async")
    }));
    let capability_values =
        unsafe { super::super::runtime_set_values(capabilities) }.expect("capability set");
    assert!(capability_values.iter().any(|value| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(*value).as_deref()
            == Some("runtime.async")
    }));

    let variant = super::super::reml_runtime_platform_variant();
    #[cfg(target_os = "macos")]
    assert_eq!(
        crate::capability_abi_decode::capability_abi_string_from_ptr(variant).as_deref(),
        Some("darwin")
    );
    unsafe {
        super::super::dec_ref(features);
        super::super::dec_ref(targets);
        super::super::dec_ref(capabilities);
        if !variant.is_null() {
            super::super::dec_ref(variant);
        }
    }
}

pub(super) fn inspect_abi_platform_info_shim_returns_platform_handle() {
    let info = reml_runtime_platform_info();
    assert!(!info.is_null());
    let info_ref = unsafe { &*(info as *const InspectAbiPlatformInfoHandle) };
    assert!(info_ref.value.os.is_some());
    assert!(info_ref.value.arch.is_some());
    unsafe { reml_runtime_platform_info_release(info) };
}

pub(super) fn metadata_handles_are_shared_owners() {
    let info = reml_runtime_platform_info();
    let borrowed = std::mem::ManuallyDrop::new(unsafe {
        std::sync::Arc::from_raw(info as *const InspectAbiPlatformInfoHandle)
    });
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 1);
    unsafe { reml_runtime_platform_info_retain(info) };
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 2);
    unsafe {
        reml_runtime_platform_info_release(info);
        reml_runtime_platform_info_release(info);
    }

    let caps = reml_runtime_runtime_capabilities();
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(caps) },
        super::super::REML_TAG_SET
    );
    unsafe { reml_std_collections_set_retain(caps) };
    unsafe {
        reml_std_collections_set_release(caps);
        reml_std_collections_set_release(caps);
    }
}

#[cfg(target_os = "macos")]
pub(super) fn platform_mac_foundation_nsstring_bridge_counts_utf16_units() {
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
