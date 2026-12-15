//! Zero-sized legacy empty registry and native caller ownership.
use crate::text::TemplateFilterRegistry;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

// The zero-sized value has nothing to destroy, and its old Box needed no heap allocation.
// Keep one permanent owner and use native retain and release to count callers' ownership.
// Revisit this layout if the type gains state, Drop, or a stronger alignment requirement.
#[repr(C, align(8))]
struct EmptyRegistryOwner {
    refs: AtomicU32,
    type_tag: u32,
    value: TemplateFilterRegistry,
    // Keep the payload address inside the allocation and recover the header with the same provenance.
    _payload_address: u8,
}

const _: () = {
    assert!(std::mem::size_of::<TemplateFilterRegistry>() == 0);
    assert!(!std::mem::needs_drop::<TemplateFilterRegistry>());
    assert!(std::mem::align_of::<TemplateFilterRegistry>() <= 8);
    assert!(std::mem::size_of::<AtomicU32>() == 4);
    assert!(std::mem::offset_of!(EmptyRegistryOwner, type_tag) == 4);
    assert!(std::mem::offset_of!(EmptyRegistryOwner, value) == 8);
};

static EMPTY: EmptyRegistryOwner = EmptyRegistryOwner {
    refs: AtomicU32::new(1),
    type_tag: 0,
    value: TemplateFilterRegistry,
    _payload_address: 0,
};

pub(super) fn empty() -> *mut c_void {
    // Native code mutates only the AtomicU32. The zero-sized value and its tag stay immutable.
    let value = unsafe {
        (&EMPTY as *const EmptyRegistryOwner)
            .cast::<u8>()
            .add(8)
            .cast_mut()
            .cast()
    };
    // Match mem_alloc's initial caller ownership without adding a native retain event.
    EMPTY.refs.fetch_add(1, Ordering::Relaxed);
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_registry_returns_to_one_base_reference_after_all_owners_drop() {
        assert_eq!(EMPTY.refs.load(Ordering::SeqCst), 1);
        for _ in 0..1000 {
            let first = super::super::TemplateFilterRegistry_u002Eempty();
            let second = super::super::TemplateFilterRegistry_u002Eempty();
            assert_eq!(EMPTY.refs.load(Ordering::SeqCst), 3);
            assert!(
                unsafe { crate::text_carrier_abi::runtime_template_registry_clone(first) }
                    .is_some()
            );
            unsafe {
                crate::inc_ref(first);
                crate::dec_ref(first);
                // Result consumes one owned payload reference, leaving a separate reference for the caller.
                crate::inc_ref(first);
                let parent = crate::ok_result(first);
                crate::dec_ref(first);
                crate::dec_ref(second);
                assert!(crate::text_carrier_abi::runtime_template_registry_clone(first).is_some());
                crate::dec_ref(parent);
            }
            assert_eq!(EMPTY.refs.load(Ordering::SeqCst), 1);
        }
    }
}
