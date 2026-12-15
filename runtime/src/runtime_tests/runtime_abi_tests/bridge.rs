//! Tests bridge results, rejection behavior, and ownership.
use super::*;

pub(super) fn bridge_abi_bridge_shims_roundtrip_registry_state() {
    let _guard = RuntimeBridgeRegistry::test_lock()
        .lock()
        .expect("RuntimeBridgeRegistry test lock poisoned");
    RuntimeBridgeRegistry::global().clear();

    let marker = unsafe { runtime_box_string("bridge.abi.roundtrip") };
    let registered = reml_runtime_register_bridge(marker);
    assert!(!registered.is_null());
    let registered = unsafe { Box::from_raw(registered as *mut BridgeAbiUnitResultHandle) };
    assert!(registered.ok());
    assert!(registered.error().is_none());

    let described = reml_runtime_describe_bridge(marker);
    assert!(!described.is_null());
    let described_fields = unsafe { super::super::p50_errors_record_fields(described, 8) }
        .expect("public RuntimeBridgeDescriptor record");
    assert_eq!(
        crate::capability_abi_decode::capability_abi_string_from_ptr(described_fields[1])
            .as_deref(),
        Some("bridge.abi.roundtrip")
    );

    let acquired = reml_runtime_acquire_bridge(marker);
    assert!(!acquired.is_null());
    let acquired = unsafe { Box::from_raw(acquired as *mut BridgeAbiBridgeHandle) };
    assert_eq!(acquired.value().id, "bridge.abi.roundtrip");
    unsafe {
        super::super::dec_ref(described);
        super::super::dec_ref(marker);
    }
}
