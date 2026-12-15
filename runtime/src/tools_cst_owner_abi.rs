//! Mutex-protected CST foreign owner, native lifetime, and clone and release operations.
//! Parser modules define CST semantics. This module keeps the ABI owner's internal state private.
use crate::{
    reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag, REML_TAG_FOREIGN_OWNER,
};
use std::{ffi::c_void, sync::Mutex};

pub(crate) fn store_cst_node_handle(node: crate::parse::CstNode) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeCstNodeHandle {
        node: Mutex::new(Some(node)),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_cst_node_owner as *mut c_void) }
}

extern "C" fn release_cst_node_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(payload as *mut RuntimeCstNodeHandle) });
}

pub(crate) unsafe fn cst_node_handle(value: *mut c_void) -> Option<&'static RuntimeCstNodeHandle> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *const RuntimeCstNodeHandle;
    unsafe { payload.as_ref() }
}

/// Internal green/CST arena lifecycle boundary used by native tooling adapters.
/// The boxed integer carrier remains owned by the caller and follows normal RC rules.
#[no_mangle]
pub extern "C" fn reml_parse_green_cst_release_v1(value: *mut c_void) -> bool {
    let Some(handle) = (unsafe { cst_node_handle(value) }) else {
        return false;
    };
    handle.release_node()
}

pub(crate) struct RuntimeCstNodeHandle {
    /// `green_cst_release_v1` explicitly releases a value for the legacy native tooling ABI.
    /// The Reml value's foreign owner is reference-counted and releases it on drop.
    node: Mutex<Option<crate::parse::CstNode>>,
}
impl RuntimeCstNodeHandle {
    // Cloning and explicit release use the same mutex. Preserve the original guard and value drop order.
    pub(crate) fn clone_node(&self) -> Option<crate::parse::CstNode> {
        self.node.lock().unwrap().clone()
    }

    fn release_node(&self) -> bool {
        self.node.lock().unwrap().take().is_some()
    }
}

#[cfg(test)]
mod cst_owner_boundary_tests {
    use super::*;
    use crate::text_carrier_abi::runtime_cst_node_clone;
    use crate::{dec_ref, inc_ref, reml_box_i64};

    #[test]
    fn retained_foreign_owner_shares_release_state_and_clone_is_independent() {
        unsafe {
            let source = crate::parse::CstNode::empty();
            let owner = store_cst_node_handle(source.clone());
            assert_eq!(reml_get_type_tag(owner), REML_TAG_FOREIGN_OWNER);
            let cloned = runtime_cst_node_clone(owner).unwrap();
            inc_ref(owner);
            assert!(reml_parse_green_cst_release_v1(owner));
            assert!(runtime_cst_node_clone(owner).is_none());
            dec_ref(owner);
            assert!(!reml_parse_green_cst_release_v1(owner));
            dec_ref(owner);
            assert_eq!(cloned, source);
        }
    }

    #[test]
    fn normal_last_drop_and_null_wrong_tag_or_empty_payload_release() {
        unsafe {
            let source = crate::parse::CstNode::empty();
            let owner = store_cst_node_handle(source.clone());
            let cloned = runtime_cst_node_clone(owner).unwrap();
            dec_ref(owner);
            assert_eq!(cloned, source);
            assert!(runtime_cst_node_clone(std::ptr::null_mut()).is_none());
            assert!(!reml_parse_green_cst_release_v1(std::ptr::null_mut()));
            assert!(cst_node_handle(std::ptr::null_mut()).is_none());
            release_cst_node_owner(std::ptr::null_mut());
            let integer = reml_box_i64(7);
            assert!(cst_node_handle(integer).is_none());
            assert!(!reml_parse_green_cst_release_v1(integer));
            dec_ref(integer);
            let empty =
                reml_foreign_owner_new(std::ptr::null_mut(), release_cst_node_owner as *mut c_void);
            assert!(cst_node_handle(empty).is_none());
            assert!(!reml_parse_green_cst_release_v1(empty));
            dec_ref(empty);
        }
    }
}
