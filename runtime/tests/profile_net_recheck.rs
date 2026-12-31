#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use reml_runtime::capability::{
    CapabilityDescriptor, CapabilityHandle, CapabilityProvider, CapabilityRegistry, IoCapability,
    IoCapabilityMetadata,
};
use reml_runtime::profile_net::{reml_profile_net_tcp_connect_v1, reml_profile_net_tcp_connect_v2};
use reml_runtime::StageId;
use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

const CONNECT_ID: &str = "net.tcp.connect";

unsafe extern "C" {
    fn reml_capture_launch_capabilities_v1() -> u64;
    fn reml_release_launch_capabilities_v1(launch: u64);
    fn reml_adt_payload(value: *mut c_void) -> *mut c_void;
    fn reml_is_ctor_tag(value: *mut c_void, tag: i32) -> bool;
    fn reml_field_access(record: *mut c_void, index: *const c_char) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn dec_ref(value: *mut c_void);
}

/// `NetErrorKind::PermissionDenied`
const PERMISSION_DENIED: i32 = 6;

/// 空の引数で接続し、権限で拒否されたかを返す。
unsafe fn denied(launch: u64) -> bool {
    unsafe {
        let result = reml_profile_net_tcp_connect_v2(null_mut(), null_mut(), launch);
        assert!(reml_is_ctor_tag(result, 1));
        let kind = reml_field_access(reml_adt_payload(result), c"1".as_ptr());
        let denied = reml_is_ctor_tag(kind, PERMISSION_DENIED);
        dec_ref(result);
        denied
    }
}

#[test]
fn connect_rechecks_after_the_registered_provider_changes() {
    let registry = CapabilityRegistry::registry();
    let original = registry.get(CONNECT_ID).unwrap();
    let launch =
        reml_runtime::with_native_launch_capabilities("net.tcp.connect@stable".into(), || unsafe {
            reml_capture_launch_capabilities_v1()
        });
    unsafe {
        assert!(!denied(launch));
        registry.unregister(CONNECT_ID).unwrap();
        assert!(denied(launch));

        let descriptor = CapabilityDescriptor::new(
            CONNECT_ID,
            StageId::Stable,
            ["net"],
            CapabilityProvider::ExternalBridge {
                name: "fixture.bridge.unavailable".into(),
                version: None,
            },
        );
        registry
            .register(CapabilityHandle::Io(IoCapability::new(
                descriptor,
                IoCapabilityMetadata::default(),
            )))
            .unwrap();
        assert!(denied(launch));

        registry.unregister(CONNECT_ID).unwrap();
        registry.register(original).unwrap();
        assert!(!denied(launch));
        let legacy = reml_profile_net_tcp_connect_v1(null_mut(), null_mut());
        assert!(reml_is_ctor_tag(legacy, 1));
        let legacy_kind = reml_field_access(reml_adt_payload(legacy), c"1".as_ptr());
        assert_eq!(reml_unbox_i64(legacy_kind), 6);
        dec_ref(legacy);
        reml_release_launch_capabilities_v1(launch);
    }
}
