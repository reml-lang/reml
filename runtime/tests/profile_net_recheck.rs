#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use reml_runtime::capability::{
    CapabilityDescriptor, CapabilityHandle, CapabilityProvider, CapabilityRegistry, IoCapability,
    IoCapabilityMetadata,
};
use reml_runtime::profile_net::{reml_profile_net_tcp_connect_v1, reml_profile_net_tcp_connect_v2};
use reml_runtime::StageId;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;

const CONNECT_ID: &str = "net.tcp.connect";

#[repr(C)]
struct NativeString {
    data: *const c_char,
    length: i64,
}

unsafe extern "C" {
    fn reml_capture_launch_capabilities_v1() -> u64;
    fn reml_release_launch_capabilities_v1(launch: u64);
    fn reml_std_system_runtime_check_capability_v1(
        id: *mut c_void,
        stage: *mut c_void,
        target: *mut c_void,
        launch: u64,
    ) -> *mut c_void;
    fn reml_box_string(value: NativeString) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_adt_payload(value: *mut c_void) -> *mut c_void;
    fn reml_is_ctor_tag(value: *mut c_void, tag: i32) -> bool;
    fn reml_field_access(record: *mut c_void, index: *const c_char) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn dec_ref(value: *mut c_void);
}

fn boxed_text(value: &CStr) -> *mut c_void {
    unsafe {
        reml_box_string(NativeString {
            data: value.as_ptr(),
            length: value.to_bytes().len() as i64,
        })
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
        let id = boxed_text(c"net.tcp.connect");
        let stable = reml_adt_new(2, null_mut());
        let native = boxed_text(c"native");
        let before = reml_std_system_runtime_check_capability_v1(id, stable, native, launch);
        assert!(reml_is_ctor_tag(before, 0));
        registry.unregister(CONNECT_ID).unwrap();
        let stale = reml_profile_net_tcp_connect_v2(null_mut(), null_mut(), launch);
        assert!(reml_is_ctor_tag(stale, 1));
        let kind = reml_field_access(reml_adt_payload(stale), c"1".as_ptr());
        assert!(reml_is_ctor_tag(kind, 9));
        let reason = reml_field_access(reml_adt_payload(kind), c"2".as_ptr());
        assert!(reml_is_ctor_tag(reason, 0));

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
        let current = reml_std_system_runtime_check_capability_v1(id, stable, native, launch);
        let blocked = reml_profile_net_tcp_connect_v2(null_mut(), null_mut(), launch);
        assert!(reml_is_ctor_tag(current, 1));
        assert!(reml_is_ctor_tag(blocked, 1));
        let kind = reml_field_access(reml_adt_payload(blocked), c"1".as_ptr());
        assert!(reml_is_ctor_tag(kind, 9));
        let operation_reason = reml_field_access(reml_adt_payload(kind), c"2".as_ptr());
        let query_reason = reml_field_access(reml_adt_payload(current), c"1".as_ptr());
        assert!(reml_is_ctor_tag(operation_reason, 4));
        assert!(reml_is_ctor_tag(query_reason, 4));

        registry.unregister(CONNECT_ID).unwrap();
        registry.register(original).unwrap();
        let legacy = reml_profile_net_tcp_connect_v1(null_mut(), null_mut());
        assert!(reml_is_ctor_tag(legacy, 1));
        let legacy_kind = reml_field_access(reml_adt_payload(legacy), c"1".as_ptr());
        assert_eq!(reml_unbox_i64(legacy_kind), 6);
        for value in [legacy, before, stale, current, blocked, id, stable, native] {
            dec_ref(value);
        }
        reml_release_launch_capabilities_v1(launch);
    }
}
