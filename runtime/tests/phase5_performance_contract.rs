use reml_runtime::abi::{AbiF64Result, AbiOwnedHandleResult, AbiResult};
#[cfg(feature = "metrics")]
use reml_runtime::diagnostics::diagnostic;
use std::mem::size_of;

#[test]
fn checked_abi_envelopes_stay_within_the_v1_stack_size_budget() {
    assert_eq!(size_of::<AbiResult>(), 32);
    assert_eq!(size_of::<AbiF64Result>(), 32);
    assert_eq!(size_of::<AbiOwnedHandleResult>(), 40);
}

#[test]
#[cfg(feature = "metrics")]
fn empty_diagnostic_stays_within_the_phase5_payload_budget() {
    let value = diagnostic("phase5").finish();

    assert!(
        size_of_val(&value) <= 256,
        "diagnostic stack representation grew to {} bytes",
        size_of_val(&value)
    );
    assert!(
        value.message.capacity() <= 16,
        "minimal diagnostic message allocation grew to {} bytes",
        value.message.capacity()
    );
    assert!(value.notes.is_empty());
    assert!(value.extensions.is_empty());
    assert!(value.audit_metadata.is_empty());
}
