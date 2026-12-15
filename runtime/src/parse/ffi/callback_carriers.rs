//! Parser callback carriers and borrowed or owned native closures and values.
use super::{dec_ref, inc_ref, unit_value};
use std::ffi::c_void;

#[derive(Debug)]
/// Transfers ownership of a Reml closure into a Rust parser plan.
pub(super) struct OwnedClosurePtr(usize);

impl OwnedClosurePtr {
    pub(super) fn from_borrowed(ptr: *mut c_void) -> Self {
        unsafe { inc_ref(ptr) };
        Self(ptr as usize)
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0 as *mut c_void
    }
}

impl Clone for OwnedClosurePtr {
    fn clone(&self) -> Self {
        unsafe { inc_ref(self.as_ptr()) };
        Self(self.0)
    }
}

impl Drop for OwnedClosurePtr {
    fn drop(&mut self) {
        unsafe { dec_ref(self.as_ptr()) };
    }
}

#[derive(Debug)]
/// Retains ownership of a Reml value for the parser closure and runtime plan.
pub(super) struct OwnedValuePtr(usize);

impl OwnedValuePtr {
    pub(super) fn from_borrowed(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() {
            return None;
        }
        if ptr != unit_value().ptr() {
            unsafe { inc_ref(ptr) };
        }
        Some(Self(ptr as usize))
    }

    pub(super) fn from_owned(ptr: *mut c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr as usize))
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0 as *mut c_void
    }

    pub(super) fn clone_ptr(&self) -> *mut c_void {
        let ptr = self.as_ptr();
        if ptr != unit_value().ptr() {
            unsafe { inc_ref(ptr) };
        }
        ptr
    }
}

impl Clone for OwnedValuePtr {
    fn clone(&self) -> Self {
        Self::from_borrowed(self.as_ptr()).expect("owned value is non-null")
    }
}

impl Drop for OwnedValuePtr {
    fn drop(&mut self) {
        let ptr = self.as_ptr();
        if ptr != unit_value().ptr() {
            unsafe { dec_ref(ptr) };
        }
    }
}

#[derive(Clone)]
/// Owner of a callback used by `map` or `and_then`.
pub(super) struct MapperPtr(OwnedClosurePtr);

#[derive(Clone)]
/// Owner of a ternary operator builder callback.
pub(super) struct TernaryBuildPtr(OwnedClosurePtr);

#[derive(Clone)]
/// Owner of a `do_notation` builder callback.
pub(super) struct DoBuildPtr(OwnedClosurePtr);

unsafe impl Send for MapperPtr {}
unsafe impl Sync for MapperPtr {}
unsafe impl Send for TernaryBuildPtr {}
unsafe impl Sync for TernaryBuildPtr {}
unsafe impl Send for DoBuildPtr {}
unsafe impl Sync for DoBuildPtr {}

impl MapperPtr {
    pub(super) fn new(owner: OwnedClosurePtr) -> Self {
        Self(owner)
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl TernaryBuildPtr {
    pub(super) fn new(owner: OwnedClosurePtr) -> Self {
        Self(owner)
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl DoBuildPtr {
    pub(super) fn new(owner: OwnedClosurePtr) -> Self {
        Self(owner)
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        reml_box_i64, reml_closure_new, reml_get_type_tag, reml_unbox_i64, REML_TAG_CLOSURE,
    };
    use super::*;

    #[test]
    fn callback_carriers_preserve_null_unit_and_the_last_native_owner() {
        assert!(OwnedValuePtr::from_borrowed(std::ptr::null_mut()).is_none());
        assert!(OwnedValuePtr::from_owned(std::ptr::null_mut()).is_none());
        let unit = unit_value().ptr();
        let borrowed = OwnedValuePtr::from_borrowed(unit).unwrap();
        let cloned = borrowed.clone();
        assert_eq!(cloned.clone_ptr(), unit);
        drop(borrowed);
        drop(cloned);
        drop(OwnedValuePtr::from_owned(unit).unwrap());
        let null_closure = OwnedClosurePtr::from_borrowed(std::ptr::null_mut());
        assert!(null_closure.clone().as_ptr().is_null());
        drop(null_closure);

        let value = unsafe { reml_box_i64(42) };
        let owned = OwnedValuePtr::from_owned(value).unwrap();
        let borrowed = OwnedValuePtr::from_borrowed(owned.as_ptr()).unwrap();
        let alias = borrowed.clone();
        let output = alias.clone_ptr();
        drop(owned);
        drop(borrowed);
        drop(alias);
        assert_eq!(unsafe { reml_unbox_i64(output) }, 42);
        unsafe { dec_ref(output) };

        let closure = unsafe { reml_closure_new(std::ptr::null_mut(), std::ptr::null_mut()) };
        let callback = OwnedClosurePtr::from_borrowed(closure);
        let mapper = MapperPtr::new(callback.clone());
        let ternary = TernaryBuildPtr::new(callback.clone());
        let builder = DoBuildPtr::new(callback);
        unsafe { dec_ref(closure) };
        drop(mapper);
        drop(ternary);
        assert_eq!(
            unsafe { reml_get_type_tag(builder.as_ptr()) },
            REML_TAG_CLOSURE
        );
        drop(builder);
    }
}
